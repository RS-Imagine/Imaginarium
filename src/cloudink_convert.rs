//! Offline bridge from a CloudInk v1 export to a *new native ZIP*.
//! This converter does not infer public site settings or write to any destination.
use crate::{
    cloudink_backup::{self, media},
    imaginarium_backup::{self, BackupError},
};
use chrono::{DateTime, NaiveDate, NaiveDateTime};
use pulldown_cmark::{Event, Options as MarkdownOptions, Parser, Tag};
use serde::{Deserialize, Deserializer, Serialize, de};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    io::{self, Cursor, Read, Seek, SeekFrom},
};
use zip::{CompressionMethod, ZipArchive};

const MAX_MANIFEST_BYTES: u64 = 2 * 1024 * 1024;
const MAX_MARKDOWN_BYTES: usize = 8 * 1024;

#[derive(Debug, Default)]
pub struct Options {
    /// Verified public source byline only; never use manifest.site.author.
    pub published_default_author: Option<String>,
    /// Explicit opt-in to drop the whole site settings object. It may include
    /// unpublished changes and cannot safely be applied as a public config.
    pub allow_omit_site_settings: bool,
    /// Convert verified PNG originals; omit only verified derived WebP siblings.
    pub include_png_media: bool,
    /// Required only for absolute image URLs from the verified old origin.
    pub source_origin: Option<String>,
}

#[derive(Debug)]
pub enum ConvertError {
    Source(io::Error),
    Destination(BackupError),
    Refused { path: String, reason: &'static str },
}

impl fmt::Display for ConvertError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Source(err) => write!(f, "无法验证 CloudInk ZIP：{err}"),
            Self::Destination(err) => write!(f, "无法生成原生 ZIP：{err}"),
            Self::Refused { path, reason } => write!(f, "{path}：{reason}"),
        }
    }
}

impl std::error::Error for ConvertError {}

impl From<io::Error> for ConvertError {
    fn from(err: io::Error) -> Self {
        Self::Source(err)
    }
}

impl From<zip::result::ZipError> for ConvertError {
    fn from(err: zip::result::ZipError) -> Self {
        Self::Source(err.into())
    }
}

impl From<BackupError> for ConvertError {
    fn from(err: BackupError) -> Self {
        Self::Destination(err)
    }
}

type Result<T> = std::result::Result<T, ConvertError>;

fn refuse(path: &str, reason: &'static str) -> ConvertError {
    ConvertError::Refused {
        path: path.to_owned(),
        reason,
    }
}

#[derive(Deserialize)]
struct Manifest {
    format: String,
    schema_version: u32,
    created_at: String,
    #[serde(deserialize_with = "unique_files")]
    files: BTreeMap<String, String>,
    images: Vec<Value>,
    site: Option<Value>,
}

#[derive(Deserialize)]
struct ArchiveImage {
    key: String,
    size: u64,
    sha256: String,
}

fn unique_files<'de, D: Deserializer<'de>>(
    source: D,
) -> std::result::Result<BTreeMap<String, String>, D::Error> {
    struct MapVisitor;

    impl<'de> de::Visitor<'de> for MapVisitor {
        type Value = BTreeMap<String, String>;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("unique backup file paths")
        }
        fn visit_map<M: de::MapAccess<'de>>(
            self,
            mut map: M,
        ) -> std::result::Result<Self::Value, M::Error> {
            let mut files = BTreeMap::new();
            while let Some((key, digest)) = map.next_entry()? {
                if files.insert(key, digest).is_some() {
                    return Err(de::Error::custom("duplicate CloudInk file path"));
                }
            }
            Ok(files)
        }
    }

    source.deserialize_map(MapVisitor)
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum Kind {
    Article,
    Short,
}

