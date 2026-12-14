//! Offline preflight of selected CloudInk originals. Input must be a trusted,
//! stable local capture, not an untrusted upload or a directory under live
//! mutation. The output records evidence, not permission to serve an object.
//!
//! CLI: `cloudink-media-preflight <fixture-dir> <new-private-report.json>`.
//! Alongside `observations.json`, place the exact bytes under their R2 keys:
//! `state/published.json`, `releases/<its active UUID>.json` and `uploads/…`.
//! Observations use `schema_version: 1`, optional `source_origin`, `pointer`
//! and `release` with `{etag, version, length}`, and an `objects` array.
//! Each object supplies `{key, etag, version, length, mime, document}`.
//! A document is `{"kind":"article","slug":"canonical"}`, a `short` with
//! its canonical slug, `{"kind":"about"}`, or a published site asset:
//! `{"kind":"author_avatar","author":"Exact public byline"}` or
//! `{"kind":"site_icon"}`. ETags are unquoted R2 ETags
//! and versions are opaque R2 object versions. Neither is fabricated or
//! verified against the network by this command.
use crate::{
    cloudink_media::{
        LegacyGrant,
        attestation::{self, ActiveReference, Observation},
        legacy_raster_format, rewrite_legacy_raster,
        site_assets::SiteAssets,
        valid_origin,
    },
    cloudink_r2::{self, MAX_POINTER_BYTES, MAX_RELEASE_BYTES, PUBLISHED_KEY, UploadKind},
    cloudink_reader::{self, Catalog},
    image_format::MAX_LEGACY_ORIGINAL,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, Read},
    path::{Component, Path},
};

const SCHEMA_VERSION: u16 = 1;
const MAX_MANIFEST: usize = 128 * 1024;
const MAX_REPORT: usize = 128 * 1024;
const MAX_SELECTION: usize = 64;
const MAX_TOTAL_ORIGINAL: u64 = 128 * 1024 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    schema_version: u16,
    source_origin: Option<String>,
    pointer: ObjectVersion,
    release: ObjectVersion,
    objects: Vec<Selection>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ObjectVersion {
    etag: String,
    version: String,
    length: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Selection {
    key: String,
    etag: String,
    version: String,
    length: u64,
    mime: String,
    document: Document,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Document {
    Article { slug: String },
    Short { slug: String },
    About,
    AuthorAvatar { author: String },
    SiteIcon,
}

#[derive(Serialize)]
struct Report<'a> {
    schema_version: u16,
    validation_policy: u16,
    scope: &'static str,
    ready_for_worker_streaming: bool,
    source_origin: Option<&'a str>,
    active_release_id: &'a str,
    pointer: Envelope<'a>,
    release: Envelope<'a>,
    objects: Vec<Witness<'a>>,
}

#[derive(Serialize)]
struct Envelope<'a> {
    key: &'a str,
    etag: &'a str,
    version: &'a str,
    length: u64,
    sha256: String,
}

#[derive(Serialize)]
struct Witness<'a> {
    key: &'a str,
    media_id: &'a str,
    document: &'a Document,
    etag: &'a str,
    version: &'a str,
    length: u64,
    declared_mime: &'a str,
    mime: &'static str,
    width: u32,
    height: u32,
    sha256: String,
}

type OriginalGrants = BTreeMap<String, (String, LegacyGrant)>;

