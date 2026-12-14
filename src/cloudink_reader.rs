//! Project the active CloudInk 7823bfa release into reader metadata. This does
//! not render Markdown, grant access to any media, or make raw source safe HTML.
use crate::cloudink_r2::Release;
use serde::Deserialize;
use std::collections::BTreeMap;

const MAX_FRONT_BYTES: usize = 128 * 1024;
const MAX_POST_BODY: usize = 1_000_000;
const MAX_SHORT_BODY: usize = 200_000;
pub(crate) const POST_PAGE: usize = 10;
pub(crate) const SHORT_PAGE: usize = 3;

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Catalog<'a> {
    pub(crate) articles: Vec<Article<'a>>,
    pub(crate) shorts: Vec<Short<'a>>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Article<'a> {
    pub(crate) slug: &'a str,
    pub(crate) title: String,
    pub(crate) summary: String,
    pub(crate) date: String,
    pub(crate) updated: Option<String>,
    pub(crate) authors: Vec<String>,
    pub(crate) aliases: Vec<String>,
    /// Verbatim Markdown following the closing +++ line. It may contain
    /// raw markup, external links, and CloudInk-managed media references.
    pub(crate) markdown: &'a str,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Short<'a> {
    pub(crate) slug: &'a str,
    /// Page number in the original unfiltered release, stable after takeover.
    pub(crate) legacy_page: usize,
    /// CloudInk's UTC+8 wall clock, YYYY-MM-DD HH:MM, not a UTC timestamp.
    pub(crate) date: String,
    pub(crate) authors: Vec<String>,
    /// Preserved as source metadata, not part of CloudInk's post redirects.
    pub(crate) aliases: Vec<String>,
    /// Verbatim and not safe to insert as HTML.
    pub(crate) markdown: &'a str,
}

pub(crate) fn rss(catalog: &Catalog<'_>, origin: &str, title: &str, description: &str) -> String {
    let mut xml =
        r#"<?xml version="1.0" encoding="UTF-8"?><rss version="2.0"><channel>"#.to_owned();
    xml_element(&mut xml, "title", title);
    xml_element(&mut xml, "link", &format!("{origin}/"));
    xml_element(&mut xml, "description", &xml_escape(description));
    let articles = &catalog.articles[..catalog.articles.len().min(50)];
    if let Some(date) = articles
        .iter()
        .map(|post| post.updated.as_deref().unwrap_or(&post.date))
        .max()
    {
        rss_date(&mut xml, "lastBuildDate", date);
    }
    for article in articles {
        xml.push_str("<item>");
        let url = format!("{origin}/posts/{}/", article.slug);
        xml_element(&mut xml, "title", &article.title);
        xml_element(&mut xml, "link", &url);
        xml_element(&mut xml, "guid", &url);
        rss_date(&mut xml, "pubDate", &article.date);
        // Some readers treat descriptions as HTML after XML decoding.
        xml_element(&mut xml, "description", &xml_escape(&article.summary));
        xml.push_str("</item>");
    }
    xml.push_str("</channel></rss>");
    xml
}

pub(crate) fn sitemap(catalog: &Catalog<'_>, origin: &str, has_about: bool) -> String {
    sitemap_for_paths(origin, sitemap_paths(catalog, has_about))
}

pub(crate) fn sitemap_paths(catalog: &Catalog<'_>, has_about: bool) -> Vec<String> {
    let mut paths = vec![
        "/".to_owned(),
        "/archive/".into(),
        "/post/".into(),
        "/shorts/".into(),
    ];
    if has_about {
        paths.push("/about/".into());
    }
    paths.extend(
        catalog
            .articles
            .iter()
            .map(|article| format!("/posts/{}/", article.slug)),
    );
    paths.extend(
        (2..=catalog.articles.len().div_ceil(POST_PAGE)).map(|page| format!("/post/page/{page}/")),
    );
    let short_pages: std::collections::BTreeSet<_> = catalog
        .shorts
        .iter()
        .map(|short| short.legacy_page)
        .filter(|page| *page > 1)
        .collect();
    paths.extend(
        short_pages
            .into_iter()
            .map(|page| format!("/shorts/page/{page}/")),
    );
    paths
}

pub(crate) fn sitemap_for_paths(origin: &str, mut paths: Vec<String>) -> String {
    paths.sort_unstable();
    paths.dedup();
    let mut xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8"?>"#,
        r#"<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">"#,
    )
    .to_owned();
    for path in paths {
        xml.push_str("<url>");
        xml_element(&mut xml, "loc", &format!("{origin}{path}"));
        xml.push_str("</url>");
    }
    xml.push_str("</urlset>");
    xml
}

