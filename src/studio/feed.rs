//! RSS uses public list metadata only. No draft, snapshot or media reads.
use super::dates::PublishedDates;
use super::site::SiteSettings;
use super::{model::Kind, routes::detail_path};
use std::fmt::Write;

pub(super) struct Item {
    pub kind: Kind,
    pub key: String,
    pub title: String,
    pub summary: String,
    pub dates: PublishedDates,
}

fn escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\t' | '\n' | '\r' => out.push(ch),
            '\u{0}'..='\u{1f}' | '\u{fffe}' | '\u{ffff}' => out.push('\u{fffd}'),
            _ => out.push(ch),
        }
    }
    out
}

pub(super) fn render(
    origin: &str,
    mut items: Vec<Item>,
    partial: bool,
    site: &SiteSettings,
) -> Option<String> {
    items.retain(|item| item.kind == Kind::Article);
    items.sort_by_key(|i| std::cmp::Reverse(i.dates.at));
    items.truncate(50);
    let mut xml =
        String::from(r#"<?xml version="1.0" encoding="UTF-8"?><rss version="2.0"><channel>"#);
    let scope = if partial {
        "记录超过本次索引窗口，可能遗漏较早创建的文章。"
    } else {
        ""
    };
    write!(xml,"<title>{}</title><link>{}/</link><description>{} 仅订阅文章，按原始公开日期倒序，最多 50 条。{scope}</description><language>zh-CN</language>",escape(&site.title),escape(origin),escape(&site.description)).ok()?;
    for item in items {
        let link = escape(&format!("{origin}{}", detail_path(item.kind, &item.key)));
        let date = item.dates.rss()?;
        // RSS readers may interpret description as HTML after XML decoding.
        let summary = escape(&escape(&item.summary));
        write!(xml,"<item><title>{}</title><link>{link}</link><guid>{link}</guid><category>{}</category><pubDate>{date}</pubDate><description>{summary}</description></item>",escape(&item.title),item.kind.label()).ok()?;
    }
    xml.push_str("</channel></rss>");
    Some(xml)
}

pub(super) fn sitemap(origin: &str, items: Vec<Item>, partial: bool) -> Option<String> {
    use crate::{
        content::{ABOUT_URL, ARTICLES_URL},
        notes::SHORTS_URL,
    };
    use std::collections::BTreeMap;
    let mut paths = BTreeMap::new();
    for path in ["/", ABOUT_URL, ARTICLES_URL, SHORTS_URL, "/archive/"] {
        paths.insert(path.to_owned(), None);
    }
    for item in items {
        let path = detail_path(item.kind, &item.key);
        paths.insert(path, Some(item.dates.last_modified()?));
    }
    let mut xml = String::from(
        r#"<?xml version="1.0" encoding="UTF-8"?><urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">"#,
    );
    if partial {
        xml.push_str(
            "<!-- 仅包含文章和短记各自前两页发布状态中的可见链接，未覆盖全部历史记录。 -->",
        );
    }
    for (path, modified) in paths {
        write!(
            xml,
            "<url><loc>{}</loc>",
            escape(&format!("{origin}{path}"))
        )
        .ok()?;
        if let Some(date) = modified {
            write!(xml, "<lastmod>{date}</lastmod>").ok()?;
        }
        xml.push_str("</url>");
    }
    xml.push_str("</urlset>");
    Some(xml)
}

pub(super) struct SearchRequest {
    pub keyword: String,
    pub start: usize,
}

pub(super) fn query(raw: &str) -> Result<SearchRequest, ()> {
    query_with_limit(raw, 1024)
}

pub(super) fn query_with_limit(raw: &str, max_start: usize) -> Result<SearchRequest, ()> {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Query {
        q: Option<String>,
        start: Option<usize>,
    }
    if raw.len() > 1024 {
        return Err(());
    }
    let Query { q, start } = serde_urlencoded::from_str(raw).map_err(|_| ())?;
    let q = q.unwrap_or_default();
    let start = start.unwrap_or(0);
    if q.encode_utf16().count() > 64 || q.chars().any(|c| c.is_control() || c == '\u{fffd}') {
        return Err(());
    }
    if start > max_start || (start > 0 && q.trim().is_empty()) {
        return Err(());
    }
    Ok(SearchRequest {
        keyword: q.trim().to_owned(),
        start,
    })
}
