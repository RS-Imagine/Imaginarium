//! Private evidence loader and conditional reader; not a route or a public
//! authorization policy. Only a configured pin can select a fixed report.
use std::collections::BTreeMap;

use serde::Deserialize;
use sha2::{Digest, Sha256};
use worker::{Bucket, Env, Object, Response};

use crate::{
    cloudink_media::{self, LegacyGrant, site_assets::SiteAssets},
    cloudink_r2::{self, MAX_POINTER_BYTES, MAX_RELEASE_BYTES, PUBLISHED_KEY, Release, UploadKind},
    cloudink_reader::{self, Catalog},
    image_format::{ImageFormat, MAX_FILE},
    studio_identifiers::{MediaRef, valid_id},
};

use super::cloudink_source::{Failure, ReadResult, Source};

pub(super) const REPORT_BINDING: &str = "CLOUDINK_ATTESTATIONS";
const REPORT_KEY: &str = "studio/v1/cloudink-attested/report.json";
const PIN_VAR: &str = "IMAGINARIUM_CLOUDINK_ATTESTATION_SHA256";
const BY_DIGEST_VAR: &str = "IMAGINARIUM_CLOUDINK_ATTESTATION_BY_DIGEST";
const MAX_REPORT: usize = 128 * 1024;
const REPORT_SCOPE: &str = "selected_current_public_originals_from_trusted_local_capture";
const MAX_RASTER: u64 = 10 * 1024 * 1024;
const MAX_SELECTION_BYTES: u64 = 128 * 1024 * 1024;

