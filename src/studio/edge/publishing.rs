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
    quick: Option<bool>,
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
    let short_body = if kind == Kind::Short
        && let Some(header) = &draft
    {
        studio
            .data
            .markdown(kind, id, header)
            .await?
            .map(|source| crate::markdown::render(&source, "").html)
    } else {
        None
    };
    let heading = if kind == Kind::Short {
        "短记发布"
    } else {
        "管理发布"
    };
    let (back_href, back_label) = if kind == Kind::Short {
        (context.list_url(), "返回短记")
    } else if revision.is_some() {
        (context.preview_url(id), "返回预览")
    } else {
        (context.list_url(), "返回列表")
    };
    let endpoint = context.publication_url(id);
    let legacy_endpoint = format!("{}/{id}/legacy-link", kind.list_url());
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
                        ui::PublishAction { label: publish_label.to_owned() }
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
                if kind == Kind::Short {
                    if let Some(body) = short_body {
                        div { class: "prose markdown-body", dangerous_inner_html: body }
                    }
                    if revision.is_some() {
                        a { class: "studio-button", href: context.edit_url(id), "编辑短记" }
                    }
                } else {
                    if state.generation == 0 {
                        div { class: "studio-field",
                            label { r#for: "publication-slug", "公开地址 · {list_path(kind)}" }
                            input { id: "publication-slug", form: "publish-form", name: "slug", required: true,
                                value: draft.as_ref().and_then(|d| d.slug.as_deref()).unwrap_or_default(),
                                maxlength: "64", placeholder: "rainy-day", autocomplete: "off", aria_describedby: "slug-help" }
                            p { id: "slug-help", class: "studio-muted", "用小写英文或数字，可用连字符分隔。撤回后地址仍保留。" }
                        }
                    } else {
                        p { "公开地址 " code { "{canonical}" } }
                        if let Some(slug) = draft.as_ref().and_then(|d| d.slug.as_deref())
                            && Some(slug) != state.slug.as_deref() {
                            p { "发布新版后改为 " code { "{list_path(kind)}{slug}/" } "。旧地址仍可访问。" }
                        }
                    }
                    div { class: "studio-actions",
                        if revision.is_some() {
                            a { class: "studio-button", href: context.edit_url(id), "继续编辑" }
                        }
                        a { class: "studio-button", href: context.list_url(), "返回文章列表" }
                        if live.is_some() {
                            a { class: "studio-button", href: "{canonical}", "查看公开版本" }
                        }
                    }
                    details {
                    summary { class: "studio-back", "登记旧链接" }
                    form { class: "studio-login-form", method: "post", action: "{legacy_endpoint}",
                        input { r#type: "hidden", name: "csrf", value: "{grant.csrf}" }
                        div { class: "studio-field",
                            label { r#for: "legacy-address", "旧链接的末段" }
                            input { id: "legacy-address", name: "alias", required: true, maxlength: "100", placeholder: "Old_Post_2024", aria_describedby: "legacy-address-help" }
                            small { id: "legacy-address-help", class: "studio-muted", "仅填旧链接最后一段，不填完整网址。保留原大小写；已属于其他稿件的地址不会被覆盖。" }
                        }
                        button { class: "studio-button", r#type: "submit", "登记旧链接" }
                    }
                    }
                }
            }
        },
        site::published_icon(studio).await,
    )
}

