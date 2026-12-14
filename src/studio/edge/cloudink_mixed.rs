//! Mixed catalogs for the dedicated, explicitly enabled rehearsal only.
//! Existing CloudInk short page anchors keep their legacy projection unless
//! the request explicitly selects the merged list.
use dioxus::prelude::*;
use std::collections::{BTreeMap, BTreeSet};
use worker::{Env, Response, Result, Url};

use crate::studio::{model::Kind, routes::detail_path, ui::beijing_time};

use super::super::{Studio, publications::PublishedEntry, publishing};
use super::{
    Article, CalendarMonths, Catalog, MIXED_SHORTS_SUFFIX, POST_PAGE, POSTS, PreviewMedia,
    ReaderSite, Route, SHORT_PAGE, SHORTS, Short, SiteSettings, authors, calendar_document,
    document_with_nav, filter_nav_with_suffix, numbered, pager_with_suffix, post_byline, post_path,
    problem, short_card, ui, window,
};

#[path = "cloudink_discovery.rs"]
mod discovery;
pub(super) use discovery::sitemap;

pub(super) async fn page(
    env: &Env,
    url: &Url,
    route: Route<'_>,
    legacy: &Catalog<'_>,
    legacy_site: &ReaderSite,
    media: Option<PreviewMedia<'_, '_>>,
) -> Result<Response> {
    let (kind, number, author) = match route {
        Route::Posts(num) => (Kind::Article, num, None),
        Route::AuthorPosts(id, num) => (Kind::Article, num, Some(id)),
        Route::Shorts(num) => (Kind::Short, num, None),
        Route::AuthorShorts(id, num) => (Kind::Short, num, Some(id)),
        Route::Calendar(_) => (Kind::Short, 1, None),
        Route::Archive | Route::Feed | Route::Search => (Kind::Article, 1, None),
        _ => return problem(404, "不是合并列表路径。"),
    };
    let Some(studio) = Studio::configured(env, url.origin().ascii_serialization()) else {
        return problem(503, "同域联调缺少原生发布配置，未返回不完整的列表。");
    };
    let Ok((native, false)) = publishing::catalog(&studio, kind).await else {
        return problem(503, "无法完整读取原生发布列表，未返回不完整的合并结果。");
    };
    let default_native = SiteSettings::default();
    // The fallback byline and header use the same public settings snapshot.
    let native_site = legacy_site.native.as_ref().unwrap_or(&default_native);
    let Some(rows) = merge(kind, legacy, &native, native_site) else {
        return problem(
            503,
            "原生发布索引包含重复身份或无效日期，未返回不完整的合并结果。",
        );
    };
    match route {
        Route::Calendar(month) => return calendar(&rows, month, legacy_site),
        Route::Archive => return discovery::archive(&rows, legacy_site),
        Route::Feed => return discovery::rss(&rows, url, legacy_site),
        Route::Search => return discovery::search(&studio, &rows, url, legacy_site).await,
        _ => {}
    }
    let options = options(&rows, legacy_site);
    let name = author.and_then(|id| options.get(id).copied());
    if author.is_some() && name.is_none() {
        return problem(404, "没有这个作者的已发布内容。");
    }
    let filtered: Vec<_> = rows
        .iter()
        .filter(|row| name.is_none_or(|name| row.authors.contains(&name)))
        .collect();
    let is_post = kind == Kind::Article;
    let (root, page_size, suffix) = if is_post {
        (POSTS, POST_PAGE, "")
    } else {
        (SHORTS, SHORT_PAGE, MIXED_SHORTS_SUFFIX)
    };
    let Some((slice, pages)) = window(filtered.len(), page_size, number) else {
        return problem(404, "找不到这一页。");
    };
    let entries = &filtered[slice];
    let base = author.map_or_else(|| root.to_owned(), |id| format!("{root}author/{id}/"));
    let label = kind.label();
    document_with_nav(
        200,
        label,
        root,
        legacy_site,
        true,
        rsx! {
            section {
                class: if is_post { "panel glass-surface article-index" } else { "shorts-layout" },
                aria_labelledby: "mixed-title",
                h1 { id: "mixed-title", "{label}" }
                p { class: "page-summary", "同域联调 · 合并显示旧站和原生已发布内容" }
                if !is_post {
                    a { class: "tap-link", href: "/shorts/calendar/{MIXED_SHORTS_SUFFIX}", "按合并日历浏览" }
                    a { class: "tap-link", href: numbered(SHORTS, number), "查看旧站原分页" }
                }
                {filter_nav_with_suffix(root, &options, author, suffix)}
                if entries.is_empty() { p { "没有已发布内容。" } }
                if is_post {
                    ul { class: "article-list", role: "list",
                        for row in entries {
                            li { key: "{row.namespace()}:{row.key()}", "data-source": row.namespace(), {article_row(row)} }
                        }
                    }
                } else {
                    div { class: "shorts-results",
                        for row in entries {
                            {short_row(row, url, media)}
                        }
                    }
                }
                {pager_with_suffix(&base, number, pages, suffix)}
            }
        },
    )
}

enum Item<'a> {
    LegacyArticle(&'a Article<'a>),
    LegacyShort(&'a Short<'a>),
    Native(&'a PublishedEntry),
}

struct Row<'a> {
    item: Item<'a>,
    /// Beijing civil day for articles, Beijing wall minute for short notes.
    /// Dates are fixed-width; never acquire/display invented seconds.
    stamp: String,
    authors: Vec<&'a str>,
}