impl Kind {
    fn section(self) -> &'static str {
        match self {
            Self::Article => "articles",
            Self::Short => "shorts",
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Front {
    slug: String,
    date: String,
    title: Option<String>,
    description: Option<String>,
    updated: Option<String>,
    author: Option<String>,
    authors: Option<Vec<String>>,
    #[serde(default)]
    aliases: Vec<String>,
    #[serde(default)]
    draft: bool,
}

#[derive(Clone, PartialEq, Serialize)]
struct Text {
    // These remain civil dates, never an invented UTC timestamp for the text.
    date: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    updated: Option<String>,
    title: String,
    summary: String,
    authors: &'static str,
    author_names: Vec<String>,
    markdown: String,
}

struct Version {
    source_path: String,
    aliases: BTreeSet<String>,
    text: Text,
    images: BTreeSet<String>,
}

#[derive(Default)]
struct Pair {
    published: Option<Version>,
    draft: Option<Version>,
}

fn legacy_slug(value: &str) -> bool {
    (1..=100).contains(&value.len())
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

fn safe_legacy_slug(value: &str) -> bool {
    legacy_slug(value)
        && value != "calendar"
        && !(value.len() == 32
            && value
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
}

fn canonical_slug(value: &str) -> bool {
    safe_legacy_slug(value)
        && value.len() <= 64
        && value.split('-').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}

fn source_kind(path: &str) -> Option<(Kind, bool, &str)> {
    let (prefix, file) = path.split_once('/')?;
    let slug = file.strip_suffix(".md").filter(|slug| legacy_slug(slug))?;
    match prefix {
        "published" => Some((Kind::Article, true, slug)),
        "drafts" => Some((Kind::Article, false, slug)),
        "published-shorts" => Some((Kind::Short, true, slug)),
        "shorts" => Some((Kind::Short, false, slug)),
        _ => None,
    }
}

fn parsed_source(raw: &str) -> Option<(Front, &str)> {
    let raw = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    let (first, rest) = raw.split_once('\n')?;
    if first.strip_suffix('\r').unwrap_or(first) != "+++" {
        return None;
    }
    let mut offset = 0;
    for line in rest.split_inclusive('\n') {
        let boundary = offset;
        offset += line.len();
        if matches!(line, "+++\n" | "+++\r\n" | "+++") {
            let header = toml::from_str(&rest[..boundary]).ok()?;
            let tail = &rest[offset..];
            // models::serialize appends one structural blank line, and
            // models::parse_source removes that exact one rather than trimming.
            let body = tail
                .strip_prefix("\r\n")
                .or_else(|| tail.strip_prefix('\n'))
                .unwrap_or(tail);
            return Some((header, body));
        }
    }
    None
}

fn valid_day(raw: &str) -> bool {
    raw.len() == 10
        && !raw.starts_with("0000")
        && NaiveDate::parse_from_str(raw, "%Y-%m-%d").is_ok_and(|d| raw == d.to_string())
}

fn valid_minute(raw: &str) -> bool {
    raw.len() == 16
        && !raw.starts_with("00")
        && NaiveDateTime::parse_from_str(raw, "%Y-%m-%d %H:%M")
            .is_ok_and(|d| raw == d.format("%Y-%m-%d %H:%M").to_string())
}

fn byline(front: &Front, public: bool, options: &Options, path: &str) -> Result<Vec<String>> {
    let mut names = Vec::<String>::new();
    let raw: Vec<&str> = match &front.authors {
        Some(names) => names.iter().map(String::as_str).collect(),
        None => front.author.as_deref().into_iter().collect(),
    };
    for name in raw {
        let name = name.trim();
        if !name.is_empty() && !names.iter().any(|n| n == name) {
            names.push(name.to_owned());
        }
    }
    if public && names.is_empty() {
        let Some(author) = options
            .published_default_author
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            return Err(refuse(
                path,
                "公开署名依赖未核实的原站默认作者，请显式提供已核实的人名。",
            ));
        };
        names.push(author.to_owned());
    }
    if names
        .iter()
        .any(|name| name.encode_utf16().count() > 80 || name.chars().any(char::is_control))
        || serde_json::to_vec(&names).map_or(true, |encoded| encoded.len() > 600)
    {
        return Err(refuse(path, "署名超出当前 Imaginarium 上限，未截断。"));
    }
    Ok(names)
}

fn safe_link(value: &str) -> bool {
    let safe_segment = |part: &str| {
        !part.is_empty()
            && part
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    };
    if value
        .chars()
        .any(|ch| ch.is_whitespace() || ch.is_control() || ch == '\\')
    {
        return false;
    }
    if let Some(anchor) = value.strip_prefix('#') {
        return safe_segment(anchor);
    }
    if let Some(path) = value.strip_prefix('/') {
        return value != "/studio"
            && !value.starts_with("/studio/")
            && !value.contains("//")
            && path.split('/').enumerate().all(|(i, part)| {
                safe_segment(part) || (part.is_empty() && (i > 0 || path.is_empty()))
            });
    }
    ["https://", "http://"].iter().any(|prefix| {
        value.strip_prefix(prefix).is_some_and(|rest| {
            let host = rest.split(['/', '#', '?']).next().unwrap_or_default();
            !host.is_empty() && !host.contains('@')
        })
    })
}

fn validate_markdown(body: &str, path: &str, images: &BTreeSet<String>) -> Result<()> {
    if body.len() > MAX_MARKDOWN_BYTES {
        return Err(refuse(path, "正文超过当前 8 KiB 上限，未截断。"));
    }
    if body
        .chars()
        .any(|c| c.is_control() && !matches!(c, '\r' | '\n' | '\t'))
    {
        return Err(refuse(path, "含不能安全转换的控制字符。"));
    }
    for event in Parser::new_ext(body, MarkdownOptions::all()) {
        match event {
            Event::Start(Tag::Image { dest_url, .. }) => {
                let id = dest_url
                    .strip_prefix("/studio/media/")
                    .and_then(|name| name.strip_suffix(".png"));
                if id.is_none_or(|id| !images.contains(id)) {
                    return Err(refuse(path, "正文引用图片，但未能核实对应的 PNG 原件。"));
                }
            }
            Event::Html(_) | Event::InlineHtml(_) => {
                return Err(refuse(path, "正文含原始 HTML；本转换不会移除或信任它。"));
            }
            Event::InlineMath(_)
            | Event::DisplayMath(_)
            | Event::FootnoteReference(_)
            | Event::TaskListMarker(_)
            | Event::Start(
                Tag::FootnoteDefinition(_)
                | Tag::DefinitionList
                | Tag::Superscript
                | Tag::Subscript
                | Tag::BlockQuote(Some(_))
                | Tag::MetadataBlock(_),
            ) => {
                return Err(refuse(
                    path,
                    "正文含当前阅读器不支持的扩展 Markdown，未降级为普通文字。",
                ));
            }
            Event::Start(Tag::Heading {
                ref classes,
                ref attrs,
                ref id,
                ..
            }) if !classes.is_empty()
                || !attrs.is_empty()
                || id.as_ref().is_some_and(|s| {
                    !s.bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
                        || s.is_empty()
                }) =>
            {
                return Err(refuse(path, "正文含当前阅读器无法保留的标题属性。"));
            }
            Event::Start(Tag::Link { ref dest_url, .. }) if !safe_link(dest_url) => {
                return Err(refuse(path, "正文含当前阅读器无法安全保留的链接。"));
            }
            _ => {}
        }
    }
    Ok(())
}

fn version(
    kind: Kind,
    public: bool,
    slug: &str,
    path: &str,
    raw: &[u8],
    options: &Options,
    originals: &BTreeMap<String, String>,
) -> Result<Version> {
    let (front, markdown) = std::str::from_utf8(raw)
        .ok()
        .and_then(parsed_source)
        .ok_or_else(|| refuse(path, "无法完整解析 v1 TOML 原稿，未丢弃未知字段。"))?;
    if front.slug != slug || (public && front.draft) {
        return Err(refuse(path, "备份路径、原稿地址或公开状态互相矛盾。"));
    }
    if !safe_legacy_slug(slug) || front.aliases.iter().any(|alias| !safe_legacy_slug(alias)) {
        return Err(refuse(
            path,
            "原地址或旧地址无法在目标站无损保留（例如保留字或稿件 ID）。",
        ));
    }
    let names = byline(&front, public, options, path)?;
    match kind {
        Kind::Article => {
            if !valid_day(&front.date)
                || front
                    .updated
                    .as_ref()
                    .is_some_and(|date| !valid_day(date) || date < &front.date)
                || front
                    .title
                    .as_deref()
                    .is_none_or(|t| t.trim().is_empty() || t.chars().count() > 160)
                || front
                    .description
                    .as_deref()
                    .is_some_and(|summary| summary.chars().count() > 500)
            {
                return Err(refuse(
                    path,
                    "原标题、摘要或日期超出目标约束，未改写或截断。",
                ));
            }
        }
        Kind::Short => {
            if !valid_minute(&front.date)
                || front.updated.is_some()
                || front.title.is_some()
                || front.description.is_some()
            {
                return Err(refuse(
                    path,
                    "短记必须保留北京时间的分钟精度，且不能含文章专用字段。",
                ));
            }
        }
    }
    let (markdown, images) = if options.include_png_media {
        media::rewrite(markdown, options.source_origin.as_deref(), originals).map_err(|reason| {
            refuse(
                path,
                match reason {
                    "media_source_origin_not_verified" => {
                        "正文图片的绝对地址不属于已指定的旧站域名。"
                    }
                    "missing_verified_original_media" => {
                        "未找到对应的已核实原图，不能回退到派生图。"
                    }
                    "media_image_family_mismatch" => "图片的原图与派生地址不属于同一组。",
                    "raw_html_not_mapped" => "正文有无法转换的原始 HTML。",
                    "unresolved_cloudink_markdown_image" => "正文图片缺少有效的引用定义。",
                    "media_scan_limit" => "单份稿件的图片引用超出转换上限。",
                    _ => "正文有无法安全转换的图片引用，未改写或舍弃。",
                },
            )
        })?
    } else {
        (markdown.to_owned(), BTreeSet::new())
    };
    validate_markdown(&markdown, path, &images)?;
    let aliases = front
        .aliases
        .into_iter()
        .filter(|alias| alias != slug)
        .collect();
    Ok(Version {
        source_path: path.to_owned(),
        aliases,
        text: Text {
            date: front.date,
            updated: front.updated,
            title: front.title.unwrap_or_default(),
            summary: front.description.unwrap_or_default(),
            authors: "",
            author_names: names,
            markdown,
        },
        images,
    })
}

fn digest(kind: Kind, slug: &str, domain: &str) -> String {
    let key = format!("cloudink-v1/{}/{domain}/{slug}", kind.section());
    format!("{:x}", Sha256::digest(key))
}

fn support_zip<R: Read + Seek>(input: &mut R) -> Result<usize> {
    let length = input.seek(SeekFrom::End(0))?;
    if !(22..=imaginarium_backup::MAX_ARCHIVE_BYTES as u64).contains(&length) {
        return Err(refuse(
            "CloudInk ZIP",
            "源压缩包超出当前文本转换上限或不完整。",
        ));
    }
    input.seek(SeekFrom::End(-22))?;
    let mut frame = [0; 22];
    input.read_exact(&mut frame)?;
    let count = u16::from_le_bytes([frame[10], frame[11]]) as usize;
    if &frame[..8] != b"PK\x05\x06\0\0\0\0"
        || frame[8..10] != frame[10..12]
        || frame[20..22] != [0, 0]
        || count == 0
        || count > imaginarium_backup::MAX_RECORDS + 1
    {
        return Err(refuse(
            "CloudInk ZIP",
            "仅支持 CloudInk 网页导出的单卷、无注释 ZIP32。",
        ));
    }
    input.seek(SeekFrom::Start(0))?;
    Ok(count)
}

fn entry<R: Read + Seek>(archive: &mut ZipArchive<R>, name: &str, limit: u64) -> Result<Vec<u8>> {
    let mut object = archive.by_name(name)?;
    if !object.is_file()
        || object.encrypted()
        || object.compression() != CompressionMethod::Stored
        || object.size() > limit
        || object.size() != object.compressed_size()
    {
        return Err(refuse(
            "CloudInk ZIP",
            "条目不是 CloudInk 导出的未压缩常规文件，或大小超限。",
        ));
    }
    let mut bytes = Vec::with_capacity(object.size() as usize);
    let declared = object.size() as usize;
    object.read_to_end(&mut bytes)?;
    if bytes.len() != declared {
        return Err(refuse("CloudInk ZIP", "发现不完整的备份条目。"));
    }
    Ok(bytes)
}

fn inventory(values: Vec<Value>) -> Result<BTreeMap<String, ArchiveImage>> {
    let mut images = BTreeMap::new();
    for image in values {
        let image: ArchiveImage = serde_json::from_value(image)
            .map_err(|_| refuse("manifest.json", "图片清单缺少有效的路径、长度或 SHA-256。"))?;
        if !media::valid_key(&image.key) || images.insert(image.key.clone(), image).is_some() {
            return Err(refuse("manifest.json", "图片清单含无效或重复的路径。"));
        }
    }
    Ok(images)
}

fn add_images<R: Read + Seek>(
    native: &mut Native,
    zip: &mut ZipArchive<R>,
    images: &BTreeMap<String, ArchiveImage>,
) -> Result<BTreeMap<String, String>> {
    let mut originals = BTreeMap::new();
    let mut digests = BTreeMap::new();
    for (key, info) in images {
        let bytes = entry(zip, &format!("media/{key}"), 10 * 1024 * 1024)?;
        let hash = format!("{:x}", Sha256::digest(&bytes));
        if info.size != bytes.len() as u64 || info.sha256 != hash {
            return Err(refuse(
                key,
                "实际读取的图片字节与清单大小或 SHA-256 不一致。",
            ));
        }
        let (status, issue) = media::status(key, &bytes, &hash);
        if let Some((original, _)) = media::variant(key) {
            if status != media::Status::SignatureOnly
                || !matches!(issue, None | Some("media_over_target_byte_limit"))
                || !images.contains_key(original)
                || !original.ends_with(".png")
                || media::variant(original).is_some()
            {
                return Err(refuse(
                    key,
                    "派生图片无有效的同组 PNG 原图，不能用派生图替代原件。",
                ));
            }
            // Derived WebP was only a display variant. It is not imported or granted.
            continue;
        }
        if status != media::Status::ValidatedPng {
            return Err(refuse(
                key,
                "此轮只转换符合大小、尺寸及解码检查的非动画 PNG 原图。",
            ));
        }
        let id = hash[..32].to_owned();
        let destination = format!("studio/v1/media/{id}.png");
        match digests.get(&id) {
            Some(known) if known != &hash => {
                return Err(refuse(key, "原图标识冲突，未覆盖任何字节。"));
            }
            Some(_) => {} // the same bytes may be archived under several names
            None => {
                digests.insert(id.clone(), hash);
                native.record(destination.clone(), bytes, key)?;
                let filename = key.rsplit('/').next().unwrap_or(key);
                native.metadata.insert(
                    destination,
                    BTreeMap::from([("filename".to_owned(), filename.to_owned())]),
                );
            }
        }
        originals.insert(key.clone(), id);
    }
    Ok(originals)
}

/// Build a new native backup and verify its internal graph. Does not write files,
/// import into Studio, restore anything, or access the network.
pub fn convert<R: Read + Seek>(mut source: R, options: &Options) -> Result<Vec<u8>> {
    let count = support_zip(&mut source)?;
    let archive = {
        let mut archive = ZipArchive::new(&mut source)?;
        if archive.len() != count || archive.offset() != 0 {
            return Err(refuse(
                "CloudInk ZIP",
                "发现重复 ZIP 路径或不支持的前导数据。",
            ));
        }
        let raw_manifest = entry(&mut archive, "manifest.json", MAX_MANIFEST_BYTES)?;
        serde_json::from_slice::<Manifest>(&raw_manifest).map_err(|_| {
            refuse(
                "manifest.json",
                "清单无法完整解析，可能缺少创建时间或含重复路径。",
            )
        })?
    };
    if archive.format != "cloudink-backup" || archive.schema_version != 1 {
        return Err(refuse("manifest.json", "仅支持 CloudInk v1 格式。"));
    }
    if options
        .source_origin
        .as_deref()
        .is_some_and(|origin| !media::valid_origin(origin))
    {
        return Err(refuse("旧站地址", "必须是纯 HTTPS 域名，不含路径或端口。"));
    }
    if !archive.images.is_empty() && !options.include_png_media {
        return Err(refuse(
            "manifest.json",
            "清单包含图片，默认拒绝；如全部原图为受支持的 PNG，可显式启用 PNG 原图转换。",
        ));
    }
    if archive.site.is_some() && !options.allow_omit_site_settings {
        return Err(refuse(
            "manifest.json",
            "无法从备份判定网站设置的公开状态；须明确选择不迁移网站设置。",
        ));
    }
    let exported = DateTime::parse_from_rfc3339(&archive.created_at)
        .map_err(|_| refuse("manifest.json", "备份创建时间无效。"))?
        .timestamp_millis();
    let images = inventory(archive.images)?;
    source.seek(SeekFrom::Start(0))?;
    // Existing v1 preflight checks entries, checksums, paths and total size.
    cloudink_backup::inspect(&mut source, options.source_origin.as_deref())?;
    if support_zip(&mut source)? != count {
        return Err(refuse("CloudInk ZIP", "转换期间源文件的 ZIP 目录已变化。"));
    }
    let mut zip = ZipArchive::new(source)?;
    if zip.len() != count
        || zip.offset() != 0
        || count != archive.files.len() + images.len() + 1
        || zip.file_names().any(|name| {
            name != "manifest.json"
                && !name
                    .strip_prefix("content/")
                    .is_some_and(|key| archive.files.contains_key(key))
                && !name
                    .strip_prefix("media/")
                    .is_some_and(|key| images.contains_key(key))
        })
    {
        return Err(refuse("CloudInk ZIP", "转换期间源文件的条目已变化。"));
    }
    let mut native = Native::default();
    let originals = add_images(&mut native, &mut zip, &images)?;
    let mut pairs: BTreeMap<(Kind, String), Pair> = BTreeMap::new();
    for (path, expected) in &archive.files {
        let (kind, public, slug) = source_kind(path).ok_or_else(|| {
            refuse(
                "manifest.json",
                "含历史版本或不支持的内容条目，本转换不会将其舍弃。",
            )
        })?;
        let source = entry(&mut zip, &format!("content/{path}"), 4 * 1024 * 1024)?;
        // Bind the bytes consumed below to the first parsed manifest as well
        // as the full preflight; a file can change between independent reads.
        if format!("{:x}", Sha256::digest(&source)) != *expected {
            return Err(refuse(path, "实际读取的正文 SHA-256 与清单不一致。"));
        }
        let parsed = version(kind, public, slug, path, &source, options, &originals)?;
        let pair = pairs.entry((kind, slug.to_owned())).or_default();
        let slot = if public {
            &mut pair.published
        } else {
            &mut pair.draft
        };
        if slot.replace(parsed).is_some() {
            return Err(refuse(path, "同一原稿身份重复。"));
        }
    }

    for ((kind, slug), pair) in pairs {
        native.add(kind, &slug, pair, exported)?;
    }
    let archive = imaginarium_backup::encode_with_metadata(native.records, native.metadata)?;
    let preview = imaginarium_backup::preview(Cursor::new(archive.as_slice()))?;
    if let Some(issue) = preview
        .graph
        .as_ref()
        .and_then(|report| report.notices.iter().find(|n| n.blocking))
    {
        return Err(refuse(&issue.path, issue.code));
    }
    Ok(archive)
}

#[derive(Default)]
struct Native {
    records: BTreeMap<String, Vec<u8>>,
    metadata: BTreeMap<String, BTreeMap<String, String>>,
}

impl Native {
    fn record(&mut self, key: String, bytes: Vec<u8>, source_path: &str) -> Result<()> {
        if self.records.len() >= imaginarium_backup::MAX_RECORDS {
            return Err(refuse(source_path, "记录超出当前原生备份数量上限。"));
        }
        if self.records.insert(key, bytes).is_some() {
            return Err(refuse(
                source_path,
                "不同稿件或版本的地址发生冲突，未覆盖任何记录。",
            ));
        }
        Ok(())
    }

    fn json(&mut self, key: String, object: Value, path: &str) -> Result<()> {
        self.record(
            key,
            serde_json::to_vec(&object).map_err(|_| refuse(path, "无法序列化原生记录。"))?,
            path,
        )
    }

    fn add(&mut self, kind: Kind, slug: &str, pair: Pair, exported: i64) -> Result<()> {
        let section = kind.section();
        let draft = pair
            .draft
            .as_ref()
            .or(pair.published.as_ref())
            .expect("pair from an archive source");
        let public = pair.published.as_ref();
        let path = &draft.source_path;
        if let Some(public) = public {
            if public.text.date != draft.text.date {
                return Err(refuse(
                    path,
                    "公开与草稿的原发布日期不同，目标站不能无损合并。",
                ));
            }
            if public.aliases != draft.aliases {
                return Err(refuse(
                    path,
                    "公开与草稿的旧地址不同，合并会暴露待发布地址或丢失旧地址。",
                ));
            }
        }

        let owner_hash = digest(kind, slug, "owner");
        let body_hash = digest(kind, slug, "draft-body");
        let copy_hash = digest(kind, slug, "published-snapshot");
        let (owner, body_id, copy_id) = (&owner_hash[..32], &body_hash[..32], &copy_hash[..32]);
        let address = if canonical_slug(slug) {
            slug.to_owned()
        } else {
            format!("import-{}", &digest(kind, slug, "canonical")[..24])
        };
        let draft_rev = if public.is_some_and(|old| old.text != draft.text) {
            2
        } else {
            1
        };
        let draft_head = format!("studio/v1/drafts/{section}/{owner}");
        self.record(
            format!("studio/v1/bodies/{section}/{owner}/{body_id}.md"),
            draft.text.markdown.as_bytes().to_vec(),
            path,
        )?;
        let mut header =
            serde_json::to_value(&draft.text).map_err(|_| refuse(path, "无法构造草稿元数据。"))?;
        let fields = header
            .as_object_mut()
            .expect("text fields serialize to an object");
        fields.remove("markdown");
        fields.insert("body_id".to_owned(), json!(body_id));
        fields.insert("revision".to_owned(), json!(draft_rev));
        fields.insert("updated_at".to_owned(), json!(exported));
        self.json(draft_head.clone(), header, path)?;
        self.metadata.insert(
            draft_head,
            BTreeMap::from([
                ("title".to_owned(), draft.text.title.clone()),
                (
                    "summary".to_owned(),
                    draft.text.summary.chars().take(144).collect(),
                ),
                ("updated".to_owned(), exported.to_string()),
            ]),
        );

        // A draft-only canonical claim reserves the original address but
        // creates no live or withdrawn publication. Only the operator can publish.
        self.json(
            format!("studio/v1/publication/names/{section}/{address}.json"),
            json!(owner),
            path,
        )?;
        let mut aliases = draft.aliases.clone();
        if slug != address {
            aliases.insert(slug.to_owned());
        }
        for alias in aliases {
            self.json(
                format!("studio/v1/publication/names/{section}/{alias}.json"),
                json!({"legacy_owner":owner}),
                path,
            )?;
        }

        if let Some(public) = public {
            let path = &public.source_path;
            let text = &public.text;
            let gate = format!("studio/v1/publication/state/{section}/{owner}.json");
            let mut snapshot = json!({"revision":1,"published_at":exported,"first_published_at":exported,"fields":text});
            if !public.images.is_empty() {
                snapshot["images"] = json!(public.images);
            }
            self.json(
                format!("studio/v1/publication/snapshots/{section}/{owner}/{copy_id}.json"),
                snapshot,
                path,
            )?;
            self.json(
                gate.clone(),
                json!({
                    "slug":address,"generation":1,
                    "original":{"date":text.date,"first_at":exported},
                    "visible":{"snapshot":copy_id,"revision":1}
                }),
                path,
            )?;
            let summary: String = match kind {
                Kind::Article => text.summary.chars().take(144).collect(),
                Kind::Short => Parser::new(&text.markdown)
                    .filter_map(|event| match event {
                        Event::Text(value) | Event::Code(value) => Some(value.into_string()),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
                    .chars()
                    .take(144)
                    .collect(),
            };
            let title = if kind == Kind::Short {
                "无标题短记".to_owned()
            } else {
                text.title.clone()
            };
            let mut meta = BTreeMap::from([
                ("visible".to_owned(), "1".to_owned()),
                ("slug".to_owned(), address),
                ("title".to_owned(), title),
                ("summary".to_owned(), summary),
                ("date".to_owned(), text.date.clone()),
                ("published_at".to_owned(), exported.to_string()),
                ("first_published_at".to_owned(), exported.to_string()),
                (
                    "authors".to_owned(),
                    serde_json::to_string(&text.author_names)
                        .map_err(|_| refuse(path, "无法保留署名。"))?,
                ),
            ]);
            if let Some(updated) = &text.updated {
                meta.insert("updated".to_owned(), updated.clone());
            }
            self.metadata.insert(gate, meta);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::{ZipWriter, write::SimpleFileOptions};

    const CREATED: &str = "2026-06-25T12:34:56.123Z";
    type Records = BTreeMap<String, Value>;

    fn v1(entries: &[(&str, &str)], site: Value, images: Vec<Value>) -> Vec<u8> {
        v1_with_media(entries, site, images, &[])
    }

    fn v1_with_media(
        entries: &[(&str, &str)],
        site: Value,
        images: Vec<Value>,
        media: &[(&str, &[u8])],
    ) -> Vec<u8> {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        let mut files = BTreeMap::new();
        for (path, text) in entries {
            zip.start_file(format!("content/{path}"), stored).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
            files.insert(path, format!("{:x}", Sha256::digest(text)));
        }
        for (key, bytes) in media {
            zip.start_file(format!("media/{key}"), stored).unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.start_file("manifest.json", stored).unwrap();
        zip.write_all(
            &serde_json::to_vec(&json!({
                "format":"cloudink-backup", "schema_version":1, "created_at":CREATED,
                "files":files, "images":images, "site":site,
            }))
            .unwrap(),
        )
        .unwrap();
        zip.finish().unwrap().into_inner()
    }

    fn native(bytes: &[u8]) -> Records {
        let mut out = Records::new();
        let mut zip = ZipArchive::new(Cursor::new(bytes)).unwrap();
        for idx in 0..zip.len() {
            let mut record = zip.by_index(idx).unwrap();
            let path = record.name().to_owned();
            let mut data = Vec::new();
            record.read_to_end(&mut data).unwrap();
            let payload = if path.ends_with(".png") {
                json!(data)
            } else if path.ends_with(".md") {
                json!(String::from_utf8(data).unwrap())
            } else {
                serde_json::from_slice(&data).unwrap()
            };
            out.insert(path, payload);
        }
        out
    }

    #[test]
    fn png_original_bytes_are_private_except_exact_snapshot_grants() {
        let png = |value| {
            let mut bytes = Vec::new();
            let encoder = png::Encoder::new(&mut bytes, 1, 1);
            let mut w = encoder.write_header().unwrap();
            w.write_image_data(&[value]).unwrap();
            w.finish().unwrap();
            bytes
        };
        let public = png(12);
        let secret = png(34);
        let images: &[(&str, &[u8])] = &[
            ("uploads/live.png", &public),
            ("uploads/draft.png", &secret),
        ];
        let media = images.iter().map(|(key, bytes)| {
            json!({"key":key,"size":bytes.len(),"sha256":format!("{:x}",Sha256::digest(bytes))})
        }).collect();
        let public_md = "+++\nslug='post'\ntitle='live'\ndate='2024-01-01'\nauthor='甲'\n+++\n\n![A](/images/uploads/live.png)\n";
        let draft_md = "+++\nslug='post'\ntitle='draft'\ndate='2024-01-01'\nauthor='甲'\n+++\n\n![B](/images/uploads/draft.png)\n";
        let source = v1_with_media(
            &[
                ("published/post.md", public_md),
                ("drafts/post.md", draft_md),
            ],
            Value::Null,
            media,
            images,
        );
        assert!(convert(Cursor::new(&source), &Options::default()).is_err());
        let opts = Options {
            include_png_media: true,
            ..Options::default()
        };
        let output = convert(Cursor::new(&source), &opts).unwrap();
        let rows = native(&output);
        let public_id = format!("{:x}", Sha256::digest(&public))[..32].to_owned();
        let secret_id = format!("{:x}", Sha256::digest(&secret))[..32].to_owned();
        assert_eq!(
            rows.get(&format!("records/studio/v1/media/{public_id}.png")),
            Some(&json!(public))
        );
        assert_eq!(
            rows.get(&format!("records/studio/v1/media/{secret_id}.png")),
            Some(&json!(secret))
        );
        let snapshot = &rows
            .iter()
            .find(|(path, _)| path.contains("/snapshots/"))
            .unwrap()
            .1;
        assert_eq!(snapshot["images"], json!([public_id]));
        assert!(
            snapshot["fields"]["markdown"]
                .as_str()
                .unwrap()
                .contains(&public_id)
        );
        assert!(
            !snapshot["fields"]["markdown"]
                .as_str()
                .unwrap()
                .contains(&secret_id)
        );
        let draft = &rows
            .iter()
            .find(|(path, _)| path.contains("/bodies/"))
            .unwrap()
            .1;
        assert!(draft.as_str().unwrap().contains(&secret_id));
    }

    #[test]
    fn preserves_versions_aliases_text_author_order_and_short_wall_minute() {
        let source = v1(
            &[
                (
                    "published/Old_Post.md",
                    "+++\nslug = 'Old_Post'\ntitle = 'Public version'\ndescription = 'Public summary'\ndate = '2024-02-29'\nupdated = '2025-01-02'\nauthors = ['乙', '甲']\naliases = ['Former']\ndraft = false\n+++\n\nPublic text\n",
                ),
                (
                    "drafts/Old_Post.md",
                    "+++\nslug = 'Old_Post'\ntitle = 'Private edit'\ndate = '2024-02-29'\nupdated = '2025-02-02'\nauthor = '丙'\naliases = ['Former']\ndraft = true\n+++\n\n\nPrivate text\r\n",
                ),
                (
                    "published-shorts/note.md",
                    "+++\nslug = 'note'\ndate = '2025-01-01 00:01'\nauthor = '甲'\ndraft = false\n+++\n\nShort text\n",
                ),
                (
                    "shorts/secret.md",
                    "+++\nslug = 'secret'\ndate = '2024-12-31 23:59'\ndraft = true\n+++\n\nSecret short",
                ),
            ],
            Value::Null,
            Vec::new(),
        );
        let archive = convert(Cursor::new(&source), &Options::default()).unwrap();
        assert_eq!(
            archive,
            convert(Cursor::new(source), &Options::default()).unwrap()
        );
        let preview = imaginarium_backup::preview(Cursor::new(&archive))
            .unwrap()
            .graph
            .unwrap();
        assert!(preview.ready, "{:?}", preview.notices);
        let records = native(&archive);
        assert_eq!(preview.counts.published, 2);
        assert_eq!(preview.counts.drafts, 3);
        assert_eq!(preview.counts.legacy_claims, 2);
        assert!(
            preview
                .notices
                .iter()
                .any(|n| n.code == "unbound_canonical_claim" && !n.blocking)
        );
        assert!(
            records
                .keys()
                .all(|key| !key.starts_with("records/studio/v1/site/"))
        );
        let article = records
            .iter()
            .find(|(key, _)| key.starts_with("records/studio/v1/publication/snapshots/articles/"))
            .unwrap()
            .1;
        assert_eq!(article["fields"]["markdown"], "Public text\n");
        assert_eq!(article["fields"]["author_names"], json!(["乙", "甲"]));
        assert_eq!(article["fields"]["date"], "2024-02-29");
        assert_eq!(article["fields"]["updated"], "2025-01-02");
        assert_eq!(
            article["published_at"],
            DateTime::parse_from_rfc3339(CREATED)
                .unwrap()
                .timestamp_millis()
        );
        let draft = records
            .iter()
            .find(|(key, _)| key.starts_with("records/studio/v1/drafts/articles/"))
            .unwrap()
            .1;
        assert_eq!(draft["author_names"], json!(["丙"]));
        assert_eq!(draft["revision"], 2);
        assert_eq!(draft["updated"], "2025-02-02");
        let old_claim = &records["records/studio/v1/publication/names/articles/Old_Post.json"];
        assert!(old_claim["legacy_owner"].is_string());
        assert!(records.iter().any(|(path, val)| {
            path.starts_with("records/studio/v1/publication/names/articles/import-")
                && val == &old_claim["legacy_owner"]
        }));
        assert!(records.values().any(|value| value == "\nPrivate text\r\n"));
        let short = records
            .iter()
            .find(|(key, _)| key.starts_with("records/studio/v1/publication/snapshots/shorts/"))
            .unwrap()
            .1;
        assert_eq!(short["fields"]["date"], "2025-01-01 00:01");
        let secret = &records["records/studio/v1/publication/names/shorts/secret.json"];
        assert!(secret.is_string());
        assert!(!records.contains_key(&format!(
            "records/studio/v1/publication/state/shorts/{}.json",
            secret.as_str().unwrap()
        )));
    }

    #[test]
    fn requires_explicit_author_and_site_omission_and_never_reads_site_as_public() {
        let public = "+++\nslug='post'\ntitle='Test'\ndate='2024-01-01'\nauthor='Do not inherit'\nauthors=[]\n+++\n\nTest body";
        let source = v1(
            &[("published/post.md", public)],
            json!({"title":"Private settings","author":"Private author"}),
            Vec::new(),
        );
        let denied = convert(Cursor::new(&source), &Options::default())
            .unwrap_err()
            .to_string();
        assert!(denied.contains("不迁移网站设置"));
        let omit = Options {
            allow_omit_site_settings: true,
            ..Options::default()
        };
        let denied = convert(Cursor::new(&source), &omit)
            .unwrap_err()
            .to_string();
        assert!(denied.contains("核实"));
        let approved = Options {
            published_default_author: Some("Verified author".into()),
            ..omit
        };
        let archive = convert(Cursor::new(&source), &approved).unwrap();
        let records = native(&archive);
        let snapshot = records
            .iter()
            .find(|(key, _)| key.starts_with("records/studio/v1/publication/snapshots/"))
            .unwrap()
            .1;
        assert_eq!(
            snapshot["fields"]["author_names"],
            json!(["Verified author"])
        );
        assert!(
            !serde_json::to_string(&records)
                .unwrap()
                .contains("Private author")
        );
        assert!(
            !serde_json::to_string(&records)
                .unwrap()
                .contains("Do not inherit")
        );
    }

    #[test]
    fn rejects_media_history_unsafe_markup_future_aliases_and_conflicting_original_date() {
        let good =
            "+++\nslug='post'\ntitle='Test'\ndate='2024-01-01'\nauthor='Author'\n+++\n\nTest";
        let image_ref = format!("{good} ![img](/images/uploads/one.png)");
        let html = format!("{good}\n\n<script>no</script>");
        let math = format!("{good}\n\n$x^2$");
        let other_date = good.replace("2024-01-01", "2024-01-02");
        let new_alias = good.replace(
            "author='Author'\n",
            "author='Author'\naliases=['NotPublic']\n",
        );
        let conflict_slug = good
            .replace("slug='post'", "slug='same'")
            .replace("title='Test'", "title='Other'");
        let claimed = good.replace("author='Author'\n", "author='Author'\naliases=['same']\n");
        let cases = [
            (
                v1(
                    &[("published/post.md", &image_ref)],
                    Value::Null,
                    Vec::new(),
                ),
                "引用图片",
            ),
            (
                v1(&[("published/post.md", &html)], Value::Null, Vec::new()),
                "原始 HTML",
            ),
            (
                v1(&[("published/post.md", &math)], Value::Null, Vec::new()),
                "扩展 Markdown",
            ),
            (
                v1(
                    &[("published/post.md", good), ("drafts/post.md", &other_date)],
                    Value::Null,
                    Vec::new(),
                ),
                "原发布日期不同",
            ),
            (
                v1(
                    &[("published/post.md", good), ("drafts/post.md", &new_alias)],
                    Value::Null,
                    Vec::new(),
                ),
                "旧地址不同",
            ),
            (
                v1(
                    &[
                        ("published/post.md", &claimed),
                        ("drafts/same.md", &conflict_slug),
                    ],
                    Value::Null,
                    Vec::new(),
                ),
                "地址发生冲突",
            ),
            (
                v1(&[("history/post/abc.md", good)], Value::Null, Vec::new()),
                "历史版本",
            ),
            (
                v1(&[], Value::Null, vec![json!({"key":"uploads/some.png"})]),
                "清单包含图片",
            ),
        ];
        for (source, expected) in cases {
            assert!(
                convert(Cursor::new(source), &Options::default())
                    .unwrap_err()
                    .to_string()
                    .contains(expected),
                "{expected}"
            );
        }
    }
}
