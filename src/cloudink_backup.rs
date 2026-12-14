//! Native-only preflight for CloudInk's version-1 backup. No extract or upload.
use chrono::{NaiveDate, NaiveDateTime};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{self, Read, Seek},
};

const MAX_ARCHIVE_BYTES: u64 = 160_000_000;
const MAX_ENTRIES: usize = 12_000;
const MAX_MANIFEST: u64 = 16_120_000;
const MAX_TEXT: u64 = 4 * 1024 * 1024;
const MAX_MEDIA: u64 = 10 * 1024 * 1024;
const TARGET_MARKDOWN: usize = 8 * 1024;

pub(crate) use crate::cloudink_media as media;

#[derive(Deserialize)]
struct Manifest {
    format: String,
    schema_version: u32,
    files: BTreeMap<String, String>,
    images: Vec<Image>,
    site: Option<SiteMedia>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SiteMedia {
    about: Option<String>,
    home_illustration: Option<String>,
    site_icon: Option<String>,
    #[serde(default)]
    author_avatars: BTreeMap<String, String>,
}

#[derive(Deserialize)]
struct Image {
    key: String,
    size: u64,
    sha256: String,
}

#[derive(Deserialize)]
struct Front {
    slug: String,
    date: String,
    title: Option<String>,
    updated: Option<String>,
    author: Option<String>,
    authors: Option<Vec<String>>,
    #[serde(default)]
    aliases: Vec<String>,
    #[serde(default)]
    draft: bool,
}

#[derive(Default, Serialize)]
pub struct Report {
    articles: Counts,
    shorts: Counts,
    historical_versions: usize,
    media: usize,
    media_references: media::Audit,
    multi_author_versions: usize,
    notices: Vec<Notice>,
}

#[derive(Default, Serialize)]
struct Counts {
    published: usize,
    drafts: usize,
    with_both_versions: usize,
}

#[derive(Serialize)]
struct Notice {
    path: String,
    code: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    media_key: Option<String>,
}

impl Report {
    fn notice(&mut self, path: &str, code: &'static str) {
        self.notices.push(Notice {
            path: path.to_owned(),
            code,
            media_key: None,
        });
    }