#[derive(Clone, Copy, Debug)]
pub(super) enum Document<'a> {
    Article(&'a str),
    Short(&'a str),
    About,
}

#[derive(Clone, Copy, Debug)]
pub(super) enum SiteAssetScope<'a> {
    AuthorAvatar(&'a str),
    SiteIcon,
}

#[derive(Clone, Copy)]
enum Scope<'a> {
    Document(Document<'a>),
    Site(SiteAssetScope<'a>),
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum RecordedDocument {
    Article { slug: String },
    Short { slug: String },
    About,
    AuthorAvatar { author: String },
    SiteIcon,
}

impl RecordedDocument {
    fn scope(&self) -> Scope<'_> {
        match self {
            Self::Article { slug } => Scope::Document(Document::Article(slug)),
            Self::Short { slug } => Scope::Document(Document::Short(slug)),
            Self::About => Scope::Document(Document::About),
            Self::AuthorAvatar { author } => Scope::Site(SiteAssetScope::AuthorAvatar(author)),
            Self::SiteIcon => Scope::Site(SiteAssetScope::SiteIcon),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Report {
    schema_version: u16,
    validation_policy: u16,
    scope: String,
    // This field is carried for wire compatibility only, never as a permit.
    #[serde(rename = "ready_for_worker_streaming")]
    _ready_for_worker_streaming: bool,
    source_origin: Option<String>,
    active_release_id: String,
    pointer: Envelope,
    release: Envelope,
    objects: Vec<Row>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Envelope {
    pub(super) key: String,
    pub(super) etag: String,
    pub(super) version: String,
    pub(super) length: u64,
    pub(super) sha256: String,
}

impl Envelope {
    fn valid(&self, key: &str, limit: usize) -> bool {
        self.key == key
            && self.length <= limit as u64
            && digest_shape(&self.sha256)
            && version_fields(&self.etag, &self.version, self.length)
    }

    pub(super) fn matches(&self, object: &Object) -> bool {
        object_matches(object, &self.key, &self.etag, &self.version, self.length)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Row {
    pub(super) key: String,
    media_id: String,
    document: RecordedDocument,
    pub(super) etag: String,
    version: String,
    pub(super) length: u64,
    declared_mime: String,
    mime: String,
    width: u32,
    height: u32,
    sha256: String,
}

impl Row {
    fn valid(&self) -> bool {
        let Some(format) = cloudink_media::legacy_raster_format(&self.key) else {
            return false;
        };
        let (max_length, max_side) = if format == ImageFormat::Gif {
            (MAX_FILE as u64, 2_048)
        } else {
            (MAX_RASTER, 8_192)
        };
        valid_id(&self.media_id)
            && self.length <= max_length
            && version_fields(&self.etag, &self.version, self.length)
            && (1..=max_side).contains(&self.width)
            && (1..=max_side).contains(&self.height)
            && self
                .width
                .checked_mul(self.height)
                .is_some_and(|pixels| pixels <= 32_000_000)
            && self.mime == format.mime()
            && format.accepts(&self.declared_mime)
            && cloudink_r2::upload_key(&self.key) == Some(UploadKind::Original)
            && digest_shape(&self.sha256)
            && content_digest(&self.key).is_none_or(|hash| hash == self.sha256)
    }

    pub(super) fn grants(&self, grant: &LegacyGrant) -> bool {
        self.key == grant.key && self.mime == grant.format.mime()
    }

    pub(super) fn matches(&self, object: &Object) -> bool {
        if !object_matches(object, &self.key, &self.etag, &self.version, self.length) {
            return false;
        }
        let metadata = object.http_metadata();
        if metadata.content_type.as_deref().unwrap_or_default() != self.declared_mime {
            return false;
        }
        // CloudInk doesn't require a stored SHA-256 checksum. When the R2
        // object does carry one, it must also agree with the native record.
        object
            .checksum()
            .sha256
            .is_none_or(|checksum| digest_bytes_match(&checksum, &self.sha256))
    }
}

pub(super) struct VerifiedEvidence<'a> {
    source: &'a Source,
    report: Report,
    rows: BTreeMap<String, usize>,
    release: Release,
    documents: DocumentOffsets,
    site_assets: SiteAssets,
}

pub(super) struct VerifiedDocument<'a> {
    source: &'a Source,
    report: &'a Report,
    rows: &'a BTreeMap<String, usize>,
    requested: ScopedGrants,
}

struct ScopedGrants {
    grants: BTreeMap<String, LegacyGrant>,
    expected_length: Option<u64>,
    from_site: bool,
}

impl ScopedGrants {
    fn get(&self, id: &str, row: &Row) -> Option<&LegacyGrant> {
        let actual = self.grants.get(id)?;
        (self.expected_length.is_none_or(|len| row.length == len) && row.grants(actual))
            .then_some(actual)
    }
}

pub(super) async fn load<'a>(env: &Env, source: &'a Source) -> ReadResult<VerifiedEvidence<'a>> {
    let pin = env
        .var(PIN_VAR)
        .map_err(|_| Failure::Uninitialized)?
        .to_string();
    if !digest_shape(&pin) {
        return Err(Failure::Format);
    }
    // Stage new immutable reports beside old ones; changing the deployed pin
    // then changes both path and checksum atomically. No lookup comes from
    // the URL, and a missing digest report never falls back to another file.
    let bucket = env
        .bucket(REPORT_BINDING)
        .map_err(|_| Failure::Uninitialized)?;
    if env
        .var(BY_DIGEST_VAR)
        .ok()
        .is_some_and(|v| v.to_string() == "true")
    {
        load_digest(&bucket, source, &pin).await
    } else {
        load_path(&bucket, source, &pin, REPORT_KEY).await
    }
}

pub(super) async fn load_digest<'a>(
    bucket: &Bucket,
    source: &'a Source,
    pin: &str,
) -> ReadResult<VerifiedEvidence<'a>> {
    if !digest_shape(pin) {
        return Err(Failure::Format);
    }
    let key = format!("studio/v1/cloudink-attested/by-sha256/{pin}.json");
    load_path(bucket, source, pin, &key).await
}

async fn load_path<'a>(
    bucket: &Bucket,
    source: &'a Source,
    pin: &str,
    key: &str,
) -> ReadResult<VerifiedEvidence<'a>> {
    let object = bucket
        .get(key)
        .execute()
        .await?
        .ok_or(Failure::Incomplete)?;
    if object.key() != key || !(1..=MAX_REPORT as u64).contains(&object.size()) {
        return Err(Failure::Format);
    }
    let bytes = object.body().ok_or(Failure::Incomplete)?.bytes().await?;
    if bytes.len() as u64 != object.size() {
        return Err(Failure::Incomplete);
    }
    let (report, rows) = parse_report(&bytes, pin)?;
    if report.source_origin.as_deref() != source.origin() {
        return Err(Failure::Format);
    }
    let release = source
        .attested_release(&report.active_release_id, &report.pointer, &report.release)
        .await?;
    let catalog = cloudink_reader::project(&release).map_err(|_| Failure::Format)?;
    let documents = DocumentOffsets::new(&catalog, &release)?;
    let site_assets = SiteAssets::project(&release, &catalog);
    let mut verified = BTreeMap::new();
    for row in &report.objects {
        // Reparse each witness document once, even if multiple rows came
        // from it. A witness in an inactive or noncanonical document fails.
        let scope = row.document.scope();
        let id = scope.parser_key();
        if !verified.contains_key(&id) {
            let grants = scoped(&release, &documents, &site_assets, scope, source.origin())?;
            verified.insert(id, grants);
        }
        if verified
            .get(&id)
            .and_then(|grants| grants.get(&row.media_id, row))
            .is_none()
        {
            return Err(Failure::Format);
        }
    }
    Ok(VerifiedEvidence {
        source,
        report,
        rows,
        release,
        documents,
        site_assets,
    })
}