fn rss_date(xml: &mut String, tag: &str, date: &str) {
    if let Ok(date) = chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d") {
        xml_element(
            xml,
            tag,
            &date.format("%a, %d %b %Y 00:00:00 GMT").to_string(),
        );
    }
}

pub(crate) fn xml_element(xml: &mut String, tag: &str, value: &str) {
    use std::fmt::Write;
    let _ = write!(xml, "<{tag}>{}</{tag}>", xml_escape(value));
}

pub(crate) fn xml_escape(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            '\t' | '\r' | '\n' => escaped.push(character),
            '\u{0}'..='\u{1f}' | '\u{fffe}' | '\u{ffff}' => escaped.push('\u{fffd}'),
            _ => escaped.push(character),
        }
    }
    escaped
}

#[derive(Deserialize)]
struct PublicFields {
    title: Option<String>,
    #[serde(default)]
    description: String,
    date: String,
    updated: Option<String>,
    author: Option<String>,
    authors: Option<Vec<String>>,
    #[serde(default)]
    aliases: Vec<String>,
}

/// CloudInk publishes About separately. In particular, never substitute the
/// editor's site settings or draft About for a missing published page.
pub(crate) fn about_page(release: &Release) -> Result<Option<&str>, &'static str> {
    let Some(source) = release.about_markdown.as_deref() else {
        return Ok(None);
    };
    let (front, markdown) = split_source(source)?;
    let front: toml::Table = toml::from_str(front).map_err(|_| "Invalid CloudInk About header")?;
    if !front
        .get("title")
        .and_then(toml::Value::as_str)
        .is_some_and(|title| !title.trim().is_empty())
        || body_len(markdown) > MAX_POST_BODY
    {
        return Err("Invalid CloudInk About source");
    }
    match front.get("draft") {
        Some(toml::Value::Boolean(true)) => Ok(None),
        None | Some(toml::Value::Boolean(false)) => Ok(Some(markdown)),
        _ => Err("Invalid CloudInk About draft marker"),
    }
}

/// Invalid or ambiguous public sources fail the projection as a whole.
/// A declared draft within the active maps is never returned to the caller.
pub(crate) fn project(release: &Release) -> Result<Catalog<'_>, &'static str> {
    let site_author = release
        .site
        .get("author")
        .and_then(serde_json::Value::as_str);
    let mut articles = Vec::with_capacity(release.markdown_posts.len());
    let mut claims = BTreeMap::new();
    for (key, source) in &release.markdown_posts {
        let Some((front, markdown)) = public_source(key, source)? else {
            continue;
        };
        let title = front.title.ok_or("Missing CloudInk article title")?;
        if title.trim().is_empty()
            || title.encode_utf16().count() > 300
            || front.description.encode_utf16().count() > 2_000
            || body_len(markdown) > MAX_POST_BODY
        {
            return Err("CloudInk article exceeds published field limits");
        }
        if !date_valid(&front.date)
            || front
                .updated
                .as_deref()
                .is_some_and(|date| !date_valid(date))
        {
            return Err("Invalid CloudInk article date");
        }
        let aliases = aliases(key, front.aliases)?;
        for alias in &aliases {
            if release.markdown_posts.contains_key(alias)
                || claims.insert(alias.clone(), key.clone()).is_some()
                || claims.len() > 2_000
            {
                return Err("Ambiguous or excessive CloudInk article aliases");
            }
        }
        articles.push(Article {
            slug: key,
            title,
            summary: front.description,
            date: front.date,
            updated: front.updated,
            authors: byline(front.author, front.authors, site_author)?,
            aliases,
            markdown,
        });
    }
    if let Some(redirects) = &release.post_redirects
        && redirects != &claims
    {
        return Err("CloudInk published redirects disagree with article aliases");
    }
    articles.sort_unstable_by(|a, b| {
        b.updated
            .as_deref()
            .unwrap_or(&b.date)
            .cmp(a.updated.as_deref().unwrap_or(&a.date))
            .then_with(|| b.slug.cmp(a.slug))
    });

    let mut shorts = Vec::with_capacity(release.markdown_shorts.len());
    for (key, source) in &release.markdown_shorts {
        let Some((front, markdown)) = public_source(key, source)? else {
            continue;
        };
        if !minute_valid(&front.date) {
            return Err("Invalid CloudInk short date");
        }
        if body_len(markdown) > MAX_SHORT_BODY {
            return Err("CloudInk short exceeds published body limit");
        }
        shorts.push(Short {
            slug: key,
            legacy_page: 1,
            date: front.date,
            authors: byline(front.author, front.authors, site_author)?,
            aliases: aliases(key, front.aliases)?,
            markdown,
        });
    }
    shorts.sort_unstable_by(|a, b| b.date.cmp(&a.date).then_with(|| b.slug.cmp(a.slug)));
    for (index, short) in shorts.iter_mut().enumerate() {
        short.legacy_page = index / SHORT_PAGE + 1;
    }
    Ok(Catalog { articles, shorts })
}

