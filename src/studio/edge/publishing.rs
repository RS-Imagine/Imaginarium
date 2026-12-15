use chrono::NaiveDate;
use dioxus::prelude::*;
use futures_util::{StreamExt, TryStreamExt, stream, try_join};
use serde::Deserialize;
use worker::{Request, Response, Result, Url};

use super::super::{
    dates::PublishedDates,
    feed,
    model::{Kind, ListContext, valid_id},
    routes::{self, Calendar, Reader, detail_path, list_path, numbered_path, valid_slug},
    site::SiteSettings,
    ui::{self, DraftHeading, ReaderView, SavedTime},
};
use super::{
    Studio, accepts_csrf, authors, invalid_form, media, missing,
    publications::{PublishedEntry, Transition},
    read_form, redirect,
    repository::{Grant, invalid_object},
    screen, site, unauthorized,
};

const ROOT: &str = "/";
const CONFLICT: &str = "草稿或发布状态已更新。请核对当前版本，再选择发布或撤回。";

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Action {
    Publish,
    Withdraw,
}

#[derive(Deserialize)]
struct PublicationForm {
    csrf: String,
    generation: u64,
    revision: Option<u64>,
    action: Action,
    slug: Option<String>,
}

pub(super) async fn manage(
    studio: &Studio,
    grant: &Grant,
    context: &ListContext,
    id: &str,
    notice: Option<(u16, &'static str)>,
) -> Result<Response> {
    let kind = context.kind;
    if !valid_id(id) {
        return missing();
    }
    let (state, draft) = try_join!(
        studio.data.publication(kind, id),
        studio.data.draft_header(kind, id)
    )?;
    let revision = draft.as_ref().map(|draft| draft.revision);
    if revision.is_none() && state.generation == 0 {
        return missing();
    }
    let live = state.visible.as_ref().map(|record| record.revision);
    let status = match (live, state.generation) {
        (Some(revision), _) => format!("已发布版本 {revision}"),
        (None, 0) => "尚未发布".to_owned(),
        (None, _) => "已撤回".to_owned(),
    };
    let publish_label = match (live, state.generation) {
        (Some(_), _) => "发布新版",
        (None, 0) => "发布已保存版本",
        (None, _) => "重新发布",
    };
    let publish_revision = revision.filter(|revision| Some(*revision) != live);
    let title = draft
        .as_ref()
        .map_or(kind.label(), |draft| kind.display_title(&draft.title));
    let heading = "管理发布";
    let (back_href, back_label) = if revision.is_some() {
        (context.preview_url(id), "返回预览")
    } else {
        (context.list_url(), "返回列表")
    };
    let endpoint = context.publication_url(id);
    let legacy_endpoint = format!("{}/{id}/legacy-link", context.list_url());
    let canonical = detail_path(kind, state.slug.as_deref().unwrap_or(id));
    screen(
        notice.map_or(200, |(code, _)| code),
        grant,
        kind,
        heading,
        rsx! {
            DraftHeading {
                title: heading.to_owned(),
                back_href,
                back_label,
                if live.is_some() {
                    form { method: "post", action: "{endpoint}",
                        input { r#type: "hidden", name: "csrf", value: "{grant.csrf}" }
                        input { r#type: "hidden", name: "generation", value: "{state.generation}" }
                        button { class: "studio-button", r#type: "submit", name: "action", value: "withdraw", "撤回发布" }
                    }
                }
                if let Some(revision) = publish_revision {
                    form { id: "publish-form", method: "post", action: "{endpoint}",
                        input { r#type: "hidden", name: "csrf", value: "{grant.csrf}" }
                        input { r#type: "hidden", name: "generation", value: "{state.generation}" }
                        input { r#type: "hidden", name: "revision", value: "{revision}" }
                        button { class: "studio-button is-primary", r#type: "submit", name: "action", value: "publish", "{publish_label}" }
                    }
                }
            }
            section { class: "panel glass-surface studio-preview-panel studio-publication-panel glass-lifted", aria_labelledby: "publication-title",
                header { class: "studio-preview-heading",
                    h2 { id: "publication-title", "{title}" }
                    p { class: "studio-muted", "{status}" }
                }
                if let Some((_, message)) = notice {
                    p { class: "studio-save-error", role: "alert", "{message}" }
                }
                if let Some(revision) = revision {
                    p {
                        match live {
                            Some(published) if published == revision => rsx! { "当前草稿与公开版本一致。" },
                            Some(_) => rsx! { "草稿版本 {revision} 待发布。" },
                            None => rsx! { "当前保存的草稿为版本 {revision}。发布只公开此处的保存版本。" },
                        }
                    }
                }
                if state.generation == 0 {
                    div { class: "studio-field",
                        label { r#for: "publication-slug", "公开地址 · {list_path(kind)}" }
                        input { id: "publication-slug", form: "publish-form", name: "slug", required: true,
                            maxlength: "64", placeholder: "rainy-day", autocomplete: "off", aria_describedby: "slug-help" }
                        p { id: "slug-help", class: "studio-muted", "用小写英文或数字，可用连字符分隔。首次发布后地址固定，撤回后仍保留。" }
                    }
                } else {
                    p { "公开地址 " code { "{canonical}" } }
                }
                p { class: "studio-muted", "正文可引用私有图片库里的 PNG、JPEG、GIF 和 WebP。图片只有在稿件发布且引用时可见。" }
                form { class: "studio-login-form", method: "post", action: "{legacy_endpoint}",
                    input { r#type: "hidden", name: "csrf", value: "{grant.csrf}" }
                    div { class: "studio-field",
                        label { r#for: "legacy-address", "旧链接的末段" }
                        input { id: "legacy-address", name: "alias", required: true, maxlength: "100", placeholder: "Old_Post_2024", aria_describedby: "legacy-address-help" }
                        small { id: "legacy-address-help", class: "studio-muted", "仅填旧链接最后一段，不填完整网址。保留原大小写；已属于其他稿件的地址不会被覆盖。" }
                    }
                    button { class: "studio-button", r#type: "submit", "登记旧链接" }
                }
                if live.is_some() {
                    p {
                        a { class: "studio-back", href: "{canonical}", "查看公开版本" }
                    }
                }
            }
        },
    )
}

pub(super) async fn change(
    request: &mut Request,
    studio: &Studio,
    grant: &Grant,
    context: &ListContext,
    id: &str,
    token_hash: &str,
) -> Result<Response> {
    let kind = context.kind;
    if !valid_id(id) {
        return missing();
    }
    let form: PublicationForm = match read_form(request, 4096).await {
        Ok(form) => form,
        Err(error) => return error.response(),
    };
    if !accepts_csrf(grant, &form.csrf) {
        return invalid_form();
    }
    let draft = match form.action {
        Action::Withdraw => None,
        Action::Publish => {
            if form.generation == 0 && !form.slug.as_deref().is_some_and(valid_slug) {
                return manage(
                    studio,
                    grant,
                    context,
                    id,
                    Some((
                        422,
                        "请填写有效的公开地址，不能使用保留字 calendar 或稿件 ID。",
                    )),
                )
                .await;
            }
            let Some(draft) = studio.data.get(kind, id).await? else {
                return missing();
            };
            if form.revision != Some(draft.revision) {
                return manage(studio, grant, context, id, Some((409, CONFLICT))).await;
            }
            if let Err(message) = draft.fields.validate(kind) {
                return manage(studio, grant, context, id, Some((422, message))).await;
            }
            let images = match media::validate_public_images(studio, &draft.fields.markdown).await?
            {
                Ok(images) => images,
                Err(message) => {
                    return manage(studio, grant, context, id, Some((422, message))).await;
                }
            };
            Some((draft, images))
        }
    };
    match studio
        .data
        .change_publication(kind, id, form.generation, draft, form.slug, token_hash)
        .await?
    {
        Transition::Committed => redirect(&context.publication_url(id)),
        Transition::Conflict => manage(studio, grant, context, id, Some((409, CONFLICT))).await,
        Transition::Taken => {
            manage(
                studio,
                grant,
                context,
                id,
                Some((409, "此公开地址已被占用，请换一个地址。")),
            )
            .await
        }
        Transition::Revoked => unauthorized(false),
    }
}

pub(super) async fn read(studio: &Studio, url: &Url, request: &Request) -> Result<Response> {
    // Only the five direct tabs negotiate a lighter response. Navigation,
    // publication checks, and data reads are identical for both variants.
    let tab = url.query().is_none()
        && matches!(
            url.path(),
            "/" | "/articles/" | "/shorts/" | "/about/" | "/archive/"
        );
    let view = ReaderView {
        list_marker: crate::ui::list_marker_for(url.path(), url.query()),
        swap: tab && request.headers().get("x-imaginarium-view")?.as_deref() == Some("main"),
    };
    let mut response = match read_page(studio, url, request, view).await {
        Ok(response) => response,
        Err(_) => reading_problem(503, "暂时无法读取发布内容，请稍后重试。")?,
    };
    if tab {
        response.headers_mut().set("vary", "X-Imaginarium-View")?;
    }
    Ok(response)
}

async fn read_page(
    studio: &Studio,
    url: &Url,
    request: &Request,
    view: ReaderView,
) -> Result<Response> {
    // Static/error routes need no settings read. On data-heavy pages, poll
    // settings alongside the first R2 request instead of serialising both.
    match routes::reader(url.path()) {
        Reader::Robots => Response::ok(format!(
            "User-agent: *\nDisallow: /studio\nDisallow: /admin\nDisallow: /api/\nSitemap: {}/sitemap.xml\n",
            studio.origin
        )),
        Reader::Feed => {
            let (site, (items, partial)) =
                try_join!(site::published(studio), publication_window(studio, true))?;
            publication_xml(
                feed::render(&studio.origin, items, partial, &site),
                "application/rss+xml; charset=utf-8",
            )
        }
        Reader::Sitemap => {
            let (items, partial) = publication_window(studio, false).await?;
            publication_xml(
                feed::sitemap(&studio.origin, items, partial),
                "application/xml; charset=utf-8",
            )
        }
        Reader::Search => {
            let pane = request.headers().get("x-imaginarium-search")?.as_deref() == Some("pane");
            search(studio, url, pane).await
        }
        Reader::Archive => archive(studio, view).await,
        Reader::Home => {
            // Find the featured entries by original date, not draft insertion order.
            let (site, (articles, _), (shorts, _)) = try_join!(
                site::published(studio),
                catalog(studio, Kind::Article),
                catalog(studio, Kind::Short)
            )?;
            let page = home(
                &articles,
                &shorts,
                (articles.len() > ARTICLE_PAGE_SIZE).then(|| numbered_path(Kind::Article, 2)),
                (shorts.len() > SHORT_PAGE_SIZE).then(|| numbered_path(Kind::Short, 2)),
                &site,
            );
            reader_document(view, "首页", ROOT, page, &site)
        }
        Reader::About => {
            let site = site::published(studio).await?;
            let about = site::render_about(&site.about, url).map_err(|_| invalid_object())?;
            reader_document(
                view,
                crate::content::ABOUT_TITLE,
                crate::content::ABOUT_URL,
                rsx! {
                    div { class: "reader-columns",
                        article { class: "panel glass-surface article-reading about-reading glass-reading glass-frosted",
                            div { class: "article-inner",
                                h1 { "关于本站" }
                                div { class: "prose markdown-body article-prose", dangerous_inner_html: about.html }
                                if site.about.is_empty() {
                                    p { "暂未填写关于页面。" }
                                }
                            }
                        }
                        crate::ui::SiteContext {}
                    }
                },
                &site,
            )
        }
        Reader::Theme => redirect("/theme.css"),
        Reader::List(kind) if has_cursor(url) => read_list(studio, url, kind, None).await,
        Reader::List(kind) => read_numbered(studio, view, kind, 1, None).await,
        Reader::Numbered(kind, page) => read_numbered(studio, view, kind, page, None).await,
        Reader::Calendar(selection) if has_cursor(url) => {
            read_list(studio, url, Kind::Short, Some(selection)).await
        }
        Reader::Calendar(selection) => {
            read_numbered(studio, view, Kind::Short, 1, Some(selection)).await
        }
        Reader::Detail(kind, key) => read_detail(studio, kind, key).await,
        Reader::Author(kind, id, page) => {
            author_page(studio, kind, id, page, &site::published(studio).await?).await
        }
        Reader::AuthorAvatar(kind, key, id) => authors::avatar(studio, kind, key, id).await,
        Reader::LegacyPost(key) => legacy_redirect(studio, Kind::Article, key).await,
        Reader::LegacyShort(key) => legacy_redirect(studio, Kind::Short, Some(key)).await,
        Reader::Missing | Reader::PublishedImage(..) => reading_problem(404, "此内容当前不可见。"),
    }
}

async fn legacy_redirect(studio: &Studio, kind: Kind, key: Option<&str>) -> Result<Response> {
    let location = if let Some(key) = key {
        let Some((canonical, _)) = studio.data.published(kind, key).await? else {
            return reading_problem(404, "此内容当前不可见。");
        };
        detail_path(kind, &canonical)
    } else {
        list_path(kind).to_owned()
    };
    permanent_redirect(&location)
}

fn permanent_redirect(location: &str) -> Result<Response> {
    let mut response = Response::empty()?.with_status(308);
    response.headers_mut().set("location", location)?;
    Ok(response)
}

async fn publication_window(
    studio: &Studio,
    articles_only: bool,
) -> Result<(Vec<feed::Item>, bool)> {
    if articles_only {
        return publication_window_kind(studio, Kind::Article, 8, 128).await;
    }
    let ((mut articles, articles_partial), (shorts, shorts_partial)) = try_join!(
        publication_window_kind(studio, Kind::Article, 2, 20),
        publication_window_kind(studio, Kind::Short, 2, 20)
    )?;
    articles.extend(shorts);
    Ok((articles, articles_partial || shorts_partial))
}

async fn publication_window_kind(
    studio: &Studio,
    kind: Kind,
    pages: usize,
    size: u32,
) -> Result<(Vec<feed::Item>, bool)> {
    let mut items = Vec::new();
    let mut cursor = None;
    // The next R2 cursor depends on the previous page; independent content
    // kinds are polled together by the caller, without raising scan limits.
    for _ in 0..pages {
        let (rows, next) = studio
            .data
            .published_page(kind, cursor.take(), size)
            .await?;
        items.extend(rows.into_iter().map(|row| feed::Item {
            kind,
            key: row.key,
            title: row.title,
            summary: row.summary,
            dates: row.dates,
        }));
        cursor = next;
        if cursor.is_none() {
            break;
        }
    }
    Ok((items, cursor.is_some()))
}

async fn archive(studio: &Studio, view: ReaderView) -> Result<Response> {
    use chrono::Datelike;
    type Entry = (NaiveDate, feed::Item);
    let (site, (items, partial)) =
        try_join!(site::published(studio), publication_window(studio, true))?;
    let total = items.len();
    let mut by_month = std::collections::BTreeMap::<(i32, u32), Vec<Entry>>::new();
    for item in items {
        let date = item
            .dates
            .article_day
            .or_else(|| ui::beijing_time(item.dates.at).map(|d| d.date_naive()))
            .ok_or_else(invalid_object)?;
        by_month
            .entry((date.year(), date.month()))
            .or_default()
            .push((date, item));
    }
    for group in by_month.values_mut() {
        group.sort_unstable_by(|(ad, a), (bd, b)| bd.cmp(ad).then_with(|| a.key.cmp(&b.key)));
    }
    reader_document(
        view,
        "文章归档",
        "/archive/",
        rsx! {
            div { class: "reader-columns",
                section { class: "panel glass-surface article-index glass-frosted", aria_labelledby: "archive-title",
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
                                for (date, item) in items {
                                    li { key: "{item.key}",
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
                crate::ui::SiteContext { about_link: true }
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

async fn search(studio: &Studio, url: &Url, pane: bool) -> Result<Response> {
    use super::super::search_text::{Query, SearchText};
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
        let mut snapshots = stream::iter(window)
            .map(|entry| studio.data.published(Kind::Article, &entry.id))
            .buffered(4);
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
        Some(if matches.is_empty() {
            "这批文章没有匹配结果。".to_owned()
        } else {
            format!("本批匹配 {} 篇", matches.len())
        })
    } else {
        None
    };
    let result_view = rsx! {
        div { id: "reader-search-response",
            if partial {
                p { class: "timeline-intro", "公开索引超出当前读取范围，搜索可能不完整。" }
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
                        a { class: "tap-link", href: "{previous}", "data-reader-search-page": "", "搜索前一批" }
                    }
                    if let Some(next) = next {
                        a { class: "tap-link", href: "{next}", "data-reader-search-page": "", "继续搜索较早文章" }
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
                section { class: "panel glass-surface shorts-stream glass-frosted",
                    header { class: "timeline-heading",
                        h1 { "搜索文章" }
                        form { role: "search", class: "reader-search", method: "get", action: "/search/",
                            label { r#for: "query", "标题、摘要或正文" }
                            div {
                                input { id: "query", name: "q", r#type: "search", maxlength: "64",
                                    value: "{keyword}", autocomplete: "off", enterkeyhint: "search", aria_describedby: "search-scope" }
                                button { r#type: "submit", "搜索" }
                            }
                        }
                        p { id: "search-scope", class: "timeline-intro",
                            "只搜索已发布的文章，按原公开日期从近到远，每批检索 10 篇。关键词最多 64 个字符。" }
                    }
                    {result_view}
                }
                crate::ui::SiteContext { about_link: true }
            }
        };
        reading("搜索", "/search/", page, &site)?
    } else {
        Response::from_html(dioxus_ssr::render_element(result_view))?
    };
    response.headers_mut().set("vary", "X-Imaginarium-Search")?;
    Ok(response.with_status(status))
}

fn publication_xml(xml: Option<String>, mime: &str) -> Result<Response> {
    let xml = xml.ok_or_else(invalid_object)?;
    let mut response = Response::from_bytes(xml.into_bytes())?;
    response.headers_mut().set("content-type", mime)?;
    Ok(response)
}

fn home(
    articles: &[PublishedEntry],
    shorts: &[PublishedEntry],
    article_next: Option<String>,
    short_next: Option<String>,
    site: &SiteSettings,
) -> Element {
    use crate::{
        content::{ABOUT_TITLE, ARTICLES_URL},
        notes::SHORTS_URL,
        ui::{AboutEntry, Glyph, OutlineIcon},
    };
    rsx! {
        div { class: "home",
            header { class: "page-heading home-heading",
                if !site.subtitle.is_empty() { p { class: "reader-kicker", "{site.subtitle}" } }
                h1 { if site.headline.is_empty() { "{site.title}" } else { "{site.headline}" } }
            }
            div { class: "reader-columns home-columns",
                aside { class: "home-intro glass-surface glass-sheen glass-glint-track", aria_label: "站点简介",
                    h2 { "{ABOUT_TITLE}" }
                    p { class: "page-summary", "{site.description}" }
                    AboutEntry { shortcuts: true }
                }
                div { class: "reader-stack home-writing",
                    section { class: "panel glass-surface feature-panel glass-lifted glass-glint-track", aria_labelledby: "writing-title",
                        div { class: "panel-heading",
                            p { class: "section-label feature-kicker", OutlineIcon { icon: Glyph::Article } "文章" }
                            a { class: "tap-link", href: ARTICLES_URL, "全部文章 →" }
                        }
                        if let Some(article) = articles.first() {
                            h2 { id: "writing-title", class: "feature-title",
                                a { href: detail_path(Kind::Article,&article.key), "{article.title}" }
                            }
                            if !article.summary.is_empty() { p { class: "feature-summary", "{article.summary}" } }
                            {article_byline(article.dates)}
                            {authors::links(Kind::Article, &article.key, listed_authors(article, site))}
                            a { class: "tap-link feature-read", href: detail_path(Kind::Article,&article.key),
                                "阅读全文" span { aria_hidden: "true", "→" }
                            }
                        } else { {ui::home_empty(Kind::Article,article_next.as_deref())} }
                    }
                    if articles.len() > 1 {
                        section { class: "panel glass-surface more-articles glass-frosted",
                            h2 { "更多文章" }
                            {article_cards(&articles[1..articles.len().min(5)],false,site)}
                        }
                    }
                }
                aside { class: "reader-context reader-stack home-context",
                    section { class: "panel glass-surface home-short glass-sheen",
                        div { class: "panel-heading",
                            h2 { "短记" }
                            a { class: "tap-link", href: SHORTS_URL, "全部短记 →" }
                        }
                        if shorts.is_empty() { {ui::home_empty(Kind::Short,short_next.as_deref())} }
                        for entry in shorts.iter().take(3) {
                            div { class: "short-preview",
                                div { class: "byline", {public_time(entry.dates)} }
                                {authors::links(Kind::Short, &entry.key, listed_authors(entry, site))}
                                a { class: "tap-link short-preview-link", href: detail_path(Kind::Short,&entry.key),
                                    strong { "{entry.title}" }
                                    span { "{entry.summary}" }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

fn listed_authors<'a>(entry: &'a PublishedEntry, site: &'a SiteSettings) -> Vec<&'a str> {
    match &entry.authors {
        Some(names) => site.byline(names.iter().map(String::as_str).collect()),
        None => Vec::new(), // Legacy metadata has no byline; never guess before loading the snapshot.
    }
}

fn article_cards(entries: &[PublishedEntry], index: bool, site: &SiteSettings) -> Element {
    rsx! {
        ul { class: "article-list", role: "list",
            for entry in entries {
                li { key: "{entry.key}",
                    {crate::ui::article_card_link(
                        &detail_path(Kind::Article, &entry.key),
                        &entry.title, &entry.summary, article_byline(entry.dates), index,
                    )}
                    {authors::links(Kind::Article, &entry.key, listed_authors(entry, site))}
                }
            }
        }
    }
}

fn cursor_query(cursor: Option<&str>) -> String {
    cursor
        .map(|value| {
            format!(
                "?{}",
                serde_urlencoded::to_string([("cursor", value)]).expect("string pair")
            )
        })
        .unwrap_or_default()
}

fn pager(location: &str, first: bool, next: Option<&str>) -> Element {
    rsx! {
        if !first || next.is_some() {
            nav { class: "panel-heading", aria_label: "公开列表分页",
                if !first { a { class: "tap-link", href: "{location}", "第一页" } }
                if next.is_some() { a { class: "tap-link", href: format!("{location}{}",cursor_query(next)), "下一页" } }
            }
        }
    }
}

async fn author_page(
    studio: &Studio,
    kind: Kind,
    id: &str,
    number: usize,
    site: &SiteSettings,
) -> Result<Response> {
    let mut matches = Vec::new();
    let mut name = None;
    let mut cursor = None;
    let mut legacy_reads = 0usize;
    // A network request must never become an unbounded bucket scan. Metadata
    // pages carry names for new releases; only old visible snapshots need gets.
    for _ in 0..8 {
        let (rows, next) = studio.data.published_page(kind, cursor.take(), 200).await?;
        for mut row in rows {
            if row.authors.is_none() {
                // Releases made before byline metadata remain filterable. Bound
                // individual snapshot reads to keep this from becoming a full R2 scan.
                legacy_reads += 1;
                if legacy_reads > 8 {
                    return reading_problem(503, "旧文章的作者索引尚未补齐，暂时不能按作者筛选。");
                }
                if let Some((_, snapshot)) = studio.data.published(kind, &row.key).await? {
                    row.authors = Some(
                        snapshot
                            .fields
                            .byline()
                            .into_iter()
                            .map(str::to_owned)
                            .collect(),
                    );
                }
            }
            if let Some(author) = listed_authors(&row, site)
                .into_iter()
                .find(|author| authors::id(author) == id)
            {
                name.get_or_insert_with(|| author.to_owned());
                matches.push(row);
            }
        }
        cursor = next;
        if cursor.is_none() {
            break;
        }
    }
    if cursor.is_some() {
        return reading_problem(503, "公开内容超出当前作者筛选范围，需先建立完整作者索引。");
    }
    let Some(name) = name else {
        return reading_problem(404, "此作者没有公开内容。");
    };
    let size = if kind == Kind::Article { 10 } else { 3 };
    matches.sort_by(|left, right| {
        right
            .dates
            .at
            .cmp(&left.dates.at)
            .then_with(|| right.key.cmp(&left.key))
    });
    let offset = (number - 1) * size;
    if offset >= matches.len() {
        return reading_problem(404, "此作者没有这一页公开内容。");
    }
    let rows = &matches[offset..matches.len().min(offset + size)];
    let title = format!("{}的{}", name, kind.label());
    let route = authors::list_url(kind, id, number);
    reading(
        &title,
        &route,
        rsx! {
            div { class: "reader-columns",
                section { class: "panel glass-surface shorts-stream glass-frosted",
                    header { class: "timeline-heading",
                        h1 { "{title}" }
                        a { class: "tap-link", href: list_path(kind), "查看全部{kind.label()}" }
                    }
                    if kind == Kind::Article { {article_cards(rows, true, site)} }
                    else { {short_timeline(rows, site)} }
                    nav { class: "panel-heading", aria_label: "作者筛选分页",
                        if number > 1 {
                            a { class: "tap-link", href: authors::list_url(kind, id, number - 1), "上一页" }
                        }
                        if offset + size < matches.len() {
                            a { class: "tap-link", href: authors::list_url(kind, id, number + 1), "下一页" }
                        }
                    }
                }
                crate::ui::SiteContext { about_link: true }
            }
        },
        site,
    )
}

const ARTICLE_PAGE_SIZE: usize = 10;
const SHORT_PAGE_SIZE: usize = 3;
const CATALOG_BATCH: u32 = 128;
const CATALOG_READS: usize = 8;

async fn catalog(studio: &Studio, kind: Kind) -> Result<(Vec<PublishedEntry>, bool)> {
    let mut all = Vec::new();
    let mut cursor = None;
    for _ in 0..CATALOG_READS {
        let (rows, next) = studio
            .data
            .published_page(kind, cursor.take(), CATALOG_BATCH)
            .await?;
        all.extend(rows);
        cursor = next;
        if cursor.is_none() {
            break;
        }
    }
    all.sort_unstable_by(|a, b| b.dates.at.cmp(&a.dates.at).then_with(|| a.key.cmp(&b.key)));
    Ok((all, cursor.is_some()))
}

fn has_cursor(url: &Url) -> bool {
    url.query_pairs().any(|(k, _)| k == "cursor")
}

struct Numbered {
    page: usize,
    pages: usize,
    incomplete: bool,
    calendar_dates: Option<std::collections::BTreeSet<NaiveDate>>,
}

impl Numbered {
    fn pagination(&self, kind: Kind) -> Element {
        let page = self.page;
        let pages = self.pages;
        let back = (page > 1).then(|| numbered_path(kind, page - 1));
        let ahead = (page < pages).then(|| numbered_path(kind, page + 1));
        rsx! {
            if pages > 1 {
                nav { class: "panel-heading", aria_label: "公开列表分页",
                    if let Some(back) = back { a { class: "tap-link", href: "{back}", "上一页" } }
                    span { "第 {page} / {pages} 页" }
                    if let Some(ahead) = ahead { a { class: "tap-link", href: "{ahead}", "下一页" } }
                }
            }
        }
    }
}

async fn read_numbered(
    studio: &Studio,
    view: ReaderView,
    kind: Kind,
    page: usize,
    selection: Option<Calendar>,
) -> Result<Response> {
    let (site, (catalog, partial)) = try_join!(site::published(studio), catalog(studio, kind))?;
    let length = if kind == Kind::Article {
        ARTICLE_PAGE_SIZE
    } else {
        SHORT_PAGE_SIZE
    };
    let pages = if selection.is_some() {
        1
    } else {
        catalog.len().div_ceil(length).max(1)
    };
    if page > pages {
        return reading_problem(404, "找不到这一页公开内容。");
    }
    let calendar_dates =
        (kind == Kind::Short).then(|| catalog.iter().filter_map(publication_day).collect());
    let info = Numbered {
        page,
        pages,
        incomplete: partial,
        calendar_dates,
    };
    let rows: Vec<_> = if selection.is_some() {
        catalog
    } else {
        catalog
            .into_iter()
            .skip((page - 1) * length)
            .take(length)
            .collect()
    };
    if kind == Kind::Short {
        return shorts_page(rows, None, None, selection, view, Some(&info), &site);
    }
    let location = numbered_path(kind, page);
    reader_document(
        view,
        "文章",
        &location,
        rsx! {
            div { class: "reader-columns",
                section { class: "panel glass-surface shorts-stream glass-frosted",
                    header { class: "timeline-heading",
                        h1 { "文章" }
                        a { class: "tap-link", href: "/archive/", "按月份浏览归档 →" }
                        if partial {
                            p { class: "timeline-intro", "公开索引超出当前读取范围，分页可能不完整。" }
                        }
                    }
                    if rows.is_empty() { p { class: "empty-notes", "还没有已发布文章。" } }
                    else { {article_cards(&rows,true,&site)} }
                    {info.pagination(kind)}
                }
                crate::ui::SiteContext { about_link: true }
            }
        },
        &site,
    )
}

async fn read_list(
    studio: &Studio,
    url: &Url,
    kind: Kind,
    calendar: Option<Calendar>,
) -> Result<Response> {
    let cursor = url
        .query_pairs()
        .find_map(|(name, value)| (name == "cursor").then(|| value.into_owned()));
    if cursor
        .as_ref()
        .is_some_and(|value| value.is_empty() || value.len() > 1024)
    {
        return reading_problem(400, "分页链接无效，请从公开列表重新进入。");
    }
    let first = cursor.is_none();
    // Publication gates are ordered by draft key, not publication time.
    // The grid and feed must describe the same bounded page, even after republication.
    let (site, (entries, next)) = try_join!(
        site::published(studio),
        studio.data.published_list(kind, cursor.clone())
    )?;
    // The canonical route alone also represents aliases and paginated results.
    let view = ReaderView::default();
    if kind == Kind::Short {
        return shorts_page(
            entries,
            cursor.as_deref(),
            next.as_deref(),
            calendar,
            view,
            None,
            &site,
        );
    }
    let location = list_path(kind);
    reader_document(
        view,
        kind.label(),
        location,
        rsx! {
            div { class: "reader-columns",
                section { class: "panel glass-surface shorts-stream glass-frosted",
                    header { class: "timeline-heading",
                        h1 { "{kind.label()}" }
                        p { class: "timeline-intro", "本页按发布时间倒序排列（北京时间）。点击署名可按作者筛选。" }
                        a { class: "tap-link", href: "/archive/", "按月份浏览归档 →" }
                    }
                    if entries.is_empty() {
                        p { class: "empty-notes",
                            if next.is_some() { "此页没有公开内容，可继续浏览下一页。" }
                            else { "本页没有已发布文章。" }
                        }
                    } else { {article_cards(&entries,true,&site)} }
                    {pager(location,first,next.as_deref())}
                }
                crate::ui::SiteContext { about_link: true }
            }
        },
        &site,
    )
}

fn publication_day(entry: &PublishedEntry) -> Option<NaiveDate> {
    ui::beijing_time(entry.dates.at).map(|at| at.date_naive())
}

fn shorts_page(
    mut entries: Vec<PublishedEntry>,
    cursor: Option<&str>,
    next: Option<&str>,
    calendar: Option<Calendar>,
    view: ReaderView,
    numbered: Option<&Numbered>,
    site: &SiteSettings,
) -> Result<Response> {
    use crate::{
        notes::{SHORTS_URL, calendar_url, month_start},
        shorts_ui::{CalendarGrid, CalendarLauncher, CalendarMonthNav, calendar_heading},
        ui::{Glyph, OutlineIcon},
    };
    let filtered = calendar.is_some();
    let daily = matches!(calendar, Some(Calendar::Day(_)));
    let dates = if let Some(global) = numbered.and_then(|view| view.calendar_dates.as_ref()) {
        global.clone()
    } else {
        entries
            .iter()
            .map(publication_day)
            .collect::<Option<std::collections::BTreeSet<_>>>()
            .ok_or_else(invalid_object)?
    };
    let date = match calendar {
        Some(Calendar::Month(date) | Calendar::Day(date)) => date,
        Some(Calendar::Latest) | None => dates
            .last()
            .copied()
            .or_else(|| ui::beijing_time(super::now_millis() as i64).map(|at| at.date_naive()))
            .ok_or_else(invalid_object)?,
    };
    let month = month_start(date);
    let month_url = calendar_url(month, false);
    let query = cursor_query(cursor);
    let partial = numbered.map_or(cursor.is_some() || next.is_some(), |view| view.incomplete);
    let (heading, location) = if filtered {
        entries.retain(|entry| {
            publication_day(entry).is_some_and(|day| {
                if daily {
                    day == date
                } else {
                    month_start(day) == month
                }
            })
        });
        (calendar_heading(date, daily), calendar_url(date, daily))
    } else {
        (
            "短记".to_owned(),
            numbered.map_or_else(
                || SHORTS_URL.to_owned(),
                |view| numbered_path(Kind::Short, view.page),
            ),
        )
    };
    let empty = match (filtered, partial, daily) {
        (false, _, _) if next.is_some() => "此页没有公开内容，可继续浏览下一页。",
        (false, _, _) => "本页没有已发布短记。",
        (true, true, true) => "本页没有这一天的公开短记。",
        (true, true, false) => "本页没有这个月的公开短记。",
        (true, false, true) => "当天没有公开短记。",
        (true, false, false) => "本月没有公开短记。",
    };
    let panel = rsx! {
        aside { class: if filtered { "panel glass-surface reader-context calendar-panel glass-frosted" } else { "panel glass-surface reader-context calendar-panel shorts-calendar-preview glass-frosted" },
            div { class: "panel-heading",
                h2 { class: "calendar-title", OutlineIcon { icon: Glyph::Calendar } "短记日历" }
                if filtered {
                    a { class: "tap-link", href: format!("{SHORTS_URL}{query}"), "全部短记" }
                } else {
                    a { class: "tap-link", href: format!("{month_url}{query}"), "按月浏览" }
                }
            }
            CalendarMonthNav {
                month, first_month: NaiveDate::from_ymd_opt(1,1,1).unwrap(),
                last_month: NaiveDate::from_ymd_opt(9999,12,1).unwrap(),
                link_to_month: daily, query: query.clone()
            }
            CalendarGrid { month, selected: daily.then_some(date), dates: dates.clone(), query: query.clone() }
            if partial {
                p { class: "timeline-intro",
                    if numbered.is_some() { "公开索引超出当前读取范围，日历可能不完整。" }
                    else { "日历只标记本页的短记。其他页也可能有同月的短记。" }
                }
            }
        }
    };
    let feed = rsx! {
        section { class: "panel glass-surface shorts-stream glass-frosted",
            header { class: "timeline-heading",
                div { class: "panel-heading",
                    h1 { "{heading}" }
                    if !filtered {
                        CalendarLauncher {
                            month, first_month: NaiveDate::from_ymd_opt(1,1,1).unwrap(),
                            last_month: NaiveDate::from_ymd_opt(9999,12,1).unwrap(),
                            dates, query: query.clone(), partial
                        }
                    }
                }
                p { class: "timeline-intro", "按发布时间（北京时间）倒序排列 · 本页 {entries.len()} 条" }
            }
            if entries.is_empty() {
                p { class: "empty-notes", "{empty}" }
            } else { {short_timeline(&entries, site)} }
            if let Some(view) = numbered { {view.pagination(Kind::Short)} }
            else { {pager(&location,cursor.is_none(),next)} }
        }
    };
    reader_document(
        view,
        &heading,
        &location,
        rsx! {
            if filtered {
                div { class: "reader-columns context-first", {panel} {feed} }
            } else {
                div { class: "reader-columns", {feed} {panel} }
            }
        },
        site,
    )
}

fn short_timeline(entries: &[PublishedEntry], site: &SiteSettings) -> Element {
    rsx! {
        div { class: "note-feed",
            for group in entries.chunk_by(|a,b| publication_day(a)==publication_day(b)) {
                section { class: "note-group",
                    if let Some(date) = publication_day(&group[0]) {
                        {crate::shorts_ui::note_day(date)}
                    } else { h2 { class: "note-day", "发布时间未知" } }
                    for entry in group {
                        article { class: "note-card", id: "note-{entry.key}",
                            span { id: "note:{entry.key}", aria_hidden: "true" }
                            header { class: "note-header",
                                div { class: "byline",
                                    if let Some(at) = ui::beijing_time(entry.dates.at) {
                                        time { datetime: at.to_rfc3339(), {at.format("%H:%M").to_string()} }
                                    }
                                }
                                {authors::links(Kind::Short, &entry.key, listed_authors(entry, site))}
                                h3 { class: "note-title",
                                    a { class: "tap-link", href: detail_path(Kind::Short,&entry.key), "{entry.title}" }
                                }
                            }
                            if !entry.summary.is_empty() { p { class: "prose", "{entry.summary}" } }
                        }
                    }
                }
            }
        }
    }
}

fn public_time(dates: PublishedDates) -> Element {
    if let Some(day) = dates.article_day {
        return rsx! { time { datetime: "{day}", "{day}" } };
    }
    rsx! { SavedTime { at: dates.at } }
}

fn article_byline(dates: PublishedDates) -> Element {
    rsx! {
        div { class: "byline",
            span {
                "发布于 "
                {public_time(dates)}
                if dates.article_day.is_none() { "（北京时间）" }
                if let Some(updated) = dates.updated.filter(|d| Some(*d) != dates.article_day) {
                    " · 更新于 "
                    time { datetime: "{updated}", "{updated}" }
                }
            }
        }
    }
}

async fn read_detail(studio: &Studio, kind: Kind, id: &str) -> Result<Response> {
    let (site, published) = try_join!(site::published(studio), studio.data.published(kind, id))?;
    let Some((canonical, snapshot)) = published else {
        return reading_problem(404, "此内容当前不可见。");
    };
    if id != canonical && !valid_id(id) {
        return permanent_redirect(&detail_path(kind, &canonical));
    }
    let dates = snapshot.dates(kind)?;
    let rendered = media::reader_markdown(
        studio,
        kind,
        &canonical,
        &snapshot.fields.markdown,
        &snapshot.images,
    )
    .map_err(|_| invalid_object())?;
    let title = snapshot.fields.display_title(kind);
    let authors = site.byline(snapshot.fields.byline());
    let path = detail_path(kind, &canonical);
    let preview = crate::ui::SharePreview {
        url: format!("{}{path}", studio.origin),
        summary: match kind {
            Kind::Article => snapshot.fields.summary.clone(),
            Kind::Short => super::publications::short_excerpt(&snapshot.fields.markdown),
        },
    };
    let detail = |page| {
        Response::from_html(ui::reading(
            title,
            &path,
            page,
            Some(preview),
            ReaderView::default(),
            &site,
        ))
    };
    if kind == Kind::Article {
        let article = crate::ui::article_reading(
            title,
            &snapshot.fields.summary,
            rsx! {
                {authors::links(kind, &canonical, authors.iter().copied())}
                {article_byline(dates)}
            },
            &rendered,
            list_path(kind),
            "返回文章列表",
        );
        let layout = crate::ui::article_layout(
            article,
            &rendered.headings,
            &authors.join("、"),
            public_time(dates),
        );
        return detail(layout);
    }
    detail(rsx! {
        a { class: "tap-link read-back", href: list_path(kind),
            span { aria_hidden: "true", "← " }
            "返回{kind.label()}列表"
        }
        article { class: "panel glass-surface article-reading glass-reading",
            header { class: "article-headline",
                h1 { "{title}" }
                if !snapshot.fields.summary.is_empty() {
                    p { class: "studio-preview-summary", "{snapshot.fields.summary}" }
                }
                div { class: "note-header byline",
                    {authors::links(kind, &canonical, authors.iter().copied())}
                    span {
                        "发布时间 "
                        {public_time(dates)}
                        "（北京时间）"
                    }
                }
            }
            if rendered.html.trim().is_empty() {
                p { class: "studio-muted", "正文为空。" }
            } else {
                div { class: "prose markdown-body article-prose", dangerous_inner_html: rendered.html }
            }
            footer { class: "article-footer",
                a { class: "tap-link reader-button", href: list_path(kind),
                    span { aria_hidden: "true", "←" }
                    "返回{kind.label()}列表"
                }
            }
        }
    })
}

fn reading(title: &str, route: &str, page: Element, site: &SiteSettings) -> Result<Response> {
    reader_document(ReaderView::default(), title, route, page, site)
}

fn reader_document(
    view: ReaderView,
    title: &str,
    route: &str,
    page: Element,
    site: &SiteSettings,
) -> Result<Response> {
    Response::from_html(ui::reading(title, route, page, None, view, site))
}

fn reading_problem(code: u16, message: &str) -> Result<Response> {
    let title = match code {
        404 => "404 · 未找到内容",
        400 => "分页地址无效",
        _ => "暂时无法读取",
    };
    Ok(reading(
        title,
        "",
        rsx! {
            section { class: "panel glass-surface article-reading glass-reading",
                h1 { "{title}" }
                p { "{message}" }
                a { class: "tap-link reader-button", href: ROOT, "返回公开阅读" }
            }
        },
        &SiteSettings::default(),
    )?
    .with_status(code))
}
