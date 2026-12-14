//! Discovery surfaces for the opt-in same-host rehearsal. All input rows are
//! already scoped to current public releases; body search rechecks the native
//! publication gate before reading a snapshot.
use dioxus::prelude::*;
use std::collections::BTreeMap;
use worker::{Env, Response, Result, Url};

use crate::{
    cloudink_reader::{sitemap_for_paths, sitemap_paths, xml_element, xml_escape},
    studio::{
        feed,
        model::Kind,
        routes::detail_path,
        search_text::{Query, SearchText},
        ui::beijing_time,
    },
};

use super::super::{
    ARCHIVE, Catalog, POSTS, ReaderSite, SEARCH, asset, document_with_nav, post_path, problem, ui,
};
use super::{Item, Row, Studio, publishing, unique_native};

fn article<'a>(row: &Row<'a>) -> Option<(&'a str, &'a str, String)> {
    match row.item {
        Item::LegacyArticle(post) => Some((&post.title, &post.summary, post_path(post.slug))),
        Item::Native(post) => Some((
            &post.title,
            &post.summary,
            detail_path(Kind::Article, &post.key),
        )),
        Item::LegacyShort(_) => None,
    }
}

fn original_day(row: &Row<'_>) -> Option<String> {
    match row.item {
        Item::LegacyArticle(post) => Some(post.date.clone()),
        Item::Native(post) => post
            .dates
            .article_day
            .or_else(|| beijing_time(post.dates.at).map(|time| time.date_naive()))
            .map(|date| date.to_string()),
        Item::LegacyShort(_) => None,
    }
}