/// Verify one trusted local fixture directory and return compact deterministic
/// JSON with a trailing newline. No files are written and no URL is fetched.
/// All selected objects must pass; never publish a partial report.
pub fn report(root: &Path) -> io::Result<Vec<u8>> {
    if !fs::symlink_metadata(root)?.file_type().is_dir() {
        return Err(invalid("CloudInk fixture must be a regular directory"));
    }
    let input = read_file(root, "observations.json", MAX_MANIFEST, None)?;
    let mut manifest: Manifest = serde_json::from_slice(&input)
        .map_err(|_| invalid("Invalid CloudInk observations.json"))?;
    if manifest.schema_version != SCHEMA_VERSION
        || manifest
            .source_origin
            .as_deref()
            .is_some_and(|s| !valid_origin(s))
        || !(1..=MAX_SELECTION).contains(&manifest.objects.len())
    {
        return Err(invalid("Unsupported or excessive CloudInk observations"));
    }
    manifest.objects.sort_unstable_by(|a, b| a.key.cmp(&b.key));
    if manifest
        .objects
        .windows(2)
        .any(|rows| rows[0].key == rows[1].key)
    {
        return Err(invalid(
            "CloudInk observations contain duplicate original keys",
        ));
    }
    let total = manifest.objects.iter().try_fold(0u64, |sum, row| {
        if cloudink_r2::upload_key(&row.key) != Some(UploadKind::Original)
            || legacy_raster_format(&row.key).is_none()
            || !(1..=MAX_LEGACY_ORIGINAL as u64).contains(&row.length)
        {
            return Err(invalid(
                "CloudInk observation is not a bounded original raster key",
            ));
        }
        sum.checked_add(row.length)
            .filter(|size| *size <= MAX_TOTAL_ORIGINAL)
            .ok_or_else(|| invalid("CloudInk selected originals exceed the total byte budget"))
    })?;
    debug_assert!(total > 0);

    let pointer_bytes = read_envelope(root, PUBLISHED_KEY, MAX_POINTER_BYTES, &manifest.pointer)?;
    let pointer = cloudink_r2::parse_pointer(&pointer_bytes)
        .map_err(invalid)?
        .ok_or_else(|| invalid("CloudInk fixture has no active release"))?;
    let active_key = pointer.release_key();
    let release_bytes = read_envelope(root, &active_key, MAX_RELEASE_BYTES, &manifest.release)?;
    let release = cloudink_r2::parse_release(&release_bytes, &pointer).map_err(invalid)?;
    let catalog = cloudink_reader::project(&release).map_err(invalid)?;
    let site_assets = SiteAssets::project(&release, &catalog);

    let origin = manifest.source_origin.as_deref();
    let mut cache = BTreeMap::<Document, OriginalGrants>::new();
    // Validate all selections and observation shapes before opening media files.
    for selection in &manifest.objects {
        if !cache.contains_key(&selection.document) {
            let grants = match &selection.document {
                Document::AuthorAvatar { author } => site_assets.avatar(author),
                Document::SiteIcon => site_assets.icon(),
                _ => None,
            };
            let grants = if matches!(
                &selection.document,
                Document::AuthorAvatar { .. } | Document::SiteIcon
            ) {
                let asset = grants.ok_or_else(|| invalid(
                    "Selected CloudInk site asset is not scoped to the active public release or uses an unsupported original",
                ))?;
                BTreeMap::from([(
                    asset.grant.key.clone(),
                    (asset.media_id.clone(), asset.grant.clone()),
                )])
            } else {
                let body = document_body(&catalog, &release, &selection.document)?;
                let (_, grants) = rewrite_legacy_raster(body, origin).map_err(|code| {
                    invalid(format!(
                        "Unsupported current CloudInk media document: {code}"
                    ))
                })?;
                grants
                    .into_iter()
                    .map(|(id, grant)| (grant.key.clone(), (id, grant)))
                    .collect()
            };
            cache.insert(selection.document.clone(), grants);
        }
        if matches!(&selection.document, Document::SiteIcon)
            && site_assets
                .icon()
                .and_then(|asset| asset.expected_length)
                .is_some_and(|length| length != selection.length)
        {
            return Err(invalid(
                "CloudInk site icon size disagrees with its active setting",
            ));
        }
        let (_, grant) = select_grant(&cache, selection)?;
        attestation::validate_observation(
            reference(&release.id, &manifest.pointer, grant),
            observed(selection),
        )
        .map_err(attest_error)?;
    }
    let mut rows = Vec::with_capacity(manifest.objects.len());
    for selection in &manifest.objects {
        let (id, grant) = select_grant(&cache, selection)?;
        // Only derive a disk path from a normalized key granted by the active
        // document. No entry can select an arbitrary local filename.
        let bytes = read_file(
            root,
            &grant.key,
            MAX_LEGACY_ORIGINAL,
            Some(selection.length),
        )?;
        let proof = attestation::attest(
            reference(&release.id, &manifest.pointer, grant),
            observed(selection),
            &bytes,
        )
        .map_err(attest_error)?;
        let (width, height) = proof.dimensions();
        rows.push(Witness {
            key: &grant.key,
            media_id: id,
            document: &selection.document,
            etag: &selection.etag,
            version: &selection.version,
            length: proof.length(),
            declared_mime: &selection.mime,
            mime: proof.mime(),
            width,
            height,
            sha256: hex(&proof.sha256()),
        });
    }
    let result = Report {
        schema_version: SCHEMA_VERSION,
        validation_policy: attestation::VALIDATION_POLICY,
        scope: "selected_current_public_originals_from_trusted_local_capture",
        ready_for_worker_streaming: false,
        source_origin: origin,
        active_release_id: &release.id,
        pointer: evidence(PUBLISHED_KEY, &manifest.pointer, &pointer_bytes),
        release: evidence(&active_key, &manifest.release, &release_bytes),
        objects: rows,
    };
    let mut output = serde_json::to_vec(&result)?;
    if output.len() >= MAX_REPORT {
        return Err(invalid("CloudInk report exceeds its byte budget"));
    }
    output.push(b'\n');
    Ok(output)
}

