//! Dependency-closure audit for native Imaginarium backups. The caller has
//! already validated the ZIP envelope and SHA-256 of every byte range.
use super::{Record, id, is_record_path};
use pulldown_cmark::{Event, Options, Parser, Tag};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::collections::{BTreeMap, BTreeSet};

const PREFIX: &str = "studio/v1/";
const MARKDOWN_LIMIT: usize = 8 * 1024;
const RECORD_LIMIT: usize = 16 * 1024;
const SETTINGS_LIMIT: usize = 32 * 1024;
const SNAPSHOT_LIMIT: usize = 64 * 1024;
const MAX_REVISION: u64 = 9_007_199_254_740_991;
const MAX_PUBLIC_IMAGES: usize = 12;
const ICONS: [&str; 5] = ["original.png", "32.png", "180.png", "192.png", "512.png"];

type Rows<'a> = BTreeMap<&'a str, (&'a Record, &'a [u8])>;

#[derive(Debug, Default, Serialize)]
pub struct GraphCounts {
    pub drafts: usize,
    pub published: usize,
    pub withdrawn: usize,
    pub canonical_claims: usize,
    pub legacy_claims: usize,
    pub settings: usize,
    pub media: usize,
    pub avatars: usize,
}

#[derive(Debug, Serialize)]
pub struct GraphReport {
    /// True only if this archive has no known internal blockers. This does
    /// not certify provenance, destination conflicts, or actual restorability.
    pub ready: bool,
    pub counts: GraphCounts,
    pub notices: Vec<GraphNotice>,
}

#[derive(Debug, Serialize)]
pub struct GraphNotice {
    pub code: &'static str,
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    pub blocking: bool,
}

#[derive(Deserialize)]
struct DraftHeader {
    revision: u64,
    body_id: String,
    updated_at: i64,
    #[serde(flatten)]
    fields: TextFields,
}

#[derive(Deserialize)]
struct TextFields {
    title: String,
    summary: String,
    authors: String,
    author_names: Option<Vec<String>>,
    date: Option<String>,
    updated: Option<String>,
}

impl TextFields {
    fn names(&self) -> Vec<&str> {
        match &self.author_names {
            Some(names) => names.iter().map(String::as_str).collect(),
            None if !self.authors.trim().is_empty() => vec![self.authors.trim()],
            None => Vec::new(),
        }
    }
}

#[derive(Deserialize)]
struct Gate {
    generation: u64,
    slug: Option<String>,
    visible: Option<Visible>,
    original: Option<Original>,
}

#[derive(Deserialize)]
struct Original {
    date: Option<String>,
    first_at: i64,
}

#[derive(Deserialize)]
struct Visible {
    snapshot: String,
    revision: u64,
}

#[derive(Deserialize)]
struct Snapshot {
    revision: u64,
    published_at: i64,
    first_published_at: Option<i64>,
    #[serde(default)]
    images: Vec<String>,
    fields: SnapshotFields,
}

#[derive(Deserialize)]
struct SnapshotFields {
    #[serde(flatten)]
    text: TextFields,
    markdown: String,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Claim {
    Canonical(String),
    Legacy { legacy_owner: String },
}

#[derive(Deserialize)]
struct SettingsVersion {
    revision: u64,
    settings: SiteFields,
}

#[derive(Deserialize)]
struct SiteFields {
    title: String,
    icon_id: Option<String>,
}

#[derive(Deserialize)]
struct Avatar {
    image: Option<String>,
}

struct Audit<'a> {
    rows: &'a Rows<'a>,
    report: GraphReport,
    owned: BTreeSet<String>,
}