    fn scan_media(
        &mut self,
        path: &str,
        scope: media::Scope,
        scan: media::Scan,
        inventory: &BTreeMap<String, media::Status>,
    ) {
        let notices = &mut self.notices;
        self.media_references
            .add(path, scope, scan, inventory, |code, key| {
                notices.push(Notice {
                    path: path.to_owned(),
                    code,
                    media_key: key.map(str::to_owned),
                });
            });
    }
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn stored_entry(name: &str) -> bool {
    !name.is_empty()
        && !name.contains('\\')
        && !name.chars().any(char::is_control)
        && name
            .split('/')
            .all(|part| !matches!(part, "" | "." | "..") && !part.contains(':'))
}

fn cloudink_slug(slug: &str) -> bool {
    (1..=100).contains(&slug.len())
        && slug
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

// Keep this preflight strict until explicit alias mapping is implemented.
fn current_slug(slug: &str) -> bool {
    (1..=64).contains(&slug.len())
        && slug != "calendar"
        && !(slug.len() == 32
            && slug
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
        && slug.split('-').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}

fn digest_matches(bytes: &[u8], expected: &str) -> bool {
    expected.len() == 64 && format!("{:x}", Sha256::digest(bytes)) == expected
}

fn bytes<R: Read + Seek>(
    zip: &mut zip::ZipArchive<R>,
    name: &str,
    limit: u64,
) -> io::Result<Vec<u8>> {
    let entry = zip.by_name(name)?;
    if entry.is_dir() || entry.is_symlink() || entry.size() > limit {
        return Err(invalid("备份条目类型无效或超过安全大小。"));
    }
    let declared = entry.size();
    let mut output = Vec::new();
    entry.take(limit + 1).read_to_end(&mut output)?;
    if output.len() as u64 != declared || declared > limit {
        return Err(invalid("备份条目大小不一致。"));
    }
    Ok(output)
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Article,
    Short,
}

fn source(path: &str) -> Option<(Kind, bool, &str)> {
    let (prefix, file) = path.split_once('/')?;
    let slug = file.strip_suffix(".md")?;
    if !cloudink_slug(slug) {
        return None;
    }
    let (kind, public) = match prefix {
        "published" => (Kind::Article, true),
        "drafts" => (Kind::Article, false),
        "published-shorts" => (Kind::Short, true),
        "shorts" => (Kind::Short, false),
        _ => return None,
    };
    Some((kind, public, slug))
}

fn frontmatter(raw: &str) -> Option<(Front, &str)> {
    let raw = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    let mut lines = raw.split_inclusive('\n');
    if lines.next()?.trim() != "+++" {
        return None;
    }
    let mut head = String::new();
    let mut end = raw.len() - lines.clone().map(str::len).sum::<usize>();
    for line in lines {
        end += line.len();
        if line.trim() == "+++" {
            return Some((toml::from_str(&head).ok()?, raw.get(end..)?));
        }
        head.push_str(line);
    }
    None
}

fn date_only(raw: &str) -> bool {
    NaiveDate::parse_from_str(raw, "%Y-%m-%d")
        .is_ok_and(|date| !raw.starts_with("0000") && date.format("%Y-%m-%d").to_string() == raw)
}

fn short_time(raw: &str) -> bool {
    NaiveDateTime::parse_from_str(raw, "%Y-%m-%d %H:%M").is_ok_and(|date| {
        !raw.starts_with("0000") && date.format("%Y-%m-%d %H:%M").to_string() == raw
    })
}

fn assess(
    report: &mut Report,
    identities: &mut BTreeMap<(Kind, String), u8>,
    claims: &mut BTreeMap<(Kind, String), String>,
    path: &str,
    raw: &[u8],
    inventory: &BTreeMap<String, media::Status>,
    source_origin: Option<&str>,
) -> io::Result<()> {
    if let Some((kind, public, slug)) = source(path) {
        let versions = identities.entry((kind, slug.to_owned())).or_default();
        *versions |= if public { 2 } else { 1 };
        let counts = match kind {
            Kind::Article => &mut report.articles,
            Kind::Short => &mut report.shorts,
        };
        if public {
            counts.published += 1;
        } else {
            counts.drafts += 1;
        }
        let Some((front, body)) = std::str::from_utf8(raw).ok().and_then(frontmatter) else {
            report.notice(path, "invalid_front_matter");
            return Ok(());
        };
        if front.slug != slug {
            report.notice(path, "path_slug_mismatch");
        }
        if public && front.draft {
            report.notice(path, "published_source_marked_draft");
        }
        report.scan_media(
            path,
            if public && !front.draft {
                media::Scope::Published
            } else {
                media::Scope::Draft
            },
            media::markdown(body, source_origin),
            inventory,
        );
        match kind {
            Kind::Article => {
                if front
                    .title
                    .as_ref()
                    .is_none_or(|value| value.trim().is_empty())
                {
                    report.notice(path, "missing_article_title");
                }
                if !date_only(&front.date) || front.updated.as_ref().is_some_and(|x| !date_only(x))
                {
                    report.notice(path, "invalid_article_date");
                }
            }
            Kind::Short if !short_time(&front.date) => {
                report.notice(path, "invalid_short_local_time")
            }
            Kind::Short => {}
        }
        if body.trim_start_matches(['\r', '\n']).len() > TARGET_MARKDOWN {
            report.notice(path, "markdown_over_current_worker_limit");
        }
        let byline = front
            .authors
            .unwrap_or_else(|| front.author.into_iter().collect());
        let names: BTreeSet<_> = byline
            .iter()
            .map(|name| name.trim())
            .filter(|name| !name.is_empty())
            .collect();
        if names.is_empty() && public {
            report.notice(path, "requires_verified_published_site_author");
        } else if names.len() > 1 {
            report.multi_author_versions += 1;
        }
        if !front.aliases.is_empty() {
            report.notice(path, "historical_aliases_need_mapping");
        }
        for key in std::iter::once(slug).chain(front.aliases.iter().map(String::as_str)) {
            if !current_slug(key) {
                report.notice(path, "address_needs_mapping");
            }
            if let Some(owner) = claims.get(&(kind, key.to_owned())) {
                if owner != slug {
                    report.notice(path, "address_collision");
                }
            } else {
                claims.insert((kind, key.to_owned()), slug.to_owned());
            }
        }
        return Ok(());
    }
    if let Some((slug, label)) = path
        .strip_prefix("history/")
        .and_then(|p| p.split_once('/'))
        && cloudink_slug(slug)
        && label.strip_suffix(".md").is_some_and(|name| {
            !name.is_empty()
                && name
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b) || b == b'-')
        })
    {
        report.historical_versions += 1;
        return Ok(());
    }
    Err(invalid("备份包含不支持的内容路径。"))
}

pub fn inspect<R: Read + Seek>(input: R, source_origin: Option<&str>) -> io::Result<Report> {
    if source_origin.is_some_and(|origin| !media::valid_origin(origin)) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "旧站地址必须是纯 HTTPS 域名，不含路径或端口。",
        ));
    }
    let mut zip = zip::ZipArchive::new(input)?;
    if zip.len() > MAX_ENTRIES {
        return Err(invalid("备份条目过多。"));
    }
    let mut entries = BTreeSet::new();
    let mut total = 0u64;
    for i in 0..zip.len() {
        let item = zip.by_index_raw(i)?;
        if !stored_entry(item.name())
            || item.is_dir()
            || item.is_symlink()
            || !entries.insert(item.name().to_owned())
        {
            return Err(invalid("备份包含重复、目录或不安全的条目。"));
        }
        total = total.saturating_add(item.size());
    }
    if total > MAX_ARCHIVE_BYTES {
        return Err(invalid("备份展开后超过 160 MB。"));
    }
    let manifest: Manifest =
        serde_json::from_slice(&bytes(&mut zip, "manifest.json", MAX_MANIFEST)?)
            .map_err(|_| invalid("无法读取 CloudInk 备份清单。"))?;
    if manifest.format != "cloudink-backup" || manifest.schema_version != 1 {
        return Err(invalid("仅支持 CloudInk 网站备份 v1。"));
    }
    let mut report = Report::default();
    let mut identities = BTreeMap::new();
    let mut claims = BTreeMap::new();
    let mut inventory = BTreeMap::new();
    entries.remove("manifest.json");
    for image in manifest.images {
        let name = format!("media/{}", image.key);
        if !media::valid_key(&image.key) || !entries.remove(&name) {
            return Err(invalid("备份图片路径缺失、重复或格式不符。"));
        }
        let input = bytes(&mut zip, &name, MAX_MEDIA)?;
        if input.len() as u64 != image.size || !digest_matches(&input, &image.sha256) {
            return Err(invalid("图片大小或 SHA-256 与备份清单不符。"));
        }
        let (status, notice) = media::status(&image.key, &input, &image.sha256);
        if let Some(code) = notice {
            report.notice(&image.key, code);
        }
        inventory.insert(image.key, status);
        report.media += 1;
    }
    for (path, expected) in manifest.files {
        let name = format!("content/{path}");
        if !entries.remove(&name) {
            return Err(invalid("备份缺少清单列出的 Markdown。"));
        }
        let input = bytes(&mut zip, &name, MAX_TEXT)?;
        if !digest_matches(&input, &expected) {
            return Err(invalid("Markdown SHA-256 与备份清单不符。"));
        }
        assess(
            &mut report,
            &mut identities,
            &mut claims,
            &path,
            &input,
            &inventory,
            source_origin,
        )?;
    }
    // CloudInk v1 picks draft-site.json when it exists. Site settings cannot
    // establish public visibility, even if they reference a verified archive object.
    if let Some(site) = manifest.site {
        let scope = media::Scope::SiteUnverified;
        if let Some(about) = site.about {
            report.scan_media(
                "manifest.json/site/about",
                scope,
                media::markdown(&about, source_origin),
                &inventory,
            );
        }
        for (path, key) in [
            (
                "manifest.json/site/homeIllustration",
                site.home_illustration.filter(|k| k != "default"),
            ),
            ("manifest.json/site/siteIcon", site.site_icon),
        ] {
            if let Some(key) = key.filter(|key| !key.is_empty()) {
                report.scan_media(path, scope, media::Scan::asset(&key), &inventory);
            }
        }
        for key in site.author_avatars.into_values().collect::<BTreeSet<_>>() {
            report.scan_media(
                "manifest.json/site/authorAvatars",
                scope,
                media::Scan::asset(&key),
                &inventory,
            );
        }
    }
    report.media_references.summarize(&inventory);
    if !entries.is_empty() {
        return Err(invalid("备份包含未登记的条目。"));
    }
    for ((kind, _), mask) in identities {
        if mask == 3 {
            match kind {
                Kind::Article => report.articles.with_both_versions += 1,
                Kind::Short => report.shorts.with_both_versions += 1,
            }
        }
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};

    fn fixture(valid_hash: bool) -> Cursor<Vec<u8>> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let mut entries = BTreeMap::new();
        let data = [
            (
                "published/article.md",
                "+++\nslug = 'article'\ntitle = '文章'\ndate = '2024-12-01'\nauthors = ['甲', '乙']\naliases = ['Old_Article']\n+++\n公开稿",
            ),
            (
                "drafts/article.md",
                "+++\nslug = 'article'\ntitle = '修改'\ndate = '2024-12-01'\nauthor = '甲'\ndraft = true\n+++\n未发布修改",
            ),
            (
                "published-shorts/note.md",
                "+++\nslug = 'note'\ndate = '2024-12-01 23:58'\nauthors = []\nauthor = '不能作为回退'\n+++\n短记",
            ),
            (
                "shorts/bad.md",
                "+++\nslug = 'bad'\ndate = '2024-02-30 23:58'\n+++\n错误日期",
            ),
        ];
        for (path, body) in data {
            entries.insert(
                path,
                if valid_hash {
                    format!("{:x}", Sha256::digest(body))
                } else {
                    String::new()
                },
            );
            zip.start_file(
                format!("content/{path}"),
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
            zip.write_all(body.as_bytes()).unwrap();
        }
        zip.start_file("manifest.json", zip::write::SimpleFileOptions::default())
            .unwrap();
        serde_json::to_writer(&mut zip, &serde_json::json!({"format":"cloudink-backup","schema_version":1,"files":entries,"images":[]})).unwrap();
        zip.finish().unwrap()
    }

    #[test]
    fn separates_publication_and_draft_and_checks_legacy_fields() {
        let checked = inspect(fixture(true), None).unwrap();
        assert_eq!(checked.articles.published, 1);
        assert_eq!(checked.articles.drafts, 1);
        assert_eq!(checked.articles.with_both_versions, 1);
        assert_eq!(checked.shorts.published, 1);
        assert_eq!(checked.shorts.drafts, 1);
        assert_eq!(checked.multi_author_versions, 1);
        for code in [
            "historical_aliases_need_mapping",
            "address_needs_mapping",
            "requires_verified_published_site_author",
            "invalid_short_local_time",
        ] {
            assert!(
                checked.notices.iter().any(|notice| notice.code == code),
                "{code}"
            );
        }
    }

    #[test]
    fn refuses_checksum_mismatch_and_non_archive() {
        assert!(inspect(fixture(false), None).is_err());
        assert!(inspect(Cursor::new([]), None).is_err());
    }

    fn png() -> Vec<u8> {
        let mut bytes = Vec::new();
        let encoder = png::Encoder::new(&mut bytes, 1, 1);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&[130]).unwrap();
        writer.finish().unwrap();
        bytes
    }

    fn media_fixture(
        documents: &[(&str, String)],
        pictures: &[(&str, &[u8])],
        site: serde_json::Value,
        bad_media_sha: bool,
    ) -> Cursor<Vec<u8>> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default();
        let mut entries = BTreeMap::new();
        let mut images = Vec::new();
        for (path, body) in documents {
            zip.start_file(format!("content/{path}"), options).unwrap();
            zip.write_all(body.as_bytes()).unwrap();
            entries.insert(path, format!("{:x}", Sha256::digest(body)));
        }
        for (key, bytes) in pictures {
            zip.start_file(format!("media/{key}"), options).unwrap();
            zip.write_all(bytes).unwrap();
            images.push(serde_json::json!({
                "key":key, "size":bytes.len(),
                "sha256":if bad_media_sha { "0".repeat(64) } else { format!("{:x}", Sha256::digest(bytes)) }
            }));
        }
        zip.start_file("manifest.json", options).unwrap();
        serde_json::to_writer(&mut zip, &serde_json::json!({
            "format":"cloudink-backup","schema_version":1,"files":entries,"images":images,"site":site,
        })).unwrap();
        zip.finish().unwrap()
    }

    const POST: &str = "+++\nslug='post'\ntitle='Post'\nauthor='A'\ndate='2025-02-01'\n+++\n\n";
    const SHORT: &str = "+++\nslug='short'\nauthor='B'\ndate='2025-02-01 00:01'\n+++\n\n";

    #[test]
    fn maps_cloudink_html_to_original_and_tracks_each_source_scope_separately() {
        let raster = png();
        let digest = format!("{:x}", Sha256::digest(&raster));
        let original = format!("uploads/sha256/{digest}.png");
        let preview = format!("{original}.w1280.webp");
        let published = format!(
            "{POST}<img src=\"/images/{preview}\" alt=\"图 &amp; 图\" width=\"2048\" height=\"1024\" srcset=\"/images/{preview} 1280w, /images/{original} 2048w\" sizes=\"(max-width: 759px) calc(100vw - 44px), 720px\" data-full-src=\"/images/{original}\">\n\n```html\n<img src=\"/images/uploads/literal.png\">\n```\n",
        );
        let draft = format!("{POST}![图][chosen]\n\n[chosen]: /api/image?key=uploads%2Fdraft.png");
        let short = format!("{SHORT}![primary](https://legacy.example/images/{original})");
        let input = media_fixture(
            &[
                ("published/post.md", published),
                ("drafts/post.md", draft),
                ("published-shorts/short.md", short),
            ],
            &[
                (&original, &raster),
                (&preview, b"RIFF\0\0\0\0WEBP"),
                ("uploads/draft.png", &raster),
                ("uploads/site.png", &raster),
                ("uploads/literal.png", &raster),
            ],
            serde_json::json!({
                "about": "![private site](/images/uploads/site.png)",
                "authorAvatars": {"A":"uploads/site.png"},
            }),
            false,
        );
        let default = inspect(input.clone(), None).unwrap();
        assert!(
            default
                .notices
                .iter()
                .any(|n| n.code == "media_source_origin_not_verified")
        );
        let report = inspect(input, Some("https://legacy.example")).unwrap();
        assert!(
            !report
                .notices
                .iter()
                .any(|n| n.code == "media_source_origin_not_verified")
        );
        let audit = serde_json::to_value(report.media_references).unwrap();
        assert_eq!(audit["referenced_published"], 2);
        assert_eq!(audit["referenced_draft_only"], 1);
        assert_eq!(audit["referenced_site_only"], 1);
        assert_eq!(audit["not_found_in_audited_references"], 1);
        let docs = audit["documents"].as_array().unwrap();
        let by_path = |path: &str| docs.iter().find(|row| row["path"] == path).unwrap();
        let post = by_path("published/post.md");
        assert_eq!(post["scope"], "published");
        assert_eq!(post["images"][0]["original_key"], original);
        assert_eq!(post["images"][0]["status"], "validated_png");
        assert_eq!(post["images"][0]["variants"][0]["key"], preview);
        for (path, scope, key) in [
            ("drafts/post.md", "draft", "uploads/draft.png"),
            ("published-shorts/short.md", "published", original.as_str()),
            (
                "manifest.json/site/about",
                "site_unverified",
                "uploads/site.png",
            ),
        ] {
            let row = by_path(path);
            assert_eq!(row["scope"], scope);
            assert_eq!(row["images"][0]["original_key"], key);
        }
    }

    #[test]
    fn detects_missing_original_wrong_format_unsafe_urls_and_unrelated_image_families() {
        let post = format!(
            concat!(
                "{}![missing](/images/uploads/missing.png.w640.webp)\n\n",
                "![wrong MIME](/images/uploads/disguised.png)\n\n",
                "![bad content address](/images/uploads/sha256/{}.png)\n\n",
                "![unknown host](https://evil.example/images/uploads/unreferenced.png)\n\n",
                "![two keys](/api/image?key=uploads%2Funreferenced.png&key=uploads%2Fother.png)\n\n",
                "![double encoding](/images/uploads%252Funreferenced.png)\n\n",
                "![dot segment](/images/uploads/%2E%2E/uploads/unreferenced.png)\n\n",
                "<img src=\"/images/uploads/missing.png.w640.webp\" data-full-src=\"/images/uploads/unreferenced.png\">\n\n",
                "<img src=\"/images/uploads/unreferenced.png\" onerror=\"bad()\">\n\n",
                "<img src=\"/images/uploads/unreferenced.png\" src=\"/images/uploads/other.png\">\n",
            ),
            POST,
            "0".repeat(64)
        );
        let zero_key = format!("uploads/sha256/{}.png", "0".repeat(64));
        let raster = png();
        let source = media_fixture(
            &[("published/post.md", post)],
            &[
                ("uploads/missing.png.w640.webp", b"RIFF\0\0\0\0WEBP"),
                ("uploads/disguised.png", b"GIF89a"),
                ("uploads/unreferenced.png", &raster),
                (&zero_key, &raster),
            ],
            serde_json::Value::Null,
            false,
        );
        let report = inspect(source, Some("https://legacy.example")).unwrap();
        for code in [
            "missing_original_media",
            "invalid_original_media",
            "media_type_mismatch",
            "media_key_digest_mismatch",
            "unsafe_or_unsupported_media_reference",
            "media_source_origin_not_verified",
            "media_image_family_mismatch",
            "unsupported_cloudink_image_html",
        ] {
            assert!(report.notices.iter().any(|n| n.code == code), "{code}");
        }
        let audit = serde_json::to_value(report.media_references).unwrap();
        assert_eq!(audit["not_found_in_audited_references"], 1);
        assert!(!audit.to_string().contains("unreferenced.png"));
    }

    #[test]
    fn checksum_failure_blocks_inventory_and_invalid_source_origins_are_rejected() {
        let zip = media_fixture(
            &[],
            &[("uploads/test.png", &png())],
            serde_json::Value::Null,
            true,
        );
        assert!(inspect(zip, None).is_err());
        let zip = media_fixture(&[], &[], serde_json::Value::Null, false);
        for origin in [
            "http://legacy.example",
            "https://legacy.example/",
            "https://a@legacy.example",
            "https://legacy.example/path",
        ] {
            assert_eq!(
                inspect(zip.clone(), Some(origin)).err().unwrap().kind(),
                io::ErrorKind::InvalidInput
            );
        }
    }
}