fn document_body<'a>(
    catalog: &Catalog<'a>,
    release: &'a cloudink_r2::Release,
    document: &Document,
) -> io::Result<&'a str> {
    match document {
        Document::Article { slug } => catalog
            .articles
            .iter()
            .find(|item| item.slug == slug)
            .map(|item| item.markdown),
        Document::Short { slug } => catalog
            .shorts
            .iter()
            .find(|item| item.slug == slug)
            .map(|item| item.markdown),
        Document::About => cloudink_reader::about_page(release).map_err(invalid)?,
        Document::AuthorAvatar { .. } | Document::SiteIcon => None,
    }
    .ok_or_else(|| {
        invalid("Selected document is not canonical and public in the active CloudInk release")
    })
}

fn select_grant<'a>(
    cache: &'a BTreeMap<Document, OriginalGrants>,
    selection: &Selection,
) -> io::Result<&'a (String, LegacyGrant)> {
    cache
        .get(&selection.document)
        .and_then(|grants| grants.get(&selection.key))
        .ok_or_else(|| {
            invalid("Selected original is not referenced by that active public document")
        })
}

fn reference<'a>(
    release_id: &'a str,
    pointer: &'a ObjectVersion,
    grant: &'a LegacyGrant,
) -> ActiveReference<'a> {
    ActiveReference {
        release_id,
        pointer_etag: &pointer.etag,
        grant,
    }
}

fn observed(selection: &Selection) -> Observation<'_> {
    Observation {
        key: &selection.key,
        etag: &selection.etag,
        version: &selection.version,
        length: selection.length,
        declared_mime: &selection.mime,
    }
}

fn evidence<'a>(key: &'a str, observed: &'a ObjectVersion, bytes: &[u8]) -> Envelope<'a> {
    Envelope {
        key,
        etag: &observed.etag,
        version: &observed.version,
        length: observed.length,
        sha256: format!("{:x}", Sha256::digest(bytes)),
    }
}

fn read_envelope(
    root: &Path,
    key: &str,
    limit: usize,
    observed: &ObjectVersion,
) -> io::Result<Vec<u8>> {
    if !attestation::version_token(&observed.etag) || !attestation::version_token(&observed.version)
    {
        return Err(invalid("Invalid R2 identity on observed CloudInk envelope"));
    }
    read_file(root, key, limit, Some(observed.length))
}