pub(super) fn analyze<'a>(
    records: impl IntoIterator<Item = (&'a Record, &'a [u8])>,
) -> GraphReport {
    let rows = records
        .into_iter()
        .map(|(entry, data)| (entry.path.as_str(), (entry, data)))
        .collect();
    let mut audit = Audit {
        rows: &rows,
        report: GraphReport {
            ready: true,
            counts: GraphCounts::default(),
            notices: Vec::new(),
        },
        owned: BTreeSet::new(),
    };
    for (&path, &(record, raw)) in &rows {
        let parts: Vec<_> = path
            .strip_prefix(PREFIX)
            .expect("verified record path")
            .split('/')
            .collect();
        match parts.as_slice() {
            ["drafts", kind, owner] => audit.draft(path, raw, record, kind, owner),
            ["publication", "state", kind, file] => {
                audit.gate(path, raw, record, kind, unjson(file))
            }
            ["publication", "names", kind, file] => audit.claim(path, raw, kind, unjson(file)),
            ["site", "draft.json" | "current.json"] => audit.settings(path, raw),
            ["author-avatar", _] => audit.avatar(path, raw),
            ["media", file] => {
                audit.report.counts.media += 1;
                if !signature(file, raw) {
                    audit.notice(path, "media_signature_mismatch", None, true);
                }
            }
            _ => {}
        }
    }
    for path in rows.keys().copied() {
        if !audit.owned.contains(path) {
            if path.starts_with("studio/v1/bodies/") {
                audit.notice(path, "unreferenced_body", None, false);
            } else if path.starts_with("studio/v1/publication/snapshots/") {
                audit.notice(path, "unreferenced_public_snapshot", None, false);
            } else if path.starts_with("studio/v1/site/icons/") {
                audit.notice(path, "unreferenced_site_icon", None, false);
            }
        }
    }
    audit.report
}

impl<'a> Audit<'a> {
    fn notice(&mut self, path: &str, code: &'static str, target: Option<&str>, blocking: bool) {
        self.report.ready &= !blocking;
        self.report.notices.push(GraphNotice {
            code,
            path: path.to_owned(),
            target: target.map(str::to_owned),
            blocking,
        });
    }

    fn edge(
        &mut self,
        from: &str,
        to: String,
        missing: &'static str,
    ) -> Option<(&'a Record, &'a [u8])> {
        let found = self.rows.get(to.as_str()).copied();
        if found.is_some() {
            self.owned.insert(to);
        } else {
            self.notice(from, missing, Some(&to), true);
        }
        found
    }

    fn read<T: DeserializeOwned>(
        &mut self,
        path: &str,
        raw: &[u8],
        limit: usize,
        code: &'static str,
    ) -> Option<T> {
        let record = (raw.len() <= limit)
            .then(|| serde_json::from_slice(raw).ok())
            .flatten();
        if record.is_none() {
            self.notice(path, code, None, true);
        }
        record
    }

    fn draft(&mut self, path: &str, raw: &[u8], record: &Record, kind: &str, owner: &str) {
        self.report.counts.drafts += 1;
        let Some(draft): Option<DraftHeader> =
            self.read(path, raw, RECORD_LIMIT, "invalid_draft_header")
        else {
            return;
        };
        if !id(&draft.body_id) || !revision(draft.revision) {
            self.notice(path, "invalid_draft_reference", None, true);
            return;
        }
        let meta = &record.custom_metadata;
        if number(meta, "updated") != Some(draft.updated_at)
            || meta.get("title").map(String::as_str).unwrap_or_default() != draft.fields.title
            || meta.get("summary").map(String::as_str).unwrap_or_default()
                != draft.fields.summary.chars().take(144).collect::<String>()
        {
            self.notice(path, "draft_metadata_mismatch", None, true);
        }
        let body_key = format!("{PREFIX}bodies/{kind}/{owner}/{}.md", draft.body_id);
        if let Some((_, text)) = self.edge(path, body_key, "missing_draft_body")
            && (text.len() > MARKDOWN_LIMIT || std::str::from_utf8(text).is_err())
        {
            self.notice(path, "invalid_draft_body", None, true);
        }
    }