/// Only a just-committed POST can issue a receipt. Read through the same
/// snapshot and ETag checks as a reader; a concurrent withdrawal or newer
/// release must not make this action look successful.
pub(super) async fn acknowledge(
    studio: &Studio,
    kind: Kind,
    id: &str,
    revision: u64,
    prior: u64,
    mut response: Response,
) -> Result<Response> {
    let generation = prior.checked_add(1).ok_or_else(invalid_object)?;
    if response.status_code() == 200
        && let Some((_, snapshot)) = studio
            .data
            .published_at_generation(kind, id, Some(generation))
            .await?
        && snapshot.revision == revision
    {
        response.headers_mut().set(
            "X-Imaginarium-Published",
            &format!("{}/{id}:{revision}:{generation}", kind.segment()),
        )?;
    }
    Ok(response)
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
            if kind == Kind::Article
                && form.generation == 0
                && !form.slug.as_deref().is_some_and(valid_slug)
            {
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
            if let Err(message) = draft.fields.validate_write(kind) {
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
    let slug = if kind == Kind::Article && matches!(form.action, Action::Publish) {
        if form.generation == 0 {
            form.slug
        } else {
            draft
                .as_ref()
                .and_then(|(draft, _)| draft.fields.slug.clone())
        }
    } else {
        None
    };
    match studio
        .data
        .change_publication(kind, id, form.generation, draft, slug, token_hash)
        .await?
    {
        Transition::Committed if studio.swap && matches!(form.action, Action::Publish) => {
            let response = if kind == Kind::Short && form.quick == Some(true) {
                super::list(studio, grant, context.clone(), &request.url()?).await?
            } else {
                manage(studio, grant, context, id, None).await?
            };
            acknowledge(
                studio,
                kind,
                id,
                form.revision.ok_or_else(invalid_object)?,
                form.generation,
                response,
            )
            .await
        }
        Transition::Committed if kind == Kind::Short && form.quick == Some(true) => {
            redirect(&context.list_url())
        }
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
                try_join!(site::published(studio), publication_window(studio))?;
            publication_xml(
                feed::render(&studio.origin, items, partial, &site),
                "application/rss+xml; charset=utf-8",
            )
        }
        Reader::Sitemap => {
            let (items, partial) = publication_window(studio).await?;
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
            let notes = load_shorts(studio, &shorts, None, &site).await?;
            let page = home(
                &articles,
                &notes,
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
            let page = url
                .query_pairs()
                .find(|(k, _)| k == "page")
                .map_or(Some(1), |(_, value)| value.parse::<usize>().ok());
            let Some(page @ 1..=4000) = page else {
                return reading_problem(400, "分页地址无效。");
            };
            read_numbered(studio, view, Kind::Short, page, Some(selection)).await
        }
        Reader::Detail(kind, key) => read_detail(studio, kind, key).await,
        Reader::Author(kind, id, page) => {
            author_page(studio, kind, id, page, &site::published(studio).await?).await
        }
        Reader::AuthorAvatar(kind, key, id) => authors::avatar(studio, kind, key, id).await,
        Reader::LegacyPost(key) => legacy_redirect(studio, Kind::Article, key).await,
        Reader::LegacyShort(key) => read_detail(studio, Kind::Short, key).await,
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

async fn publication_window(studio: &Studio) -> Result<(Vec<feed::Item>, bool)> {
    // Articles are the only detail URLs indexed in both RSS and the sitemap.
    let kind = Kind::Article;
    let pages = CATALOG_READS;
    let size = CATALOG_BATCH;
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
    let (site, (items, partial)) = try_join!(site::published(studio), publication_window(studio))?;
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
    shorts: &[Note],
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
                            {article_byline(article.dates, article.characters)}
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
                        for note in shorts {
                            div { class: "short-preview", {short_card(note, site)} }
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
                        &entry.title, if index { "" } else { &entry.summary },
                        article_byline(entry.dates, entry.characters), index,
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
            if kind == Kind::Article {
                matches.push(row);
                continue;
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
    if kind == Kind::Article {
        return article_index(
            studio,
            ReaderView::default(),
            matches,
            number,
            false,
            Some(id),
            site,
        )
        .await;
    }
    let Some(name) = name else {
        return reading_problem(404, "此作者没有公开内容。");
    };
    matches.sort_by(|left, right| {
        right
            .dates
            .at
            .cmp(&left.dates.at)
            .then_with(|| right.key.cmp(&left.key))
    });
    shorts_page(
        studio,
        ReaderView::default(),
        matches,
        ShortScope {
            page: number,
            author: Some((id, &name)),
            ..Default::default()
        },
        site,
    )
    .await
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

fn pagination(page: usize, pages: usize, path: impl Fn(usize) -> String) -> Element {
    rsx! {
        if pages > 1 {
            nav { class: "panel-heading", aria_label: "公开列表分页",
                if page > 1 { a { class: "tap-link", href: path(page - 1), "上一页" } }
                span { "第 {page} / {pages} 页" }
                if page < pages { a { class: "tap-link", href: path(page + 1), "下一页" } }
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
    if kind == Kind::Short {
        return shorts_page(
            studio,
            view,
            catalog,
            ShortScope {
                page,
                selection,
                partial,
                ..Default::default()
            },
            &site,
        )
        .await;
    }
    article_index(studio, view, catalog, page, partial, None, &site).await
}

async fn article_index(
    studio: &Studio,
    view: ReaderView,
    mut entries: Vec<PublishedEntry>,
    page: usize,
    partial: bool,
    author: Option<&str>,
    site: &SiteSettings,
) -> Result<Response> {
    let kind = Kind::Article;
    let mut names = std::collections::BTreeSet::<String>::new();
    let mut selected = None;
    // Build the switcher from all visible bylines, not just this page or this author.
    entries.retain(|row| {
        let mut keep = author.is_none();
        for name in listed_authors(row, site) {
            if names.len() <= 24 {
                names.insert(name.to_owned());
            }
            if author.is_some_and(|id| authors::id(name) == id) {
                selected.get_or_insert_with(|| name.to_owned());
                keep = true;
            }
        }
        keep
    });
    if author.is_some() {
        if selected.is_none() {
            return reading_problem(404, "此作者没有公开文章。");
        }
        entries
            .sort_unstable_by(|a, b| b.dates.at.cmp(&a.dates.at).then_with(|| a.key.cmp(&b.key)));
    }
    let total = entries.len();
    let pages = total.div_ceil(ARTICLE_PAGE_SIZE).max(1);
    if page > pages {
        return reading_problem(404, "找不到这一页公开文章。");
    }
    let offset = (page - 1) * ARTICLE_PAGE_SIZE;
    let end = total.min(offset + ARTICLE_PAGE_SIZE);
    let rows = &mut entries[offset..end];
    // Older native gates have no count. Resolve only this page, from the visible
    // snapshots (never a private draft), without writing anything back on a read.
    stream::iter(rows.iter_mut().filter(|row| row.characters.is_none()))
        .for_each_concurrent(4, |row| async move {
            if let Ok(Some((canonical, snapshot))) = studio.data.published(kind, &row.id).await
                && canonical == row.key
            {
                row.characters = Some(snapshot.characters());
                if row.authors.is_none() {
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
        })
        .await;
    let location = |p| {
        author.map_or_else(
            || numbered_path(kind, p),
            |id| authors::list_url(kind, id, p),
        )
    };
    let title = selected
        .as_ref()
        .map_or_else(|| "文章".to_owned(), |name| format!("文章 · {name}"));
    reader_document(
        view,
        &title,
        &location(page),
        rsx! {
            div { class: "reader-columns",
                section { class: "panel glass-surface shorts-stream article-catalog glass-frosted",
                    header { class: "timeline-heading",
                        div { class: "panel-heading",
                            h1 { "文章" }
                            span { class: "item-count",
                                if partial { "已加载 {total} 篇" } else { "共 {total} 篇" }
                            }
                        }
                        if !names.is_empty() && names.len() <= 24 {
                            nav { class: "article-filters byline", aria_label: "按文章作者筛选",
                                "作者"
                                for name in names {
                                    {
                                        let active = selected.as_deref() == Some(name.as_str());
                                        let href = if active { list_path(kind).to_owned() } else { authors::list_url(kind, &authors::id(&name), 1) };
                                        rsx! {
                                            a { class: "tap-link author-chip", href, aria_current: active.then_some("true"),
                                                title: active.then_some("清除作者筛选"), "{name}"
                                                if active { span { aria_hidden: "true", " ×" } }
                                            }
                                        }
                                    }
                                }
                            }
                        } else if let Some(name) = selected {
                            a { class: "tap-link", href: list_path(kind), "{name} · 查看全部文章" }
                        }
                        if partial {
                            p { class: "timeline-intro", "当前仅显示部分公开索引。" }
                        }
                    }
                    if rows.is_empty() { p { class: "empty-notes", "还没有已发布文章。" } }
                    else {
                        {article_cards(rows, true, site)}
                        p { class: "timeline-intro", role: "status",
                            if partial { "已显示第 {offset + 1}–{end} 篇。" }
                            else { "已显示第 {offset + 1}–{end} 篇，共 {total} 篇。" }
                        }
                    }
                    {pagination(page, pages, location)}
                    a { class: "tap-link", href: "/archive/", "按时间归档 →" }
                }
                crate::ui::SiteContext { about_link: true }
            }
        },
        site,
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
    let (site, (entries, next)) = try_join!(site::published(studio), async {
        if kind == Kind::Short {
            studio
                .data
                .published_page(kind, cursor.clone(), SHORT_PAGE_SIZE as u32)
                .await
        } else {
            studio.data.published_list(kind, cursor.clone()).await
        }
    })?;
    // The canonical route alone also represents aliases and paginated results.
    let view = ReaderView::default();
    if kind == Kind::Short {
        return shorts_page(
            studio,
            view,
            entries,
            ShortScope {
                page: 1,
                cursor: cursor.as_deref(),
                next: next.as_deref(),
                partial: true,
                selection: calendar,
                ..Default::default()
            },
            &site,
        )
        .await;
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

#[derive(Default)]
struct ShortScope<'a> {
    page: usize,
    author: Option<(&'a str, &'a str)>,
    selection: Option<Calendar>,
    cursor: Option<&'a str>,
    next: Option<&'a str>,
    partial: bool,
}

async fn shorts_page(
    studio: &Studio,
    view: ReaderView,
    mut rows: Vec<PublishedEntry>,
    scope: ShortScope<'_>,
    site: &SiteSettings,
) -> Result<Response> {
    use crate::notes::{CalendarIndex, SHORTS_URL, calendar_url, month_start};
    let ShortScope {
        page,
        author,
        cursor,
        next,
        partial,
        selection,
    } = scope;
    let today = ui::beijing_time(super::now_millis() as i64)
        .ok_or_else(invalid_object)?
        .date_naive();
    let mut dates = CalendarIndex::new();
    let mut names = std::collections::BTreeSet::new();
    for (index, row) in rows.iter().enumerate() {
        let day = publication_day(row).ok_or_else(invalid_object)?;
        let entry = dates.entry(day).or_insert((0, index / SHORT_PAGE_SIZE + 1));
        entry.0 += 1;
        if author.is_none() && names.len() <= 24 {
            names.extend(listed_authors(row, site).into_iter().map(str::to_owned));
        }
    }
    let query = cursor_query(cursor);
    let base = author.map_or_else(
        || format!("{SHORTS_URL}{query}"),
        |(id, _)| authors::list_url(Kind::Short, id, 1),
    );
    let mut heading = author.map_or_else(|| "短记".to_owned(), |(_, name)| format!("{name}的短记"));
    let mut month = month_start(today);
    let mut calendar_path = None;
    if let Some(selection) = selection {
        let date = match selection {
            Calendar::Day(date) | Calendar::Month(date) => date,
            Calendar::Latest => dates.keys().next_back().copied().unwrap_or(today),
        };
        let daily = matches!(selection, Calendar::Day(_));
        month = month_start(date);
        calendar_path = Some(calendar_url(date, daily));
        heading = date
            .format(if daily {
                "%Y 年 %-m 月 %-d 日"
            } else {
                "%Y 年 %-m 月"
            })
            .to_string();
        rows.retain(|entry| {
            publication_day(entry).is_some_and(|day| {
                if daily {
                    day == date
                } else {
                    month_start(day) == month
                }
            })
        });
    }
    let location = |number| {
        if let Some((id, _)) = author {
            authors::list_url(Kind::Short, id, number)
        } else if let Some(path) = &calendar_path {
            if number == 1 {
                path.clone()
            } else {
                format!("{path}?page={number}")
            }
        } else {
            numbered_path(Kind::Short, number)
        }
    };
    let total = rows.len();
    let pages = total.div_ceil(SHORT_PAGE_SIZE).max(1);
    if page > pages {
        return reading_problem(404, "找不到这一页公开短记。");
    }
    let offset = (page - 1) * SHORT_PAGE_SIZE;
    let notes = load_shorts(studio, &rows[offset..], author.map(|(_, name)| name), site).await?;
    let route = location(page);
    let controls = if cursor.is_some() {
        pager(&route, false, next)
    } else {
        pagination(page, pages, location)
    };
    reader_document(
        view,
        &heading,
        &route,
        rsx! {
            div { class: "reader-columns shorts-layout",
                section { class: "panel glass-surface shorts-stream glass-frosted",
                    header { class: "timeline-heading",
                        div { class: "panel-heading",
                            h1 { "{heading}" }
                            span { class: "item-count",
                                if partial { "已收录 {total} 条" } else { "共 {total} 条" }
                            }
                        }
                        if author.is_some() || selection.is_some() {
                            a { class: "tap-link", href: SHORTS_URL, "查看全部短记" }
                        } else if (2..=24).contains(&names.len()) {
                            nav { class: "short-filters byline", aria_label: "按短记作者筛选",
                                "来自于"
                                for name in names {
                                    a { class: "tap-link author-chip", href: authors::list_url(Kind::Short, &authors::id(&name), 1), "{name}" }
                                }
                            }
                        }
                        if partial { p { class: "timeline-intro", "当前仅显示部分公开索引。" } }
                    }
                    if notes.is_empty() {
                        p { class: "empty-notes", "这里还没有公开短记。" }
                    } else { {short_timeline(&notes, site)} }
                    {controls}
                }
                crate::shorts_ui::CalendarPanel { today, month, dates, base, query, partial }
            }
        },
        site,
    )
}

struct Note {
    key: String,
    dates: PublishedDates,
    authors: Vec<String>,
    html: String,
}

fn published_note(
    studio: &Studio,
    key: String,
    snapshot: super::publications::Snapshot,
) -> Result<Note> {
    let dates = snapshot.dates(Kind::Short)?;
    let body = media::reader_markdown(
        studio,
        Kind::Short,
        &key,
        &snapshot.fields.markdown,
        &snapshot.images,
    )
    .map_err(|_| invalid_object())?;
    let authors = snapshot
        .fields
        .byline()
        .into_iter()
        .map(str::to_owned)
        .collect();
    Ok(Note {
        key,
        dates,
        authors,
        html: body.html,
    })
}

async fn load_shorts(
    studio: &Studio,
    rows: &[PublishedEntry],
    filter: Option<&str>,
    site: &SiteSettings,
) -> Result<Vec<Note>> {
    // Never use the excerpt as Markdown. Verify each visible gate, revision and
    // image grant, and fetch no more than a single page even on a calendar URL.
    let mut snapshots = stream::iter(rows.iter().take(SHORT_PAGE_SIZE))
        .map(|entry| studio.data.published(Kind::Short, &entry.id))
        .buffered(SHORT_PAGE_SIZE);
    let mut notes = Vec::new();
    while let Some(found) = snapshots.try_next().await? {
        if let Some((key, snapshot)) = found {
            if let Some(name) = filter
                && !site.byline(snapshot.fields.byline()).contains(&name)
            {
                continue;
            }
            notes.push(published_note(studio, key, snapshot)?);
        }
    }
    Ok(notes)
}

fn short_timeline(notes: &[Note], site: &SiteSettings) -> Element {
    rsx! {
        div { class: "note-feed",
            for group in notes.chunk_by(|a,b| note_date(a) == note_date(b)) {
                div { class: "note-group", id: "shorts-day-{note_date(&group[0])}",
                    for note in group { {short_card(note, site)} }
                }
            }
        }
    }
}

fn note_date(note: &Note) -> NaiveDate {
    ui::beijing_time(note.dates.at)
        .expect("validated publication time")
        .date_naive()
}

fn short_card(note: &Note, site: &SiteSettings) -> Element {
    let names = site.byline(note.authors.iter().map(String::as_str).collect());
    rsx! {
        article { class: "note-card", id: "note-{note.key}",
            span { id: "note:{note.key}", aria_hidden: "true" }
            header { class: "note-header byline",
                {authors::links(Kind::Short, &note.key, names)}
                if let Some(at) = ui::beijing_time(note.dates.at) {
                    time { datetime: at.to_rfc3339(), title: "北京时间", {at.format("%Y-%m-%d %H:%M").to_string()} }
                }
            }
            div { class: "prose markdown-body note-body", dangerous_inner_html: note.html.as_str() }
        }
    }
}

fn public_time(dates: PublishedDates) -> Element {
    if let Some(day) = dates.article_day {
        return rsx! { time { datetime: "{day}", "{day}" } };
    }
    rsx! { SavedTime { at: dates.at } }
}

fn count_label(n: usize) -> String {
    let digits = n.to_string();
    let mut label = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            label.push(',');
        }
        label.push(c);
    }
    format!("{label} 字")
}

fn article_byline(dates: PublishedDates, count: Option<usize>) -> Element {
    rsx! {
        div { class: "byline",
            {public_time(dates)}
            if let Some(n) = count {
                span { "全文 " {count_label(n)} }
            }
            if let Some(updated) = dates.updated.filter(|d| Some(*d) != dates.article_day) {
                span { "更新于 " time { datetime: "{updated}", "{updated}" } }
            }
        }
    }
}

async fn read_detail(studio: &Studio, kind: Kind, id: &str) -> Result<Response> {
    let (site, published) = try_join!(site::published(studio), studio.data.published(kind, id))?;
    let Some((canonical, snapshot)) = published else {
        return reading_problem(404, "此内容当前不可见。");
    };
    if kind == Kind::Short {
        // An internal publication ID is only a key for media and avatar grants.
        if valid_id(&canonical) {
            return permanent_redirect(crate::notes::SHORTS_URL);
        }
        // Previously shared slugs and aliases remain readable, without
        // minting a new permalink or requiring the shell to follow redirects.
        let note = published_note(studio, canonical, snapshot)?;
        return reading(
            "短记",
            crate::notes::SHORTS_URL,
            rsx! {
                div { class: "reader-columns",
                    section { class: "panel glass-surface shorts-stream glass-frosted",
                        header { class: "panel-heading",
                            h1 { "短记" }
                            a { class: "tap-link", href: crate::notes::SHORTS_URL, "查看全部短记" }
                        }
                        {short_timeline(&[note], &site)}
                    }
                    crate::ui::SiteContext { about_link: true }
                }
            },
            &site,
        );
    }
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
        summary: snapshot.fields.summary.clone(),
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
    let count = snapshot.characters();
    let article = crate::ui::article_reading(
        title,
        &snapshot.fields.summary,
        rsx! {
            {authors::links(kind, &canonical, authors.iter().copied())}
            {article_byline(dates, Some(count))}
            div { class: "article-tools byline",
                button { r#type: "button", class: "tap-link reader-button", id: "article-copy", hidden: true, "复制链接" }
                span { id: "article-copy-result", role: "status" }
            }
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
        &count_label(count),
    );
    detail(layout)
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