impl Row<'_> {
    fn key(&self) -> &str {
        match &self.item {
            Item::LegacyArticle(p) => p.slug,
            Item::LegacyShort(p) => p.slug,
            Item::Native(p) => &p.key,
        }
    }

    fn namespace(&self) -> &'static str {
        match &self.item {
            Item::LegacyArticle(_) | Item::LegacyShort(_) => "cloudink",
            Item::Native(_) => "native",
        }
    }
}

fn merge<'a>(
    kind: Kind,
    legacy: &'a Catalog<'a>,
    native: &'a [PublishedEntry],
    native_site: &'a SiteSettings,
) -> Option<Vec<Row<'a>>> {
    let mut output: Vec<_> = if kind == Kind::Article {
        legacy
            .articles
            .iter()
            .map(|article| Row {
                item: Item::LegacyArticle(article),
                stamp: article
                    .updated
                    .as_deref()
                    .unwrap_or(&article.date)
                    .to_owned(),
                authors: article.authors.iter().map(String::as_str).collect(),
            })
            .collect()
    } else {
        legacy
            .shorts
            .iter()
            .map(|note| Row {
                item: Item::LegacyShort(note),
                stamp: note.date.clone(),
                authors: note.authors.iter().map(String::as_str).collect(),
            })
            .collect()
    };
    if !unique_native(native) {
        return None;
    }
    for entry in native {
        let stamp = if kind == Kind::Article {
            entry
                .dates
                .updated
                .or(entry.dates.article_day)
                .map_or_else(
                    || beijing_time(entry.dates.at).map(|time| time.date_naive().to_string()),
                    |day| Some(day.to_string()),
                )?
        } else {
            beijing_time(entry.dates.at)?
                .format("%Y-%m-%d %H:%M")
                .to_string()
        };
        if stamp.len() != if kind == Kind::Article { 10 } else { 16 } {
            return None;
        }
        output.push(Row {
            item: Item::Native(entry),
            stamp,
            authors: publishing::listed_authors(entry, native_site),
        });
    }
    // Keeping CloudInk first on a cross-source tie also keeps its own stable
    // descending identifier order. Equal slugs in different stores never collapse.
    output.sort_unstable_by(|a, b| {
        b.stamp
            .cmp(&a.stamp)
            .then_with(|| a.namespace().cmp(b.namespace()))
            .then_with(|| b.key().cmp(a.key()))
    });
    Some(output)
}

fn unique_native(native: &[PublishedEntry]) -> bool {
    let mut ids = BTreeSet::new();
    let mut keys = BTreeSet::new();
    native
        .iter()
        .all(|row| ids.insert(row.id.as_str()) && keys.insert(row.key.as_str()))
}

fn options<'a>(rows: &[Row<'a>], site: &SiteSettings) -> BTreeMap<String, &'a str> {
    let names: BTreeSet<_> = rows
        .iter()
        .flat_map(|row| row.authors.iter().copied())
        .collect();
    if names.len() == 1 && names.contains(site.default_author.as_str()) {
        return BTreeMap::new();
    }
    // This is filtering by displayed byline, not joining account identities.
    names
        .into_iter()
        .map(|name| (authors::id(name), name))
        .collect()
}

fn article_row(row: &Row<'_>) -> Element {
    match row.item {
        Item::LegacyArticle(post) => ui::article_card_link(
            &post_path(post.slug),
            &post.title,
            &post.summary,
            post_byline(post),
            true,
        ),
        Item::Native(post) => {
            let names = row.authors.join("、");
            ui::article_card_link(
                &detail_path(Kind::Article, &post.key),
                &post.title,
                &post.summary,
                rsx! {
                    {publishing::article_byline(post.dates)}
                    if !names.is_empty() { span { class: "byline", "{names}" } }
                },
                true,
            )
        }
        Item::LegacyShort(_) => rsx! {},
    }
}

fn short_row(row: &Row<'_>, url: &Url, media: Option<PreviewMedia<'_, '_>>) -> Element {
    match row.item {
        Item::LegacyShort(note) => short_card(note, url, media),
        Item::Native(note) => {
            let names = row.authors.join("、");
            // The native public list also uses a bounded published excerpt;
            // the canonical native detail owns full Markdown and its media.
            rsx! {
                article { class: "panel glass-surface article-reading glass-reading", id: "native-short-{note.key}",
                    header { class: "note-header byline",
                        h2 { time { "{row.stamp}" } }
                        span { "（北京时间）" }
                        if !names.is_empty() { span { "{names}" } }
                        a { class: "tap-link", href: detail_path(Kind::Short, &note.key), "{note.title}" }
                    }
                    if !note.summary.is_empty() { p { class: "prose", "{note.summary}" } }
                }
            }
        }
        Item::LegacyArticle(_) => rsx! {},
    }
}

fn calendar(rows: &[Row<'_>], month: Option<&str>, site: &ReaderSite) -> Result<Response> {
    let mut months = CalendarMonths::new();
    for (index, row) in rows.iter().enumerate() {
        let target = match row.item {
            Item::LegacyShort(note) => format!(
                "{}{MIXED_SHORTS_SUFFIX}#note:{}",
                numbered(SHORTS, 1 + index / SHORT_PAGE),
                note.slug,
            ),
            Item::Native(note) => detail_path(Kind::Short, &note.key),
            Item::LegacyArticle(_) => continue,
        };
        let day = &row.stamp[..10];
        let entry = months
            .entry(day[..7].into())
            .or_default()
            .entry(day.into())
            .or_default();
        *entry = (entry.0 + 1, target);
    }
    calendar_document(&months, month, site, MIXED_SHORTS_SUFFIX)
}