    fn gate(&mut self, path: &str, raw: &[u8], record: &Record, kind: &str, owner: &str) {
        let Some(gate): Option<Gate> =
            self.read(path, raw, RECORD_LIMIT, "invalid_publication_state")
        else {
            return;
        };
        if !revision(gate.generation)
            || !serde_json::from_slice::<serde_json::Value>(raw)
                .is_ok_and(|value| value.get("visible").is_some())
        {
            self.notice(path, "invalid_publication_state", None, true);
        }
        let visible = gate.visible.is_some();
        let meta = &record.custom_metadata;
        if meta.get("visible").map(String::as_str) != Some(if visible { "1" } else { "0" }) {
            self.notice(path, "publication_visibility_mismatch", None, true);
        }
        if let Some(slug) = &gate.slug {
            if !canonical(slug) {
                self.notice(path, "invalid_canonical_slug", None, true);
            } else {
                let claim_key = format!("{PREFIX}publication/names/{kind}/{slug}.json");
                if let Some((_, raw)) =
                    self.edge(path, claim_key.clone(), "missing_canonical_claim")
                    && !serde_json::from_slice::<Claim>(raw)
                        .is_ok_and(|claim| matches!(claim, Claim::Canonical(ref id) if id == owner))
                {
                    self.notice(
                        path,
                        "canonical_claim_owner_mismatch",
                        Some(&claim_key),
                        true,
                    );
                }
            }
        }
        let Some(active) = gate.visible else {
            self.report.counts.withdrawn += 1;
            return;
        };
        self.report.counts.published += 1;
        if !id(&active.snapshot) || !revision(active.revision) {
            self.notice(path, "invalid_snapshot_reference", None, true);
            return;
        }
        let snapshot_key = format!(
            "{PREFIX}publication/snapshots/{kind}/{owner}/{}.json",
            active.snapshot
        );
        let Some((_, raw)) = self.edge(path, snapshot_key.clone(), "missing_public_snapshot")
        else {
            return;
        };
        let Some(snapshot): Option<Snapshot> = self.read(
            &snapshot_key,
            raw,
            SNAPSHOT_LIMIT,
            "invalid_public_snapshot",
        ) else {
            return;
        };
        if active.revision != snapshot.revision {
            self.notice(
                path,
                "snapshot_revision_mismatch",
                Some(&snapshot_key),
                true,
            );
        }
        self.snapshot(
            path,
            &snapshot_key,
            kind,
            &snapshot,
            &gate.slug,
            gate.original.as_ref(),
            meta,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn snapshot(
        &mut self,
        path: &str,
        snapshot_key: &str,
        kind: &str,
        snapshot: &Snapshot,
        slug: &Option<String>,
        original: Option<&Original>,
        meta: &BTreeMap<String, String>,
    ) {
        let fields = &snapshot.fields;
        let text = &fields.text;
        let title = if kind == "shorts" && text.title.trim().is_empty() {
            "无标题短记"
        } else {
            &text.title
        };
        let summary: String = if kind == "shorts" {
            Parser::new(&fields.markdown)
                .filter_map(|event| match event {
                    Event::Text(text) | Event::Code(text) => Some(text.into_string()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .take(144)
                .collect()
        } else {
            text.summary.chars().take(144).collect()
        };
        if meta.get("title").map(String::as_str) != Some(title)
            || meta.get("summary") != Some(&summary)
            || number(meta, "published_at") != Some(snapshot.published_at)
            || meta
                .get("first_published_at")
                .is_some_and(|stamp| stamp.parse::<i64>().ok() != snapshot.first_published_at)
            || meta.get("slug") != slug.as_ref()
            || meta.get("date") != text.date.as_ref()
            || meta.get("updated") != text.updated.as_ref()
            || meta.get("authors").is_some_and(|raw| {
                !serde_json::from_str::<Vec<String>>(raw)
                    .is_ok_and(|authors| authors == text.names())
            })
        {
            self.notice(
                path,
                "publication_metadata_mismatch",
                Some(snapshot_key),
                true,
            );
        }
        if original.is_some_and(|origin| {
            origin.date != text.date || Some(origin.first_at) != snapshot.first_published_at
        }) {
            self.notice(
                path,
                "original_publication_date_mismatch",
                Some(snapshot_key),
                true,
            );
        }
        let mut staged = BTreeSet::new();
        if snapshot.images.len() > MAX_PUBLIC_IMAGES {
            self.notice(snapshot_key, "too_many_public_images", None, true);
        }
        for name in snapshot.images.iter().take(MAX_PUBLIC_IMAGES) {
            let file = if id(name) {
                format!("{name}.png")
            } else {
                name.clone()
            };
            let key = format!("{PREFIX}media/{file}");
            if !is_record_path(&key) || name.ends_with(".png") || !staged.insert(file) {
                self.notice(snapshot_key, "invalid_public_media_list", None, true);
                continue;
            }
            self.edge(snapshot_key, key, "missing_public_media");
        }
        if fields.markdown.len() > MARKDOWN_LIMIT || (kind == "articles" && title.trim().is_empty())
        {
            self.notice(
                snapshot_key,
                "invalid_public_markdown_size_or_title",
                None,
                true,
            );
            return;
        }
        let Some(embedded) = public_media_refs(&fields.markdown) else {
            self.notice(
                snapshot_key,
                "invalid_public_markdown_reference",
                None,
                true,
            );
            return;
        };
        for missing in embedded.difference(&staged) {
            let key = format!("{PREFIX}media/{missing}");
            self.notice(
                snapshot_key,
                "unclaimed_public_media_reference",
                Some(&key),
                true,
            );
        }
        for extra in staged.difference(&embedded) {
            let key = format!("{PREFIX}media/{extra}");
            self.notice(
                snapshot_key,
                "unreferenced_public_media_claim",
                Some(&key),
                true,
            );
        }
    }

    fn claim(&mut self, path: &str, raw: &[u8], kind: &str, address: &str) {
        let Some(claim): Option<Claim> =
            self.read(path, raw, RECORD_LIMIT, "invalid_address_claim")
        else {
            return;
        };
        let (owner, legacy) = match claim {
            Claim::Canonical(owner) => {
                self.report.counts.canonical_claims += 1;
                (owner, false)
            }
            Claim::Legacy { legacy_owner } => {
                self.report.counts.legacy_claims += 1;
                (legacy_owner, true)
            }
        };
        if !id(&owner) || (!legacy && !canonical(address)) {
            self.notice(path, "invalid_address_claim", None, true);
            return;
        }
        let gate = format!("{PREFIX}publication/state/{kind}/{owner}.json");
        let draft = format!("{PREFIX}drafts/{kind}/{owner}");
        if !self.rows.contains_key(gate.as_str()) && !self.rows.contains_key(draft.as_str()) {
            self.notice(path, "missing_address_claim_owner", Some(&gate), true);
            return;
        }
        if !legacy
            && !self.rows.get(gate.as_str()).is_some_and(|(_, raw)| {
                serde_json::from_slice::<Gate>(raw)
                    .is_ok_and(|state| state.slug.as_deref() == Some(address))
            })
        {
            // Native publish may reserve a slug before a CAS fails. A bare
            // remaining claim is not publicly reachable without a matching gate.
            self.notice(path, "unbound_canonical_claim", Some(&gate), false);
        }
    }

    fn settings(&mut self, path: &str, raw: &[u8]) {
        self.report.counts.settings += 1;
        let Some(site): Option<SettingsVersion> =
            self.read(path, raw, SETTINGS_LIMIT, "invalid_site_settings")
        else {
            return;
        };
        if !revision(site.revision) || site.settings.title.trim().is_empty() {
            self.notice(path, "invalid_site_settings", None, true);
        }
        if let Some(icon) = site.settings.icon_id {
            if !id(&icon) {
                self.notice(path, "invalid_site_icon_reference", None, true);
                return;
            }
            for file in ICONS {
                let key = format!("{PREFIX}site/icons/{icon}/{file}");
                if let Some((_, data)) = self.edge(path, key.clone(), "missing_site_icon")
                    && !valid_icon(file, data)
                {
                    self.notice(path, "invalid_site_icon", Some(&key), true);
                }
            }
        }
    }

    fn avatar(&mut self, path: &str, raw: &[u8]) {
        self.report.counts.avatars += 1;
        let Some(avatar): Option<Avatar> =
            self.read(path, raw, RECORD_LIMIT, "invalid_author_avatar")
        else {
            return;
        };
        if let Some(image) = avatar.image {
            if !id(&image) {
                self.notice(path, "invalid_avatar_media_reference", None, true);
                return;
            }
            // An avatar setting must point to a stored PNG, but does not
            // imply that the author has any public byline (settings can precede it).
            self.edge(
                path,
                format!("{PREFIX}media/{image}.png"),
                "missing_avatar_media",
            );
        }
    }
}

fn revision(number: u64) -> bool {
    (1..=MAX_REVISION).contains(&number)
}

fn number(meta: &BTreeMap<String, String>, key: &str) -> Option<i64> {
    meta.get(key)?.parse().ok()
}

fn canonical(address: &str) -> bool {
    (1..=64).contains(&address.len())
        && !id(address)
        && address != "calendar"
        && address.split('-').all(|word| {
            !word.is_empty()
                && word
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}

fn unjson(name: &str) -> &str {
    name.strip_suffix(".json")
        .expect("verified JSON key suffix")
}

fn signature(file: &str, bytes: &[u8]) -> bool {
    match file.rsplit_once('.').map(|(_, ext)| ext) {
        Some("png") => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        Some("jpg") => bytes.starts_with(b"\xff\xd8\xff"),
        Some("gif") => bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a"),
        Some("webp") => bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"),
        _ => false,
    }
}

fn valid_icon(file: &str, bytes: &[u8]) -> bool {
    if !signature(file, bytes) || bytes.get(8..16) != Some(b"\0\0\0\x0dIHDR") {
        return false;
    }
    let width = bytes
        .get(16..20)
        .map(|v| u32::from_be_bytes(v.try_into().expect("width")));
    let height = bytes
        .get(20..24)
        .map(|v| u32::from_be_bytes(v.try_into().expect("height")));
    if file == "original.png" {
        return width.zip(height).is_some_and(|(w, h)| {
            (1..=1024).contains(&w) && (1..=1024).contains(&h) && w * h <= 262_144
        }) && bytes.len() <= 256 * 1024;
    }
    let side = file
        .strip_suffix(".png")
        .and_then(|value| value.parse::<u32>().ok());
    width.is_some() && width == side && height == side
}

fn public_media_refs(body: &str) -> Option<BTreeSet<String>> {
    let options =
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_HEADING_ATTRIBUTES;
    let mut found = BTreeSet::new();
    for event in Parser::new_ext(body, options) {
        match event {
            Event::Start(Tag::Image { dest_url, .. }) => {
                let file = dest_url.strip_prefix("/studio/media/")?;
                if !is_record_path(&format!("{PREFIX}media/{file}")) {
                    return None;
                }
                found.insert(file.to_owned());
                if found.len() > MAX_PUBLIC_IMAGES {
                    return None;
                }
            }
            Event::Start(Tag::Link { dest_url, .. })
                if dest_url.as_ref() == "/studio" || dest_url.starts_with("/studio/") =>
            {
                return None;
            }
            Event::Html(_) | Event::InlineHtml(_) => return None,
            _ => {}
        }
    }
    Some(found)
}

#[cfg(test)]
mod tests {
    use super::super::{encode_with_metadata, preview, verify};
    use super::*;
    use serde_json::{Value, json};
    use std::io::Cursor;

    const OWNER: &str = "aaaabbbbccccddddeeeeffff00001111";
    const BODY: &str = "aaabbbbccccddddeeeeffff000011112";
    const SNAP: &str = "baabbbbccccddddeeeeffff000011113";
    const PIC: &str = "caabbbbccccddddeeeeffff000011114";
    const ICON: &str = "daabbbbccccddddeeeeffff000011115";
    const AVATAR: &str = "eaabbbbccccddddeeeeffff000011116";
    const STRAY: &str = "faabbbbccccddddeeeeffff000011117";
    type Fixture = (
        BTreeMap<String, Vec<u8>>,
        BTreeMap<String, BTreeMap<String, String>>,
    );

    fn zip_key(relative: &str) -> String {
        format!("{PREFIX}{relative}")
    }

    fn put(records: &mut BTreeMap<String, Vec<u8>>, relative: &str, value: Value) {
        records.insert(zip_key(relative), serde_json::to_vec(&value).unwrap());
    }

    fn png(side: u32) -> Vec<u8> {
        let mut out = Vec::new();
        let writer = png::Encoder::new(&mut out, side, side);
        let mut writer = writer.write_header().unwrap();
        writer
            .write_image_data(&vec![100; (side * side) as usize])
            .unwrap();
        writer.finish().unwrap();
        out
    }

    fn meta(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect()
    }

    fn fixture() -> Fixture {
        let mut records = BTreeMap::new();
        let draft_path = format!("drafts/articles/{OWNER}");
        let gate_path = format!("publication/state/articles/{OWNER}.json");
        let snapshot_path = format!("publication/snapshots/articles/{OWNER}/{SNAP}.json");
        let image_path = format!("media/{PIC}.png");
        put(
            &mut records,
            &draft_path,
            json!({
                "revision": 2, "updated_at": 123, "body_id": BODY, "title": "Private title",
                "summary": "Private summary", "authors": "Person"
            }),
        );
        records.insert(
            zip_key(&format!("bodies/articles/{OWNER}/{BODY}.md")),
            b"private pending edits".to_vec(),
        );
        put(
            &mut records,
            &gate_path,
            json!({"generation": 1, "slug": "post", "visible": {"snapshot": SNAP, "revision": 1}}),
        );
        put(
            &mut records,
            &snapshot_path,
            json!({
                "revision": 1, "published_at": 456, "images": [PIC],
                "fields": {"title": "Public title", "summary": "Public summary", "authors": "Person",
                    "markdown": format!("Visible body\n\n![public](/studio/media/{PIC}.png)")}
            }),
        );
        put(
            &mut records,
            "publication/names/articles/post.json",
            json!(OWNER),
        );
        put(
            &mut records,
            "publication/names/articles/Old_Post.json",
            json!({"legacy_owner": OWNER}),
        );
        records.insert(zip_key(&image_path), png(1));
        // A private gallery image not used anywhere is valid and not published by the archive.
        records.insert(zip_key(&format!("media/{STRAY}.png")), png(2));
        put(
            &mut records,
            &format!("author-avatar/{AVATAR}.json"),
            json!({"image": PIC}),
        );
        put(
            &mut records,
            "site/current.json",
            json!({"revision": 1, "settings": {"title": "Site", "icon_id": ICON}}),
        );
        for (name, size) in std::iter::zip(ICONS, [8, 32, 180, 192, 512]) {
            records.insert(zip_key(&format!("site/icons/{ICON}/{name}")), png(size));
        }
        let metadata = BTreeMap::from([
            (
                zip_key(&draft_path),
                meta(&[
                    ("title", "Private title"),
                    ("summary", "Private summary"),
                    ("updated", "123"),
                ]),
            ),
            (
                zip_key(&gate_path),
                meta(&[
                    ("visible", "1"),
                    ("slug", "post"),
                    ("title", "Public title"),
                    ("summary", "Public summary"),
                    ("published_at", "456"),
                    ("authors", "[\"Person\"]"),
                ]),
            ),
            (
                zip_key(&image_path),
                meta(&[("filename", "private-source-name.png")]),
            ),
        ]);
        (records, metadata)
    }

    #[test]
    fn native_preview_reports_a_closed_graph_without_disclosing_metadata() {
        let (records, metadata) = fixture();
        let archive = encode_with_metadata(records, metadata).unwrap();
        assert!(verify(Cursor::new(&archive)).unwrap().graph.is_none());
        let preview = preview(Cursor::new(&archive)).unwrap();
        let report = preview.graph.as_ref().unwrap();
        assert!(report.ready, "{:?}", report.notices);
        assert_eq!(report.counts.drafts, 1);
        assert_eq!(report.counts.published, 1);
        assert_eq!(report.counts.legacy_claims, 1);
        assert_eq!(report.counts.canonical_claims, 1);
        assert_eq!(report.counts.media, 2);
        assert_eq!(report.counts.avatars, 1);
        assert_eq!(report.counts.settings, 1);
        assert!(report.notices.is_empty());
        assert!(preview.records.iter().any(|row| {
            row.custom_metadata
                .get("title")
                .is_some_and(|value| value == "Private title")
        }));
        let json = serde_json::to_string(&preview).unwrap();
        assert!(
            !json.contains("Private title")
                && !json.contains("private-source-name.png")
                && !json.contains("private pending edits")
        );
    }

    #[test]
    fn sha_valid_archive_can_have_blocking_missing_dependencies_and_wrong_revision() {
        let (mut records, mut metadata) = fixture();
        let photo = zip_key(&format!("media/{PIC}.png"));
        records.remove(&photo);
        metadata.remove(&photo);
        records.remove(&zip_key(&format!("bodies/articles/{OWNER}/{BODY}.md")));
        records.remove(&zip_key(&format!("site/icons/{ICON}/180.png")));
        put(
            &mut records,
            "publication/names/articles/post.json",
            json!({"legacy_owner": OWNER}),
        );
        let body = records
            .get_mut(&zip_key(&format!(
                "publication/snapshots/articles/{OWNER}/{SNAP}.json"
            )))
            .unwrap();
        let mut snapshot: Value = serde_json::from_slice(body).unwrap();
        snapshot["revision"] = 9.into();
        *body = serde_json::to_vec(&snapshot).unwrap();
        let archive = encode_with_metadata(records, metadata).unwrap();
        assert!(verify(Cursor::new(&archive)).is_ok());
        let report = preview(Cursor::new(&archive)).unwrap().graph.unwrap();
        assert!(!report.ready);
        for code in [
            "missing_draft_body",
            "snapshot_revision_mismatch",
            "missing_public_media",
            "missing_avatar_media",
            "missing_site_icon",
            "canonical_claim_owner_mismatch",
        ] {
            assert!(
                report
                    .notices
                    .iter()
                    .any(|issue| issue.code == code && issue.blocking),
                "{code}"
            );
        }
    }

    #[test]
    fn media_must_be_claimed_by_the_markup_and_by_the_current_snapshot() {
        let (mut records, metadata) = fixture();
        let body = records
            .get_mut(&zip_key(&format!(
                "publication/snapshots/articles/{OWNER}/{SNAP}.json"
            )))
            .unwrap();
        let mut snapshot: Value = serde_json::from_slice(body).unwrap();
        snapshot["images"] = json!([STRAY]);
        *body = serde_json::to_vec(&snapshot).unwrap();
        let archive = encode_with_metadata(records, metadata).unwrap();
        let report = preview(Cursor::new(&archive)).unwrap().graph.unwrap();
        assert!(!report.ready);
        assert!(
            report
                .notices
                .iter()
                .any(|issue| issue.code == "unclaimed_public_media_reference")
        );
        assert!(
            report
                .notices
                .iter()
                .any(|issue| issue.code == "unreferenced_public_media_claim")
        );

        let offset = archive
            .windows(b"private pending edits".len())
            .position(|bytes| bytes == b"private pending edits")
            .unwrap();
        let mut corrupt = archive;
        corrupt[offset] ^= 1;
        assert!(preview(Cursor::new(corrupt)).is_err());
    }

    #[test]
    fn oversized_public_media_claims_cannot_amplify_the_report() {
        let (mut records, metadata) = fixture();
        let body = records
            .get_mut(&zip_key(&format!(
                "publication/snapshots/articles/{OWNER}/{SNAP}.json"
            )))
            .unwrap();
        let mut snapshot: Value = serde_json::from_slice(body).unwrap();
        snapshot["images"] = json!(vec![PIC; 1000]);
        *body = serde_json::to_vec(&snapshot).unwrap();
        let archive = encode_with_metadata(records, metadata).unwrap();
        let report = preview(Cursor::new(&archive)).unwrap().graph.unwrap();
        assert!(!report.ready);
        assert!(
            report
                .notices
                .iter()
                .any(|notice| notice.code == "too_many_public_images")
        );
        assert!(report.notices.len() <= MAX_PUBLIC_IMAGES + 1);
    }
}