fn public_source<'a>(
    key: &str,
    source: &'a str,
) -> Result<Option<(PublicFields, &'a str)>, &'static str> {
    let (front, markdown) = split_source(source)?;
    let front: toml::Table = toml::from_str(front).map_err(|_| "Invalid CloudInk front matter")?;
    if !slug_valid(key) || front.get("slug").and_then(toml::Value::as_str) != Some(key) {
        return Err("CloudInk source slug does not match its release key");
    }
    match front.get("draft") {
        Some(toml::Value::Boolean(true)) => return Ok(None),
        None | Some(toml::Value::Boolean(false)) => {}
        _ => return Err("Invalid CloudInk draft marker"),
    }
    let fields = toml::Value::Table(front)
        .try_into()
        .map_err(|_| "Invalid CloudInk public source fields")?;
    Ok(Some((fields, markdown)))
}

fn split_source(source: &str) -> Result<(&str, &str), &'static str> {
    let (first, rest) = source
        .split_once('\n')
        .ok_or("Missing CloudInk front matter")?;
    if first.strip_prefix('\u{feff}').unwrap_or(first).trim() != "+++" {
        return Err("Missing CloudInk front matter");
    }
    let mut consumed = 0;
    for line in rest.split_inclusive('\n') {
        if line.trim() == "+++" {
            return Ok((&rest[..consumed], &rest[consumed + line.len()..]));
        }
        consumed += line.len();
        if consumed > MAX_FRONT_BYTES {
            return Err("CloudInk front matter is too large");
        }
    }
    Err("Missing CloudInk front matter terminator")
}

fn body_len(markdown: &str) -> usize {
    // The pinned serializer puts a blank line before the original body.
    // Do not count that separator against the authoring limit or remove it.
    markdown
        .strip_prefix("\r\n")
        .or_else(|| markdown.strip_prefix('\n'))
        .unwrap_or(markdown)
        .encode_utf16()
        .count()
}

fn slug_valid(slug: &str) -> bool {
    (1..=100).contains(&slug.len())
        && slug
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}

fn aliases(slug: &str, aliases: Vec<String>) -> Result<Vec<String>, &'static str> {
    if aliases.len() > 100 || aliases.iter().any(|alias| !slug_valid(alias)) {
        return Err("Invalid CloudInk aliases");
    }
    let mut unique = Vec::with_capacity(aliases.len());
    for alias in aliases {
        if alias != slug && !unique.contains(&alias) {
            unique.push(alias);
        }
    }
    Ok(unique)
}