pub(super) fn archive(rows: &[Row<'_>], site: &ReaderSite) -> Result<Response> {
    let mut months = BTreeMap::<String, Vec<(String, &str, String)>>::new();
    for row in rows {
        let (Some(day), Some((title, _, href))) = (original_day(row), article(row)) else {
            return problem(503, "归档中有无法处理的公开日期，未返回不完整的归档。");
        };
        if day.len() != 10 {
            return problem(503, "归档中有无法处理的公开日期，未返回不完整的归档。");
        }
        months
            .entry(day[..7].into())
            .or_default()
            .push((day, title, href));
    }
    for group in months.values_mut() {
        group.sort_unstable_by(|(left, _, left_link), (right, _, right_link)| {
            right
                .cmp(left)
                .then_with(|| {
                    right_link
                        .starts_with("/posts/")
                        .cmp(&left_link.starts_with("/posts/"))
                })
                .then_with(|| right_link.cmp(left_link))
        });
    }
    document_with_nav(
        200,
        "归档",
        ARCHIVE,
        site,
        true,
        rsx! {
            section { class: "panel glass-surface article-index", aria_labelledby: "mixed-archive",
                h1 { id: "mixed-archive", "归档" }
                p { class: "page-summary", "旧站及原生已发布文章，按原公开日期归档。" }
                a { class: "tap-link", href: POSTS, "返回文章列表" }
                if months.is_empty() { p { "没有已发布文章。" } }
                for (month, posts) in months.iter().rev() {
                    section { key: "{month}", class: "archive-group",
                        h2 { "{month}" }
                        ul { class: "article-list",
                            for (day, title, path) in posts {
                                li { key: "{path}",
                                    a { class: "archive-entry tap-link", href: "{path}",
                                        time { datetime: "{day}", "{day}" } span { "{title}" }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        },
    )
}

fn rss_day(day: &str) -> Option<String> {
    Some(
        chrono::NaiveDate::parse_from_str(day, "%Y-%m-%d")
            .ok()?
            .format("%a, %d %b %Y 00:00:00 GMT")
            .to_string(),
    )
}

pub(super) fn rss(rows: &[Row<'_>], url: &Url, site: &ReaderSite) -> Result<Response> {
    const MAX_ITEMS: usize = 50;
    let origin = url.origin().ascii_serialization();
    let mut xml =
        String::from(r#"<?xml version="1.0" encoding="UTF-8"?><rss version="2.0"><channel>"#);
    xml_element(&mut xml, "title", &site.title);
    xml_element(&mut xml, "link", &format!("{origin}/"));
    xml_element(
        &mut xml,
        "description",
        &xml_escape(&format!(
            "{} 仅订阅已发布文章，最多 {MAX_ITEMS} 条。",
            site.description
        )),
    );
    if let Some(latest) = rows.first().and_then(|row| rss_day(&row.stamp)) {
        xml_element(&mut xml, "lastBuildDate", &latest);
    }
    for row in rows.iter().take(MAX_ITEMS) {
        let (Some((title, summary, path)), Some(published)) = (
            article(row),
            match row.item {
                Item::LegacyArticle(post) => rss_day(&post.date),
                Item::Native(post) => post.dates.rss(),
                Item::LegacyShort(_) => None,
            },
        ) else {
            return problem(503, "订阅中有无法处理的公开日期，未返回不完整的订阅。");
        };
        let canonical = format!("{origin}{path}");
        xml.push_str("<item>");
        xml_element(&mut xml, "title", title);
        xml_element(&mut xml, "link", &canonical);
        xml_element(&mut xml, "guid", &canonical);
        xml_element(&mut xml, "pubDate", &published);
        // Some feed readers interpret description text as HTML after XML decoding.
        xml_element(&mut xml, "description", &xml_escape(summary));
        xml.push_str("</item>");
    }
    xml.push_str("</channel></rss>");
    asset(xml.into_bytes(), "application/rss+xml; charset=utf-8")
}

pub(in crate::studio::edge) async fn sitemap(
    env: &Env,
    url: &Url,
    legacy: &Catalog<'_>,
    has_about: bool,
) -> Result<Response> {
    const MAX_SITEMAP_BYTES: usize = 4 * 1024 * 1024;
    let origin = url.origin().ascii_serialization();
    let Some(studio) = Studio::configured(env, origin.clone()) else {
        return problem(503, "同域联调缺少原生发布配置，未返回不完整的站点地图。");
    };
    let Ok(((articles, false), (shorts, false))) = futures_util::try_join!(
        publishing::catalog(&studio, Kind::Article),
        publishing::catalog(&studio, Kind::Short),
    ) else {
        return problem(503, "无法完整读取原生发布列表，未返回不完整的站点地图。");
    };
    if !unique_native(&articles) || !unique_native(&shorts) {
        return problem(503, "原生发布索引包含重复身份，未返回不完整的站点地图。");
    }
    let mut paths = sitemap_paths(legacy, has_about);
    paths.extend(
        articles
            .iter()
            .map(|post| detail_path(Kind::Article, &post.key)),
    );
    paths.extend(
        shorts
            .iter()
            .map(|post| detail_path(Kind::Short, &post.key)),
    );
    let xml = sitemap_for_paths(&origin, paths);
    if xml.len() > MAX_SITEMAP_BYTES {
        return problem(413, "站点地图超出输出上限，未返回部分网址。");
    }
    asset(xml.into_bytes(), "application/xml; charset=utf-8")
}

const SEARCH_BATCH: usize = 10;
const MAX_SEARCH_INPUT: usize = 256 * 1024;

struct Hit {
    title: String,
    snippet: String,
    day: String,
    href: String,
}

pub(super) async fn search(
    studio: &Studio,
    rows: &[Row<'_>],
    url: &Url,
    site: &ReaderSite,
) -> Result<Response> {
    let Ok(feed::SearchRequest { keyword, start }) =
        feed::query_with_limit(url.query().unwrap_or_default(), rows.len())
    else {
        return problem(400, "搜索词或翻页参数无效。");
    };
    // Coverage is over two complete public key catalogs, never a hidden
    // ten-row ceiling. Split snapshot reads across explicit ordered batches.
    let query = Query::new(&keyword);
    let mut hits = Vec::new();
    let mut searched = 0;
    let mut consumed = 0;
    if let Some(ref query) = query {
        for row in rows.iter().skip(start).take(SEARCH_BATCH) {
            searched += 1;
            let (Some((title, summary, href)), Some(day)) = (article(row), original_day(row))
            else {
                return problem(503, "搜索索引有无法处理的公开文章，未返回不完整结果。");
            };
            let found = match row.item {
                Item::LegacyArticle(post) => {
                    if query.matches(title) || query.matches(summary) {
                        Some((title.to_owned(), summary.to_owned()))
                    } else {
                        consumed += post.markdown.len();
                        if consumed > MAX_SEARCH_INPUT {
                            return search_over_budget();
                        }
                        SearchText::from_public_markdown(post.markdown)
                            .snippet(query)
                            .map(|snippet| (title.to_owned(), snippet))
                    }
                }
                Item::Native(post) => {
                    let (key, snapshot) = match studio.data.published(Kind::Article, &post.id).await
                    {
                        Ok(Some(entry)) => entry,
                        Ok(None) => return problem(409, "搜索期间发布状态已变化，请刷新后重试。"),
                        Err(_) => return problem(503, "无法读取原生公开版本，未返回不完整结果。"),
                    };
                    if key != post.key
                        || !snapshot
                            .dates(Kind::Article)
                            .is_ok_and(|dates| dates == post.dates)
                    {
                        return problem(409, "搜索期间发布状态已变化，请刷新后重试。");
                    }
                    let fields = snapshot.fields;
                    if query.matches(&fields.title) || query.matches(&fields.summary) {
                        Some((fields.title, fields.summary))
                    } else {
                        let searchable = if let Some(stored) = snapshot.searchable {
                            stored
                        } else {
                            consumed += fields.markdown.len();
                            if consumed > MAX_SEARCH_INPUT {
                                return search_over_budget();
                            }
                            SearchText::from_public_markdown(&fields.markdown)
                        };
                        searchable
                            .snippet(query)
                            .map(|snippet| (fields.title, snippet))
                    }
                }
                Item::LegacyShort(_) => None,
            };
            if let Some((title, snippet)) = found {
                hits.push(Hit {
                    title,
                    snippet,
                    day,
                    href,
                });
            }
        }
    }
    let link = |offset: usize| {
        let encoded =
            serde_urlencoded::to_string([("q", keyword.clone()), ("start", offset.to_string())])
                .expect("string pairs are form-encodable");
        format!("{SEARCH}?{encoded}")
    };
    let previous = (query.is_some() && start > 0).then(|| link(start.saturating_sub(SEARCH_BATCH)));
    let next = (query.is_some() && start + searched < rows.len()).then(|| link(start + searched));
    document_with_nav(
        200,
        "搜索文章",
        SEARCH,
        site,
        true,
        rsx! {
            section { class: "panel glass-surface article-index", aria_labelledby: "mixed-search",
                h1 { id: "mixed-search", "搜索文章" }
                form { action: SEARCH, method: "get",
                    label { r#for: "mixed-query", "标题、摘要或正文" }
                    input { id: "mixed-query", name: "q", r#type: "search", value: "{keyword}", maxlength: "64" }
                    button { r#type: "submit", "搜索" }
                }
                p { "检索旧站及原生已发布文章；每批检查 {SEARCH_BATCH} 篇。" }
                if query.is_some() {
                    p { role: "status",
                        if hits.is_empty() { "这批文章没有匹配结果。" }
                        else { "这批找到 {hits.len()} 篇文章。" }
                    }
                }
                ul { class: "article-list",
                    for hit in &hits {
                        li { key: "{hit.href}",
                            {ui::article_card_link(&hit.href, &hit.title, &hit.snippet, rsx! {time { datetime: "{hit.day}", "{hit.day}" }}, true)}
                        }
                    }
                }
                nav { class: "panel-heading", aria_label: "继续检索",
                    if let Some(previous) = previous { a { class: "tap-link", href: "{previous}", "检查上一批文章" } }
                    if let Some(next) = next { a { class: "tap-link", href: "{next}", "继续搜索较早文章" } }
                }
            }
        },
    )
}

fn search_over_budget() -> Result<Response> {
    problem(413, "这批公开正文超出实时检索上限，未返回不完整结果。")
}