fn read_file(
    root: &Path,
    relative: &str,
    limit: usize,
    length: Option<u64>,
) -> io::Result<Vec<u8>> {
    let mut path = root.to_owned();
    let mut parts = Path::new(relative).components().peekable();
    while let Some(part) = parts.next() {
        let Component::Normal(part) = part else {
            return Err(invalid("Invalid local CloudInk fixture path"));
        };
        path.push(part);
        let metadata = fs::symlink_metadata(&path)?;
        if parts.peek().is_some() {
            if !metadata.file_type().is_dir() {
                return Err(invalid(
                    "CloudInk fixture directories cannot be symbolic links",
                ));
            }
        } else if !metadata.file_type().is_file() {
            return Err(invalid(
                "CloudInk fixture objects must be regular files, not symbolic links",
            ));
        }
    }
    // A trusted, stable directory is required: this check is not a sandbox
    // against a local process racing path replacement while the tool runs.
    let file = File::open(path)?;
    let metadata = file.metadata()?;
    let actual = metadata.len();
    if !metadata.is_file()
        || !(1..=limit as u64).contains(&actual)
        || length.is_some_and(|size| size != actual)
    {
        return Err(invalid(
            "CloudInk fixture file length disagrees with bounds or observation",
        ));
    }
    let mut bytes = Vec::with_capacity(actual as usize);
    file.take(actual + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 != actual {
        return Err(invalid("CloudInk fixture file changed while reading"));
    }
    Ok(bytes)
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(out, "{byte:02x}").expect("writing to String cannot fail");
    }
    out
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

fn attest_error(error: attestation::Refusal) -> io::Error {
    invalid(format!("CloudInk original rejected: {error:?}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use std::sync::atomic::{AtomicUsize, Ordering};

    const ACTIVE: &str = "c2ce8a86-a40a-443c-b27f-598a9dac5275";
    const PAST: &str = "2c227a80-fc25-421f-9d1a-fc6faee8e9f8";
    const GIF: &[u8] = b"GIF89a\x01\0\x01\0\x80\0\0\0\0\0\xff\xff\xff\x2c\0\0\0\0\x01\0\x01\0\0\x02\x02\x44\x01\0\x3b";
    static NEXT: AtomicUsize = AtomicUsize::new(0);

    struct Fixture(std::path::PathBuf);
    impl Fixture {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!(
                "imaginarium-cloudink-preflight-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed),
            ));
            fs::create_dir(&dir).unwrap();
            Self(dir)
        }

        fn put(&self, key: &str, bytes: &[u8]) {
            let path = self.0.join(key);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }

        fn json(&self, key: &str, value: &Value) -> usize {
            let bytes = serde_json::to_vec(value).unwrap();
            self.put(key, &bytes);
            bytes.len()
        }

        fn manifest(&self, posts: Value, shorts: Value, about: Option<&str>) -> Value {
            let pointer_len = self.json(
                PUBLISHED_KEY,
                &json!({"id": ACTIVE, "publishing": PAST, "previous_ids": [PAST]}),
            );
            let mut release = release(ACTIVE, posts, shorts);
            if let Some(about) = about {
                release["about_markdown"] = json!(about);
            }
            let release_len = self.json(&format!("releases/{ACTIVE}.json"), &release);
            self.json(&format!("releases/{PAST}.json"), &super::tests::release(
                PAST, json!({"History": article("History", "![past](/images/uploads/history.gif)", false)}), json!({}),
            ));
            json!({
                "schema_version": 1,
                "source_origin": "https://old.fixture",
                "pointer": {"etag": "pointer-etag", "version": "pointer-A", "length": pointer_len},
                "release": {"etag": "release-etag", "version": "release-A", "length": release_len},
                "objects": [],
            })
        }

        fn report(&self, manifest: &Value) -> io::Result<Vec<u8>> {
            self.json("observations.json", manifest);
            report(&self.0)
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn article(slug: &str, markdown: &str, draft: bool) -> String {
        format!(
            "+++\nslug = \"{slug}\"\ntitle = \"Fixture\"\ndate = \"2026-06-01\"\ndraft = {draft}\n+++\n\n{markdown}",
        )
    }

    fn release(id: &str, posts: Value, shorts: Value) -> Value {
        json!({
            "id": id,
            "schema_version": 1,
            "created_at": "2026-06-01T00:00:00.000Z",
            "site": {"title": "Fixture", "author": "Preview author", "about": "not public About"},
            "markdown_posts": posts,
            "markdown_shorts": shorts,
        })
    }

    fn selection(key: &str, mime: &str, bytes: &[u8], document: Value) -> Value {
        json!({"key":key, "etag":"object-etag", "version":"object-version", "length":bytes.len(), "mime":mime, "document":document})
    }

    fn large_png() -> Vec<u8> {
        let mut bytes = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut bytes, 2400, 1024);
            encoder.set_color(png::ColorType::Grayscale);
            encoder.set_compression(png::Compression::NoCompression);
            encoder
                .write_header()
                .unwrap()
                .write_image_data(&vec![7; 2400 * 1024])
                .unwrap();
        }
        assert!(bytes.len() > crate::image_format::MAX_FILE);
        bytes
    }

    #[test]
    fn native_report_attests_only_selected_originals_with_typed_public_site_witnesses() {
        let fixture = Fixture::new();
        let sha = format!("{:x}", Sha256::digest(GIF));
        let icon = format!("uploads/icons/{sha}.gif");
        let avatar = "uploads/public-avatar.gif";
        let unused = "uploads/unused-avatar.gif";
        let forged = format!("uploads/icons/{}.gif", "a".repeat(64));
        let posts = json!({"Post":article("Post", "No inline images.", false), "Draft":article("Draft", "Hidden.", true).replace("date =", "author = \"Only Draft\"\ndate =")});
        let mut manifest = fixture.manifest(posts.clone(), json!({}), None);
        let mut release = release(ACTIVE, posts, json!({}));
        release["site"]["authorAvatars"] = json!({"Preview author":avatar,"Only Draft":unused});
        release["site"]["siteIcon"] = json!(icon);
        release["site"]["siteIconSize"] = json!(GIF.len());
        let release_path = format!("releases/{ACTIVE}.json");
        manifest["release"]["length"] = json!(fixture.json(&release_path, &release));
        for key in [&icon, avatar, unused, &forged] {
            fixture.put(key, GIF);
        }
        let icon_scope = json!({"kind":"site_icon"});
        let avatar_scope = json!({"kind":"author_avatar","author":"Preview author"});
        manifest["objects"] = json!([
            selection(avatar, "image/gif", GIF, avatar_scope.clone()),
            selection(&icon, "image/gif", GIF, icon_scope.clone())
        ]);
        let report: Value = serde_json::from_slice(&fixture.report(&manifest).unwrap()).unwrap();
        assert_eq!(report["objects"][0]["document"], icon_scope);
        assert_eq!(report["objects"][0]["sha256"], sha);
        assert_eq!(report["objects"][1]["document"], avatar_scope);
        assert!(!report.to_string().contains("Only Draft"));

        for invalid_row in [
            selection(
                unused,
                "image/gif",
                GIF,
                json!({"kind":"author_avatar","author":"Only Draft"}),
            ),
            selection(
                avatar,
                "image/gif",
                GIF,
                json!({"kind":"author_avatar","author":"Unknown"}),
            ),
            selection(avatar, "image/gif", GIF, icon_scope.clone()),
            selection(&icon, "image/gif", GIF, avatar_scope),
            selection(
                avatar,
                "image/gif",
                GIF,
                json!({"kind":"article","slug":"Post"}),
            ),
        ] {
            manifest["objects"] = json!([invalid_row]);
            assert_eq!(
                fixture.report(&manifest).unwrap_err().kind(),
                io::ErrorKind::InvalidData
            );
        }
        release["site"]["siteIconSize"] = json!(GIF.len() + 1);
        manifest["release"]["length"] = json!(fixture.json(&release_path, &release));
        manifest["objects"] = json!([selection(&icon, "image/gif", GIF, icon_scope.clone())]);
        assert!(
            fixture
                .report(&manifest)
                .unwrap_err()
                .to_string()
                .contains("icon size")
        );

        release["site"]["siteIcon"] = json!(forged);
        release["site"]["siteIconSize"] = json!(GIF.len());
        manifest["release"]["length"] = json!(fixture.json(&release_path, &release));
        manifest["objects"] = json!([selection(&forged, "image/gif", GIF, icon_scope)]);
        assert!(
            fixture
                .report(&manifest)
                .unwrap_err()
                .to_string()
                .contains("KeyDigestMismatch")
        );
    }

    #[test]
    fn deterministic_native_report_attests_a_large_original_only_through_its_active_document() {
        let fixture = Fixture::new();
        let png = large_png();
        let sha = format!("{:x}", Sha256::digest(&png));
        let key = format!("uploads/sha256/{sha}.png");
        let raw = format!(
            "<img src=\"https://old.fixture/images/{key}.w1280.webp\" alt=\"large\" data-full-src=\"/images/{key}\">",
        );
        let mut manifest = fixture.manifest(
            json!({"Post_A": article("Post_A", &raw, false)}),
            json!({"Minute_1":"+++\nslug = \"Minute_1\"\ndate = \"2026-06-01 00:05\"\n+++\n\n![short][picture]\n\n[picture]: /images/uploads/z-note.gif\n"}),
            Some("+++\ntitle = \"About\"\n+++\n\n![about](/images/uploads/about.gif)"),
        );
        fixture.put(&key, &png);
        fixture.put("uploads/z-note.gif", GIF);
        fixture.put("uploads/about.gif", GIF);
        let a = selection(
            &key,
            "image/png",
            &png,
            json!({"kind":"article","slug":"Post_A"}),
        );
        let b = selection(
            "uploads/z-note.gif",
            "image/gif",
            GIF,
            json!({"kind":"short","slug":"Minute_1"}),
        );
        let c = selection("uploads/about.gif", "", GIF, json!({"kind":"about"}));
        manifest["objects"] = json!([a, b, c]);
        let first = fixture.report(&manifest).unwrap();
        manifest["objects"] = json!([c, a, b]);
        assert_eq!(first, fixture.report(&manifest).unwrap());
        assert!(first.len() <= MAX_REPORT && first.ends_with(b"\n"));
        let result: Value = serde_json::from_slice(&first).unwrap();
        assert_eq!(result["ready_for_worker_streaming"], false);
        assert_eq!(result["active_release_id"], ACTIVE);
        assert_eq!(result["pointer"]["key"], "state/published.json");
        assert_eq!(result["pointer"]["version"], "pointer-A");
        assert_eq!(result["release"]["key"], format!("releases/{ACTIVE}.json"));
        assert_eq!(result["objects"].as_array().unwrap().len(), 3);
        assert_eq!(result["objects"][0]["key"], "uploads/about.gif");
        assert_eq!(result["objects"][1]["key"], key);
        assert_eq!(result["objects"][1]["width"], 2400);
        assert_eq!(result["objects"][1]["mime"], "image/png");
        assert_eq!(result["objects"][1]["sha256"], sha);
        assert_eq!(result["objects"][2]["document"]["slug"], "Minute_1");
    }

    #[test]
    fn rejects_nonreferences_wrong_documents_drafts_history_and_forged_observations() {
        let fixture = Fixture::new();
        let allowed = "uploads/referenced.gif";
        let forged = format!("uploads/sha256/{}.gif", "f".repeat(64));
        let mut manifest = fixture.manifest(
            json!({
                "Current": article("Current", &format!("![allowed](/images/{allowed})\n\n[not image](/images/uploads/unrelated.gif)"), false),
                "Draft": article("Draft", "![draft](/images/uploads/draft.gif)", true),
                "Forged": article("Forged", &format!("![forged](/images/{forged})"), false),
                "Other": article("Other", "No images here.", false),
            }),
            json!({}),
            None,
        );
        for key in [
            allowed,
            "uploads/unrelated.gif",
            "uploads/draft.gif",
            "uploads/history.gif",
            &forged,
        ] {
            fixture.put(key, GIF);
        }
        for (key, doc, expected) in [
            ("uploads/unrelated.gif", "Current", "not referenced"),
            ("uploads/draft.gif", "Draft", "not canonical and public"),
            ("uploads/history.gif", "History", "not canonical and public"),
            (allowed, "Other", "not referenced"),
            (&forged, "Forged", "KeyDigestMismatch"),
        ] {
            manifest["objects"] = json!([selection(
                key,
                "image/gif",
                GIF,
                json!({"kind":"article","slug":doc})
            )]);
            assert!(
                fixture
                    .report(&manifest)
                    .unwrap_err()
                    .to_string()
                    .contains(expected),
                "{key}"
            );
        }
        let good = selection(
            allowed,
            "image/gif",
            GIF,
            json!({"kind":"article","slug":"Current"}),
        );
        for (field, value, expected) in [
            ("length", json!(GIF.len() + 1), "length disagrees"),
            ("etag", json!("bad token"), "InvalidVersionIdentity"),
            ("mime", json!("image/jpeg"), "DeclaredMimeMismatch"),
            ("version", json!(""), "InvalidVersionIdentity"),
        ] {
            let mut bad = good.clone();
            bad[field] = value;
            manifest["objects"] = json!([bad]);
            assert!(
                fixture
                    .report(&manifest)
                    .unwrap_err()
                    .to_string()
                    .contains(expected),
                "{field}"
            );
        }
        manifest["objects"] = json!([good, good]);
        assert!(
            fixture
                .report(&manifest)
                .unwrap_err()
                .to_string()
                .contains("duplicate original keys")
        );
        manifest["objects"] = json!([good]);
        manifest["pointer"]["version"] = json!("invalid pointer token");
        assert!(
            fixture
                .report(&manifest)
                .unwrap_err()
                .to_string()
                .contains("Invalid R2 identity")
        );
    }

    #[cfg(unix)]
    #[test]
    fn refuses_fixture_symlinks_even_when_the_public_reference_matches() {
        let fixture = Fixture::new();
        let key = "uploads/link.gif";
        let mut manifest = fixture.manifest(
            json!({"Current": article("Current", "![image](/images/uploads/link.gif)", false)}),
            json!({}),
            None,
        );
        fixture.put("real.gif", GIF);
        fs::create_dir(fixture.0.join("uploads")).unwrap();
        std::os::unix::fs::symlink(fixture.0.join("real.gif"), fixture.0.join(key)).unwrap();
        manifest["objects"] = json!([selection(
            key,
            "image/gif",
            GIF,
            json!({"kind":"article","slug":"Current"})
        )]);
        assert!(
            fixture
                .report(&manifest)
                .unwrap_err()
                .to_string()
                .contains("not symbolic links")
        );
    }
}