fn byline(
    author: Option<String>,
    authors: Option<Vec<String>>,
    site_author: Option<&str>,
) -> Result<Vec<String>, &'static str> {
    // An explicit array (even []) supersedes the legacy scalar.
    let is_array = authors.is_some();
    let mut chosen: Vec<String> = Vec::new();
    let mut bytes = 1;
    for name in authors.unwrap_or_else(|| author.into_iter().collect()) {
        let name = name.trim();
        if name.encode_utf16().count() > 80 || name.chars().any(char::is_control) {
            return Err("Invalid CloudInk source author");
        }
        if name.is_empty() || chosen.iter().any(|item| item == name) {
            continue;
        }
        bytes += name.len() + 3 + name.bytes().filter(|b| matches!(b, b'\\' | b'"')).count();
        if is_array && bytes > 600 {
            return Err("CloudInk author list is too large");
        }
        chosen.push(name.to_owned());
    }
    if chosen.is_empty() {
        let author = site_author
            .map(str::trim)
            .filter(|name| !name.is_empty() && name.encode_utf16().count() <= 300)
            .ok_or("Missing or invalid CloudInk published site author")?;
        chosen.push(author.to_owned());
    }
    Ok(chosen)
}

fn date_valid(date: &str) -> bool {
    match date.as_bytes() {
        [y1, y2, y3, y4, b'-', m1, m2, b'-', d1, d2]
            if [y1, y2, y3, y4, m1, m2, d1, d2]
                .iter()
                .all(|b| b.is_ascii_digit()) =>
        {
            chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").is_ok()
        }
        _ => false,
    }
}

