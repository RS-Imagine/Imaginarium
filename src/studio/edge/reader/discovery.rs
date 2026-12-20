//! Bounded discovery of published articles: archive, feed, sitemap and search.
use super::{
    CATALOG_BATCH, Kind, Studio, catalog, detail_path, feed, invalid_object, public_time,
    reader_document, scan_catalog, site,
};
use crate::reader::ReaderView;
use chrono::NaiveDate;
use dioxus::prelude::*;
use futures_util::{StreamExt, TryStreamExt, stream, try_join};
use worker::{Response, Result, Url};
pub(super) async fn publication_window(studio: &Studio) -> Result<(Vec<feed::Item>, bool)> {
    scan_catalog(studio, Kind::Article, CATALOG_BATCH, |row| feed::Item {
        kind: Kind::Article,
        key: row.key,
        title: row.title,
        summary: row.summary,
        dates: row.dates,
    })
    .await
}

pub(super) async fn archive(studio: &Studio, view: ReaderView) -> Result<Response> {
    use chrono::Datelike;
    type Entry = (NaiveDate, super::PublishedEntry);
    let (mut avatars, site, items) = futures_util::join!(
        super::authors::Avatars::load(studio),
        site::published(studio),
        catalog(studio, Kind::Article)
    );
    let site = site?;
    let (items, partial) = items?;
    let paired = |items: &[Entry]| {
        items.len() >= 3
            && items[1..3].iter().all(|(_, item)| {
                item.cover.is_some() && !super::listed_authors(item, &site).is_empty()
            })
    };
    let total = items.len();
    let mut by_month = std::collections::BTreeMap::<(i32, u32), Vec<Entry>>::new();
    for item in items {
        let date = item
            .dates
            .article_day
            .or_else(|| crate::time::beijing_time(item.dates.at).map(|d| d.date_naive()))
            .ok_or_else(invalid_object)?;
        by_month
            .entry((date.year(), date.month()))
            .or_default()
            .push((date, item));
    }
    // Insertion preserves the shared catalog order, including same-day ties.
    reader_document(
        view,
        "文章归档",
        "/archive/",
        rsx! {
            div { class: "reader-columns",
                section { class: "panel glass-surface article-index", aria_labelledby: "archive-title",
                    div { class: "panel-heading",
                        h1 { id: "archive-title", "文章归档" }
                        span { class: "item-count",
                            if partial { "已加载 {total} 篇" } else { "共 {total} 篇" }
                        }
                    }
                    if partial {
                        p { class: "timeline-intro", "文章数量超过当前归档读取范围，此页不是完整归档。" }
                    }
                    if total == 0 {
                        p { class: "article-index-empty", "这里还没有发布的文章。" }
                    }
                    for ((year, month), items) in by_month.iter().rev() {
                        section { class: "article-month", key: "{year}-{month}", aria_labelledby: "archive-{year}-{month}",
                            h2 { id: "archive-{year}-{month}", "{year} 年 {month} 月" }
                            ol { class: "article-archive-list", role: "list",
                                for (i, (date, item)) in items.iter().enumerate() {
                                    li { key: "{item.key}", class: if matches!(i, 1 | 2) && paired(items) { "nook-pair" } else { "" },
                                        if i < 3 {
                                            if let Some(file) = &item.cover {
                                                {crate::reader::photo::photo_nook(
                                                    &format!("{}media/{file}", detail_path(Kind::Article, &item.key)),
                                                    &detail_path(Kind::Article, &item.key),
                                                    &item.title, crate::reader::photo::PhotoKind::Article,
                                                    avatars.credit(Kind::Article, &item.key, &super::listed_authors(item, &site), &date.to_string()), false
                                                )}
                                            }
                                        }
                                        a { class: "article-archive-link", href: detail_path(Kind::Article, &item.key),
                                            time { datetime: date.to_string(), title: date.to_string(), {date.format("%m-%d").to_string()} }
                                            h3 { "{item.title}" }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                crate::reader::SiteContext { about_link: true }
            }
        },
        &site,
    )
}

const SEARCH_WINDOW: usize = 10;

fn search_link(keyword: &str, start: usize) -> String {
    let mut query = worker::Url::parse("https://local.invalid/search/").expect("static URL");
    query.query_pairs_mut().append_pair("q", keyword);
    if start != 0 {
        query
            .query_pairs_mut()
            .append_pair("start", &start.to_string());
    }
    format!("/search/?{}", query.query().unwrap_or_default())
}

pub(super) async fn search(
    studio: &Studio,
    url: &Url,
    pane: bool,
    view: ReaderView,
) -> Result<Response> {
    use crate::studio::search_text::{Query, SearchText};
    let parsed = feed::query(url.query().unwrap_or_default());
    let keyword = parsed.as_ref().map_or("", |r| r.keyword.as_str());
    let start = parsed.as_ref().map_or(0, |r| r.start);
    let needle = Query::new(keyword);
    let mut matches = Vec::new();
    let mut partial = false;
    let mut next = None;
    let (site, (articles, incomplete)) = try_join!(
        async {
            if pane {
                Ok(None)
            } else {
                site::published(studio).await.map(Some)
            }
        },
        async {
            if needle.is_some() {
                catalog(studio, Kind::Article).await
            } else {
                Ok((Vec::new(), false))
            }
        }
    )?;
    if let Some(ref needle) = needle {
        partial = incomplete;
        let end = (start + SEARCH_WINDOW).min(articles.len());
        if end < articles.len() {
            next = Some(search_link(keyword, end));
        }
        // Keep catalog order and the per-record visibility/ETag recheck.
        let window = articles.iter().skip(start).take(SEARCH_WINDOW);
        // Two batches for a ten-article window, under the six-connection cap.
        let mut snapshots = stream::iter(window)
            .map(|entry| studio.data.published_listed(Kind::Article, entry))
            .buffered(5);
        while let Some(found) = snapshots.try_next().await? {
            let Some((key, snapshot)) = found else {
                continue;
            };
            let dates = snapshot.dates(Kind::Article)?;
            let fields = snapshot.fields;
            let body = snapshot
                .searchable
                .unwrap_or_else(|| SearchText::from_public_markdown(&fields.markdown));
            let headline_hit = needle.matches(&fields.title) || needle.matches(&fields.summary);
            let snippet = body.snippet(needle);
            if headline_hit || snippet.is_some() {
                let summary = snippet.unwrap_or(fields.summary);
                matches.push(feed::Item {
                    kind: Kind::Article,
                    key,
                    title: fields.title,
                    summary,
                    dates,
                });
            }
        }
    }
    let previous = (start > 0 && needle.is_some())
        .then(|| search_link(keyword, start.saturating_sub(SEARCH_WINDOW)));
    let summary = if parsed.is_err() {
        Some("关键词或搜索页无效，请重新搜索。".to_owned())
    } else if needle.is_some() {
        let result = if matches.is_empty() {
            "没有找到相关文章。".to_owned()
        } else {
            format!("找到 {} 篇相关文章", matches.len())
        };
        Some(if start > 0 && start >= articles.len() {
            "没有更多文章了。".to_owned()
        } else if previous.is_some() || next.is_some() {
            format!(
                "第 {} 至 {} 篇中，{result}",
                start + 1,
                (start + SEARCH_WINDOW).min(articles.len())
            )
        } else {
            result
        })
    } else if url.query_pairs().any(|(key, _)| key == "q") {
        Some("请输入关键词".to_owned())
    } else {
        None
    };
    let result_view = rsx! {
        div { id: "reader-search-response",
            if partial {
                p { class: "timeline-intro", "有些公开文章暂未纳入搜索。" }
            }
            if let Some(summary) = &summary {
                div { class: "panel-heading",
                    p { role: "status", "data-reader-search-summary": "", "{summary}" }
                    if !pane {
                        a { class: "tap-link", href: "/search/#query", "清除搜索" }
                    }
                }
            }
            for item in matches {
                article { class: "note-card", key: "{item.key}",
                    div { class: "byline", {public_time(item.dates)} }
                    h2 { class: "note-title",
                        a { class: "tap-link", href: detail_path(Kind::Article, &item.key),
                            "data-reader-search-result": "", "{item.title}" }
                    }
                    if !item.summary.is_empty() { p { class: "prose", "{item.summary}" } }
                }
            }
            if previous.is_some() || next.is_some() || !pane {
                nav { class: "panel-heading", aria_label: "继续浏览",
                    if let Some(previous) = previous {
                        a { class: "tap-link", href: "{previous}", "data-reader-search-page": "", "搜索较新的文章" }
                    }
                    if let Some(next) = next {
                        a { class: "tap-link", href: "{next}", "data-reader-search-page": "", "继续搜索较早的文章" }
                    }
                    if !pane {
                        a { class: "tap-link", href: crate::content::ARTICLES_URL, "浏览文章" }
                    }
                }
            }
        }
    };
    let status = if parsed.is_err() { 400 } else { 200 };
    let mut response = if let Some(site) = site {
        let page = rsx! {
            div { class: "reader-columns",
                section { class: "panel glass-surface shorts-stream",
                    header { class: "timeline-heading",
                        h1 { "搜索文章" }
                        form { role: "search", class: "reader-search", method: "get", action: "/search/",
                            label { r#for: "query", "标题、摘要或正文" }
                            div {
                                input { id: "query", name: "q", r#type: "search", maxlength: "64",
                                    value: "{keyword}", autocomplete: "off", enterkeyhint: "search",
                                    required: true, pattern: r".*\S.*", title: "请输入关键词",
                                    aria_describedby: "search-scope search-hint" }
                                button { r#type: "submit", "搜索" }
                            }
                            p { id: "search-hint", role: "status" }
                        }
                        p { id: "search-scope", class: "timeline-intro",
                            "从较新的文章开始搜索，只查公开文章。关键词最多 64 个字符。" }
                    }
                    {result_view}
                }
                crate::reader::SiteContext { about_link: true }
            }
        };
        reader_document(view, "搜索", "/search/", page, &site)?
    } else {
        Response::from_html(dioxus_ssr::render_element(result_view))?
    };
    response.headers_mut().set("vary", "X-Imaginarium-Search")?;
    Ok(response.with_status(status))
}

pub(super) fn publication_xml(xml: Option<String>, mime: &str) -> Result<Response> {
    let xml = xml.ok_or_else(invalid_object)?;
    let mut response = Response::from_bytes(xml.into_bytes())?;
    response.headers_mut().set("content-type", mime)?;
    Ok(response)
}