impl<'a> Scope<'a> {
    fn parser_key(self) -> (u8, &'a str) {
        match self {
            Self::Document(Document::Article(slug)) => (0, slug),
            Self::Document(Document::Short(slug)) => (1, slug),
            Self::Document(Document::About) => (2, ""),
            Self::Site(SiteAssetScope::AuthorAvatar(author)) => (3, author),
            Self::Site(SiteAssetScope::SiteIcon) => (4, ""),
        }
    }
}

impl VerifiedEvidence<'_> {
    pub(super) async fn confirm_current(&self, source: &Source) -> ReadResult<()> {
        if !std::ptr::eq(self.source, source) {
            return Err(Failure::Format);
        }
        self.source
            .check_attested_release_version(&self.report.active_release_id, &self.report.release)
            .await?;
        self.source
            .check_attested_pointer(&self.report.pointer)
            .await
    }

    pub(super) fn release(&self) -> &Release {
        &self.release
    }

    pub(super) fn document(&self, scope: Document<'_>) -> ReadResult<VerifiedDocument<'_>> {
        self.scope(Scope::Document(scope))
    }

    // The private backend is ready; no reader route calls this.
    #[allow(dead_code)]
    pub(super) fn site_asset(&self, scope: SiteAssetScope<'_>) -> ReadResult<VerifiedDocument<'_>> {
        self.scope(Scope::Site(scope))
    }

    fn scope(&self, scope: Scope<'_>) -> ReadResult<VerifiedDocument<'_>> {
        let requested = scoped(
            &self.release,
            &self.documents,
            &self.site_assets,
            scope,
            self.source.origin(),
        )?;
        Ok(VerifiedDocument {
            source: self.source,
            report: &self.report,
            rows: &self.rows,
            requested,
        })
    }
}

impl VerifiedDocument<'_> {
    fn row(&self, media: MediaRef<'_>) -> Option<(&Row, &LegacyGrant)> {
        let witness = self.report.objects.get(*self.rows.get(media.id)?)?;
        let actual = self.requested.get(media.id, witness)?;
        (actual.format == media.format).then_some((witness, actual))
    }

    pub(super) fn permits(&self, media: MediaRef<'_>, grant: &LegacyGrant) -> bool {
        self.row(media)
            .is_some_and(|(_, requested_grant)| requested_grant == grant)
    }

    pub(super) async fn response(&self, media: MediaRef<'_>, head: bool) -> ReadResult<Response> {
        let (row, grant) = self.row(media).ok_or(Failure::Format)?;
        let object = self.source.attested_original(row, grant).await?;
        let body = object.body().ok_or(Failure::Changed)?;
        if self.requested.from_site {
            self.source
                .check_attested_release_version(
                    &self.report.active_release_id,
                    &self.report.release,
                )
                .await?;
        }
        // This is the last await before creating headers/handing off the
        // stream. Previously read bytes are never substituted on failure.
        self.source
            .check_attested_pointer(&self.report.pointer)
            .await?;
        let mut response = if head {
            Response::empty()?
        } else {
            Response::from_body(body.response_body()?)?
        };
        for (key, value) in [
            ("content-type", media.format.mime()),
            ("content-disposition", "inline"),
            ("cache-control", "no-store"),
            ("x-content-type-options", "nosniff"),
        ] {
            response.headers_mut().set(key, value)?;
        }
        response
            .headers_mut()
            .set("content-length", &row.length.to_string())?;
        Ok(response)
    }
}

fn scoped(
    release: &Release,
    documents: &DocumentOffsets,
    site_assets: &SiteAssets,
    scope: Scope<'_>,
    origin: Option<&str>,
) -> ReadResult<ScopedGrants> {
    let asset = match scope {
        Scope::Site(SiteAssetScope::AuthorAvatar(author)) => site_assets.avatar(author),
        Scope::Site(SiteAssetScope::SiteIcon) => site_assets.icon(),
        Scope::Document(scope) => {
            let body = documents.body(release, scope).ok_or(Failure::Format)?;
            let (_, grants) =
                cloudink_media::rewrite_legacy_raster(body, origin).map_err(|_| Failure::Format)?;
            return Ok(ScopedGrants {
                grants,
                expected_length: None,
                from_site: false,
            });
        }
    };
    let asset = asset.ok_or(Failure::Format)?;
    Ok(ScopedGrants {
        grants: BTreeMap::from([(asset.media_id.clone(), asset.grant.clone())]),
        expected_length: asset.expected_length,
        from_site: true,
    })
}

fn parse_report(bytes: &[u8], expected_pin: &str) -> ReadResult<(Report, BTreeMap<String, usize>)> {
    if bytes.len() > MAX_REPORT || !digest_bytes_match(&Sha256::digest(bytes), expected_pin) {
        return Err(Failure::Format);
    }
    let report: Report = serde_json::from_slice(bytes).map_err(|_| Failure::Format)?;
    if report.schema_version != 1
        || report.validation_policy != 1
        || report.scope != REPORT_SCOPE
        || !cloudink_r2::valid_release_id(&report.active_release_id)
        || report
            .source_origin
            .as_deref()
            .is_some_and(|origin| !cloudink_media::valid_origin(origin))
        || !report.pointer.valid(PUBLISHED_KEY, MAX_POINTER_BYTES)
        || !report.release.valid(
            &format!("releases/{}.json", report.active_release_id),
            MAX_RELEASE_BYTES,
        )
        || !(1..=64).contains(&report.objects.len())
    {
        return Err(Failure::Format);
    }
    let mut rows = BTreeMap::new();
    let mut bytes = 0u64;
    let mut previous = "";
    for (index, row) in report.objects.iter().enumerate() {
        // Native reports are sorted by key and reject duplicates.
        if !row.valid()
            || previous >= row.key.as_str()
            || rows.insert(row.media_id.clone(), index).is_some()
        {
            return Err(Failure::Format);
        }
        bytes = bytes
            .checked_add(row.length)
            .filter(|sum| *sum <= MAX_SELECTION_BYTES)
            .ok_or(Failure::TooLarge)?;
        previous = &row.key;
    }
    Ok((report, rows))
}

fn version_fields(etag: &str, version: &str, length: u64) -> bool {
    fn token(value: &str) -> bool {
        (1..=128).contains(&value.len())
            && value
                .bytes()
                .all(|c| c.is_ascii_graphic() && !matches!(c, b'"' | b'\\' | b','))
    }
    length > 0
        && token(version)
        && token(etag)
        && etag != "*"
        && !etag.starts_with("W/")
        && !etag.starts_with("w/")
}

fn object_matches(object: &Object, key: &str, etag: &str, version: &str, length: u64) -> bool {
    object.key() == key
        && object.size() == length
        && object.version() == version
        && object.etag() == etag
        && object.http_etag() == format!("\"{etag}\"")
}

pub(super) fn digest_shape(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

fn content_digest(key: &str) -> Option<&str> {
    let tail = key
        .strip_prefix("uploads/sha256/")
        .or_else(|| key.strip_prefix("uploads/icons/"))?;
    tail.split_once('.').map(|(hash, _)| hash)
}

pub(super) fn digest_bytes_match(digest: &[u8], expected: &str) -> bool {
    const HEX: &[u8] = b"0123456789abcdef";
    digest.len() == 32
        && expected.len() == 64
        && digest
            .iter()
            .zip(expected.as_bytes().chunks_exact(2))
            .all(|(byte, pair)| {
                pair == [HEX[usize::from(byte >> 4)], HEX[usize::from(byte & 0x0f)]]
            })
}

/// The projection guarantees the body is a suffix of that canonical source.
/// Keep checked offsets rather than reparsing or copying all Markdown again
/// for every thumbnail on a reader/list page.
struct DocumentOffsets {
    posts: BTreeMap<String, usize>,
    shorts: BTreeMap<String, usize>,
    about: Option<usize>,
}

impl DocumentOffsets {
    fn new(catalog: &Catalog<'_>, release: &Release) -> ReadResult<Self> {
        let mut posts = BTreeMap::new();
        for article in &catalog.articles {
            posts.insert(
                article.slug.to_owned(),
                suffix_offset(release.markdown_posts.get(article.slug), article.markdown)?,
            );
        }
        let mut shorts = BTreeMap::new();
        for note in &catalog.shorts {
            shorts.insert(
                note.slug.to_owned(),
                suffix_offset(release.markdown_shorts.get(note.slug), note.markdown)?,
            );
        }
        // An unrelated malformed About does not invalidate an article witness.
        // A row/request for About still fails unless its public body projects.
        let about = cloudink_reader::about_page(release)
            .ok()
            .flatten()
            .and_then(|body| suffix_offset(release.about_markdown.as_ref(), body).ok());
        Ok(Self {
            posts,
            shorts,
            about,
        })
    }

    fn body<'a>(&self, release: &'a Release, document: Document<'_>) -> Option<&'a str> {
        match document {
            Document::Article(slug) => release
                .markdown_posts
                .get(slug)?
                .get(*self.posts.get(slug)?..),
            Document::Short(slug) => release
                .markdown_shorts
                .get(slug)?
                .get(*self.shorts.get(slug)?..),
            Document::About => release.about_markdown.as_deref()?.get(self.about?..),
        }
    }
}

fn suffix_offset(source: Option<&String>, body: &str) -> ReadResult<usize> {
    let source = source.ok_or(Failure::Format)?;
    if !source.ends_with(body) {
        return Err(Failure::Format);
    }
    Ok(source.len() - body.len())
}