fn minute_valid(date: &str) -> bool {
    let Some((day, time)) = date.split_once(' ') else {
        return false;
    };
    if day.starts_with("0000") || !date_valid(day) {
        return false;
    }
    match time.as_bytes() {
        [h1, h2, b':', m1, m2] if [h1, h2, m1, m2].iter().all(|b| b.is_ascii_digit()) => {
            (*h1 - b'0') * 10 + (*h2 - b'0') < 24 && *m1 < b'6'
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cloudink_r2::{parse_pointer, parse_release};
    use serde_json::{Value, json};

    const ID: &str = "c2ce8a86-a40a-443c-b27f-598a9dac5275";

    fn release(site: Value, posts: Value, shorts: Value) -> Release {
        let pointer = parse_pointer(json!({"id": ID}).to_string().as_bytes())
            .unwrap()
            .unwrap();
        let bundle = json!({
            "schema_version": 1, "id": ID, "created_at": "2026-12-14T11:20:31.000Z",
            "site": site, "markdown_posts": posts, "markdown_shorts": shorts,
        });
        parse_release(bundle.to_string().as_bytes(), &pointer).unwrap()
    }

    fn article(slug: &str, date: &str, fields: &str) -> String {
        format!(
            "+++\nslug = {slug:?}\ndate = {date:?}\ntitle = \"公开文章\"\n{fields}+++\n\n文章内容"
        )
    }

    fn short(slug: &str, date: &str, fields: &str) -> String {
        format!("+++\nslug = {slug:?}\ndate = {date:?}\n{fields}+++\n\n短记正文")
    }

    #[test]
    fn projects_order_precision_byline_and_legacy_names_from_active_release_only() {
        let article_a = article(
            "update",
            "2024-02-29",
            "updated = \"2026-06-01\"\ndescription = \"原始摘要\"\nauthor = \"Ignored\"\nauthors = [\"作者 B\", \" 作者 A \", \"作者 B\", \"\"]\naliases = [\"Old_POST\", \"update\", \"Old_POST\"]\n",
        );
        let release = release(
            json!({"author": " 已发布站点署名 ", "title": "Public site"}),
            json!({
                "update": article_a,
                "z-tie": article("z-tie", "2026-06-01", "author = \" 原作者 \"\n"),
                "past": article("past", "2025-06-01", "author = \"Ignored\"\nauthors = []\n"),
                "hidden": "+++\nslug = \"hidden\"\ndraft = true\ndate = \"not a date\"\n+++\nDO NOT PROJECT PRIVATE BODY",
            }),
            json!({
                "a-next": short("a-next", "2026-05-02 00:01", ""),
                "z-next": short("z-next", "2026-05-02 00:01", "aliases = [\"before-rename\"]\n"),
                "night": short("night", "2026-05-01 23:59", ""),
                "private-short": "+++\nslug = \"private-short\"\ndraft = true\n+++\nDO NOT PROJECT PRIVATE SHORT",
            }),
        );
        let catalog = project(&release).unwrap();
        let ordered: Vec<_> = catalog.articles.iter().map(|item| item.slug).collect();
        assert_eq!(ordered, ["z-tie", "update", "past"]);
        assert_eq!(catalog.articles[0].authors, ["原作者"]);
        let updated = &catalog.articles[1];
        assert_eq!(updated.title, "公开文章");
        assert_eq!(updated.summary, "原始摘要");
        assert_eq!(updated.date, "2024-02-29");
        assert_eq!(updated.updated.as_deref(), Some("2026-06-01"));
        assert_eq!(updated.authors, ["作者 B", "作者 A"]);
        assert_eq!(updated.aliases, ["Old_POST"]);
        assert_eq!(catalog.articles[2].authors, ["已发布站点署名"]);
        let ordered: Vec<_> = catalog.shorts.iter().map(|item| item.slug).collect();
        assert_eq!(ordered, ["z-next", "a-next", "night"]);
        assert_eq!(catalog.shorts[0].date, "2026-05-02 00:01");
        assert_eq!(catalog.shorts[0].aliases, ["before-rename"]);
        assert_eq!(catalog.shorts[0].authors, ["已发布站点署名"]);
        assert!(!format!("{catalog:?}").contains("DO NOT PROJECT"));
    }

    #[test]
    fn raw_markdown_and_references_remain_verbatim_untrusted_body() {
        let markdown =
            "\r\n# 章节\r\n<img src=\"/images/uploads/example.png\" alt=\"图\">\r\n\r\n`<b>`";
        let sample = format!(
            "\u{feff}+++\r\nslug = \"post\"\r\ndate = \"2026-06-01\"\r\ntitle = \"CRLF\"\r\ndraft = false\r\n+++\r\n{markdown}"
        );
        let release = release(
            json!({"author": "Public author"}),
            json!({"post": sample}),
            json!({}),
        );
        let catalog = project(&release).unwrap();
        assert_eq!(catalog.articles[0].markdown.as_bytes(), markdown.as_bytes());
    }

    #[test]
    fn rejects_mismatched_slugs_imprecise_dates_and_ambiguous_public_aliases() {
        let site = json!({"author": "Public author"});
        for front in [
            article("wrong", "2026-06-01", ""),
            article("valid", "2026-6-01", ""),
            article("valid", "2026-02-29", ""),
            article("valid", "2026-06-01", "updated = \"2026-06-01 00:00\"\n"),
            article("valid", "2026-06-01", "aliases = [\"../wrong\"]\n"),
            article("valid", "2026-06-01", "draft = \"true\"\n"),
            article("valid", "2026-06-01", "author = \"bad\\nname\"\n"),
        ] {
            let release = release(site.clone(), json!({"valid": front}), json!({}));
            assert!(project(&release).is_err(), "{front}");
        }
        for date in [
            "2026-01-01 24:00",
            "2026-01-01 09:60",
            "2026-01-01 09:00:00",
            "2026-01-01T09:00",
            "2026-01-01 09:00+08:00",
        ] {
            let release = release(
                site.clone(),
                json!({}),
                json!({"valid": short("valid", date, "")}),
            );
            assert!(project(&release).is_err(), "{date}");
        }
        for other in [
            article("old", "2026-06-01", ""),
            article("two", "2026-06-01", "aliases = [\"old\"]\n"),
            "+++\nslug = \"old\"\ndraft = true\n+++\n".to_owned(),
        ] {
            let key = if other.contains("slug = \"old\"") {
                "old"
            } else {
                "two"
            };
            let release = release(
                site.clone(),
                json!({"one": article("one", "2026-06-01", "aliases = [\"old\"]\n"), key: other}),
                json!({}),
            );
            assert!(project(&release).is_err());
        }
        let missing = release(
            json!({"draftAuthor": "Not a public author"}),
            json!({"valid": article("valid", "2026-06-01", "")}),
            json!({}),
        );
        assert!(project(&missing).is_err());
    }

    #[test]
    fn writer_separator_is_not_charged_against_public_body_limit() {
        let document = short("max", "2026-01-01 01:00", "");
        let (header, _) = document.split_once("\n\n").unwrap();
        let body = "文".repeat(MAX_SHORT_BODY);
        let with_body = |body: &str| {
            release(
                json!({"author": "Public author"}),
                json!({}),
                json!({"max": format!("{header}\n\n{body}")}),
            )
        };
        assert!(project(&with_body(&body)).is_ok());
        assert!(project(&with_body(&format!("{body}a"))).is_err());
        assert!(split_source(&format!("+++\n{}\n+++\n", "x".repeat(MAX_FRONT_BYTES))).is_err());
    }

    #[test]
    fn active_redirects_must_match_the_legacy_reader_contract() {
        let mut release = release(
            json!({"author": "Public author"}),
            json!({"New_POST": article("New_POST", "2026-05-01", "aliases = [\"Old_POST\"]\n")}),
            json!({}),
        );
        assert!(project(&release).is_ok()); // Older releases do not carry the index.
        release.post_redirects = Some(BTreeMap::from([("Old_POST".into(), "New_POST".into())]));
        assert!(project(&release).is_ok());
        for redirects in [
            BTreeMap::new(),
            BTreeMap::from([("Old_POST".into(), "missing".into())]),
            BTreeMap::from([("Other".into(), "New_POST".into())]),
        ] {
            release.post_redirects = Some(redirects);
            assert_eq!(
                project(&release),
                Err("CloudInk published redirects disagree with article aliases")
            );
        }
    }

    #[test]
    fn about_uses_only_the_active_release_page_not_settings() {
        let mut release = release(
            json!({"author": "Public", "about": "Not the published page"}),
            json!({}),
            json!({}),
        );
        assert_eq!(about_page(&release), Ok(None));
        release.about_markdown = Some("+++\ntitle = \"About\"\n+++\n\n公开正文".into());
        assert_eq!(about_page(&release), Ok(Some("\n公开正文")));
        release.about_markdown = Some("+++\ntitle = \"About\"\ndraft = true\n+++\n隐藏".into());
        assert_eq!(about_page(&release), Ok(None));
        release.about_markdown = Some("+++\ntitle = 3\n+++\ninvalid".into());
        assert!(about_page(&release).is_err());
    }

    #[test]
    fn discovery_preserves_legacy_canonical_urls_and_uses_publication_metadata() {
        let mut posts = serde_json::Map::new();
        for index in 0..51 {
            let slug = format!("Post_{index:02}");
            posts.insert(slug.clone(), json!(article(&slug, "2026-05-01", "")));
        }
        posts.insert(
            "Changed".into(),
            json!(article(
                "Changed",
                "2026-04-25",
                "description = \"<img src=x>&\"\nupdated = \"2026-06-01\"\naliases = [\"Older\"]\n"
            )),
        );
        posts.insert(
            "private".into(),
            json!("+++\nslug = \"private\"\ndraft = true\n+++\nsecret"),
        );
        let release = release(
            json!({"author": "Public"}),
            serde_json::Value::Object(posts),
            json!({
                "note1": short("note1", "2026-01-01 01:00", ""),
                "note2": short("note2", "2026-01-01 01:00", ""),
                "note3": short("note3", "2026-01-01 01:00", ""),
                "note4": short("note4", "2026-01-01 01:00", ""),
            }),
        );
        let catalog = project(&release).unwrap();
        let rss = rss(&catalog, "https://reader.example", "A&B", "Text");
        assert_eq!(rss.matches("<item>").count(), 50);
        assert!(rss.contains("<title>A&amp;B</title>"));
        assert!(rss.contains("<lastBuildDate>Mon, 01 Jun 2026 00:00:00 GMT</lastBuildDate>"));
        assert!(rss.contains("<pubDate>Sat, 25 Apr 2026 00:00:00 GMT</pubDate>"));
        assert!(rss.contains("&amp;lt;img src=x&amp;gt;&amp;amp;"));
        assert!(!rss.contains("Post_00") && !rss.contains("note1") && !rss.contains("private"));
        let xml = sitemap(&catalog, "https://reader.example", false);
        assert!(xml.contains("https://reader.example/post/page/6/"));
        assert!(xml.contains("https://reader.example/shorts/page/2/"));
        assert!(xml.contains("https://reader.example/posts/Post_00/"));
        assert!(!xml.contains("/about/") && !xml.contains("Older") && !xml.contains("private"));
        assert!(sitemap(&catalog, "https://reader.example", true).contains("/about/"));
    }
}
