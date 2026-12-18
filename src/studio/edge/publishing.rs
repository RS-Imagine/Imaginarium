use chrono::NaiveDate;
use dioxus::prelude::*;
use futures_util::{StreamExt, TryStreamExt, stream, try_join};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    future::poll_fn,
    pin::pin,
};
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
    publications::{PublishedEntry, Transition, WarmShort},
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
    let legacy_endpoint = format!("{}/{id}/legacy-link", kind.draft_base());
    let canonical = detail_path(kind, state.slug.as_deref().unwrap_or(id));
    screen(
        studio,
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
                    p { class: "studio-muted",
                        id: (live.is_none() && state.generation > 0).then_some("studio-withdraw-confirmation"),
                        "{status}"
                    }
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
        site::published_brand(studio).await,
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
            let images = match media::validate_public_images(studio, &draft.fields.markdown)? {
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
                super::list(studio, grant, context.clone(), &request.url()?, true).await?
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
        Transition::Image(reason) => manage(studio, grant, context, id, Some((422, reason))).await,
        Transition::Revoked => unauthorized(false),
    }
}

pub(super) async fn read(studio: &Studio, url: &Url, request: &Request) -> Result<Response> {
    // Same-document requests need fresh content and metadata, never a second dock.
    let swap = request.headers().get("x-imaginarium-view")?.as_deref() == Some("main");
    // WebKit downloads a fetch preload twice (webkit.org/b/236009).
    // This hint is strictly optional; the same module starts in all engines.
    let preload_wasm = !swap
        && request.headers().get("user-agent")?.is_some_and(|ua| {
            !ua.contains("AppleWebKit/") || ua.contains("Chrome/") || ua.contains("Chromium/")
        });
    let view = ReaderView {
        theme: studio.theme,
        preload_wasm,
        list_marker: crate::ui::list_marker_for(url.path(), url.query()),
        swap,
    };
    let mut response = match read_page(studio, url, request, view).await {
        Ok(response) => response,
        Err(_) => reading_problem(503, "暂时无法读取发布内容，请稍后重试。")?,
    };
    if response
        .headers()
        .get("content-type")?
        .is_some_and(|v| v.starts_with("text/html"))
    {
        response
            .headers_mut()
            .append("vary", "X-Imaginarium-View")?;
    }
    Ok(response)
}

async fn read_page(
    studio: &Studio,
    url: &Url,
    request: &Request,
    view: ReaderView,
) -> Result<Response> {
    // On data-heavy pages, poll settings alongside the first R2 request
    // instead of serialising both. A missing page needs only its branding.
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
            search(studio, url, pane, view).await
        }
        Reader::Archive => archive(studio, view).await,
        Reader::Home => {
            // Find the featured entries by original date, not draft insertion order.
            // No author filter here: start loading the visible notes as soon
            // as their index arrives, independently of site settings.
            let ((articles, _), site, (notes, short_count)) = try_join!(
                async {
                    let (mut articles, more) = catalog(studio, Kind::Article).await?;
                    let end = articles.len().min(HOME_ARTICLES);
                    resolve_article_words(studio, &mut articles[..end], 3).await;
                    Ok::<_, worker::Error>((articles, more))
                },
                site::published(studio),
                async {
                    let (shorts, _) = catalog(studio, Kind::Short).await?;
                    let notes = load_shorts(studio, &shorts, None, Vec::new()).await?;
                    studio.data.remember_first_shorts(&shorts, SHORT_PAGE_SIZE);
                    Ok::<_, worker::Error>((notes, shorts.len()))
                }
            )?;
            let page = home(
                &articles,
                &notes,
                (articles.len() > ARTICLE_PAGE_SIZE).then(|| numbered_path(Kind::Article, 2)),
                (short_count > SHORT_PAGE_SIZE).then(|| numbered_path(Kind::Short, 2)),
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
                        article { class: "panel glass-surface article-reading about-reading glass-reading",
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
        Reader::List(kind) if has_cursor(url) => read_list(studio, url, view, kind, None).await,
        Reader::List(kind) => read_numbered(studio, url, view, kind, 1, None, None).await,
        Reader::Numbered(kind, page) => {
            read_numbered(studio, url, view, kind, page, None, None).await
        }
        Reader::Calendar(selection) => {
            // Calendar arrows and direct links share the same Beijing boundary.
            // A different month starts on page one; keep only the author filter.
            let today = beijing_today()?;
            if matches!(selection, Calendar::Month(date) | Calendar::Day(date) if date > today) {
                let month = crate::notes::month_start(today);
                if !view.swap {
                    let filter = author_query(author_ids(url));
                    return redirect(&(crate::notes::calendar_url(month, false) + &filter));
                }
                // Same-document requests reject redirects.
                let current = Some(Calendar::Month(month));
                return read_numbered(studio, url, view, Kind::Short, 1, current, None).await;
            }
            if has_cursor(url) {
                return read_list(studio, url, view, Kind::Short, Some(selection)).await;
            }
            let page = url
                .query_pairs()
                .find(|(k, _)| k == "page")
                .map_or(Some(1), |(_, value)| value.parse::<usize>().ok());
            let Some(page @ 1..=4000) = page else {
                return reading_problem(400, "分页地址无效。");
            };
            read_numbered(studio, url, view, Kind::Short, page, Some(selection), None).await
        }
        Reader::Detail(kind, key) => read_detail(studio, view, kind, key).await,
        Reader::Author(kind, id, page) => {
            read_numbered(studio, url, view, kind, page, None, Some(id)).await
        }
        Reader::AuthorAvatar(kind, key, id) => authors::avatar(studio, kind, key, id).await,
        Reader::LegacyPost(Some(key)) if view.swap => {
            read_detail(studio, view, Kind::Article, key).await
        }
        Reader::LegacyPost(key) => legacy_redirect(studio, url, key, view).await,
        Reader::LegacyShort(key) => read_detail(studio, view, Kind::Short, key).await,
        Reader::Missing | Reader::PublishedImage(..) => read_not_found(studio, view).await,
    }
}

async fn legacy_redirect(
    studio: &Studio,
    url: &Url,
    key: Option<&str>,
    view: ReaderView,
) -> Result<Response> {
    let kind = Kind::Article;
    let location = if let Some(key) = key {
        let Some((canonical, _)) = studio.data.published(kind, key).await? else {
            return read_not_found(studio, view).await;
        };
        detail_path(kind, &canonical)
    } else {
        list_path(kind).to_owned() + &author_query(author_ids(url))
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

async fn search(studio: &Studio, url: &Url, pane: bool, view: ReaderView) -> Result<Response> {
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
                crate::ui::SiteContext { about_link: true }
            }
        };
        reader_document(view, "搜索", "/search/", page, &site)?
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

/// Both viewport layouts render a single, linked cover. The author is its
/// sibling: keyboard focus, text selection and author links remain independent.
fn photo_nook(
    src: &str,
    href: &str,
    heading: &str,
    kind: Kind,
    credit: Element,
    hero: bool,
) -> Element {
    use crate::ui::{Glyph, OutlineIcon};
    let icon = if kind == Kind::Article {
        Glyph::Article
    } else {
        Glyph::Notes
    };
    let class = if hero {
        "nook-frame nook-hero"
    } else {
        "nook-frame"
    };
    let loading = if hero { "eager" } else { "lazy" };
    rsx! {
        div { class,
            a { class: "nook-photo", href: "{href}", aria_label: "{heading}",
                span { class: "nook-cut",
                    img { src: "{src}", loading, decoding: "async", alt: "" }
                    span { class: "nook-tag", OutlineIcon { icon } {kind.label()} }
                    span { class: "nook-caption", "{heading}" }
                }
            }
            {credit}
        }
    }
}

fn credit_date(dates: PublishedDates) -> String {
    if let Some(day) = dates.article_day {
        return day.to_string();
    }
    ui::beijing_time(dates.at)
        .map(|at| at.format("%m-%d %H:%M").to_string())
        .unwrap_or_default()
}

fn featured_article(
    article: &PublishedEntry,
    site: &SiteSettings,
    avatars: &mut authors::Avatars,
) -> Element {
    let path = detail_path(Kind::Article, &article.key);
    let names = listed_authors(article, site);
    let credit = avatars.credit(
        Kind::Article,
        &article.key,
        &names,
        &credit_date(article.dates),
    );
    let heading = rsx! {
        h2 { id: "writing-title", class: "feature-title",
            a { href: "{path}", "{article.title}" }
        }
        if !article.summary.is_empty() { p { class: "feature-summary", "{article.summary}" } }
        {article_byline(article.dates, article.words, false)}
    };
    if let Some(file) = &article.cover {
        return rsx! {
            {photo_nook(&format!("{path}media/{file}"), &path, "阅读全文 →", Kind::Article, credit, true)}
            div { class: "feature-description", {heading} }
        };
    }
    rsx! {
        div { class: "nook-frame nook-text",
            div { class: "nook-cut",
                {heading}
                a { class: "tap-link feature-read", href: "{path}",
                    "阅读全文" span { aria_hidden: "true", "→" }
                }
            }
            {credit}
        }
    }
}

fn featured_note(
    note: &Note,
    source: &str,
    body: &str,
    site: &SiteSettings,
    avatars: &mut authors::Avatars,
) -> Element {
    let names = site.byline(note.authors.iter().map(String::as_str).collect());
    let credit = avatars.credit(Kind::Short, &note.key, &names, &credit_date(note.dates));
    let path = format!("/shorts/#note-{}", note.key);
    rsx! {
        article { class: "nook-highlight note-card", id: "note-{note.key}",
            span { id: "note:{note.key}", aria_hidden: "true" }
            {photo_nook(source, &path, "查看短记 →", Kind::Short, credit, true)}
            if !body.trim().is_empty() {
                div { class: "prose markdown-body note-body", dangerous_inner_html: body }
            }
        }
    }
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
    let mut avatars = authors::Avatars::default();
    // Promote only a real published picture. Never fetch extra posts, invent
    // artwork for prose or turn a short note into a separate detail page.
    let article_photo = articles
        .first()
        .is_some_and(|article| article.cover.is_some());
    let highlight = if article_photo || shorts.len() < 2 {
        None
    } else {
        shorts
            .iter()
            .find_map(|note| note.lead().map(|photo| (note, photo)))
    };
    let mut writers = BTreeSet::new();
    let faces: Vec<_> = articles
        .iter()
        .take(HOME_ARTICLES)
        .flat_map(|entry| {
            listed_authors(entry, site)
                .into_iter()
                .map(move |name| (&entry.key, name))
        })
        .filter(|(_, name)| writers.insert(*name))
        .take(6)
        .collect();
    let compact = article_photo && faces.len() > 1;
    rsx! {
        div { class: "home",
            header { class: "page-heading home-heading",
                if !site.subtitle.is_empty() { p { class: "reader-kicker", "{site.subtitle}" } }
                h1 { if site.headline.is_empty() { "{site.title}" } else { "{site.headline}" } }
            }
            div { class: "reader-columns home-columns",
                div { class: "reader-stack home-writing",
                    if faces.len() > 1 {
                        div { class: "nook-index",
                            nav { class: "nook-writers", aria_label: "近期文章作者",
                                for (key, name) in faces {
                                    {avatars.links(Kind::Article, key, [name])}
                                }
                            }
                            if compact { a { class: "tap-link", href: ARTICLES_URL, "全部文章 →" } }
                        }
                    }
                    if let Some((note,photo)) = highlight { {featured_note(note,photo.src,photo.rest,site,&mut avatars)} }
                    section { class: "panel glass-surface feature-panel glass-lifted glass-glint-track", aria_labelledby: "writing-title",
                        if !compact {
                            div { class: "panel-heading",
                                p { class: "section-label feature-kicker", OutlineIcon { icon: Glyph::Article } "文章" }
                                a { class: "tap-link", href: ARTICLES_URL, "全部文章 →" }
                            }
                        }
                        if let Some(article) = articles.first() {
                            {featured_article(article, site, &mut avatars)}
                        } else { {ui::home_empty(Kind::Article,article_next.as_deref())} }
                    }
                    if articles.len() > 1 {
                        section { class: "panel glass-surface more-articles",
                            h2 { "更多文章" }
                            {article_cards(&articles[1..articles.len().min(HOME_ARTICLES)],false,site,&mut avatars)}
                        }
                    }
                }
                aside { class: "home-intro glass-surface glass-glint-track", aria_label: "站点简介",
                    h2 { "{ABOUT_TITLE}" }
                    p { class: "page-summary", "{site.description}" }
                    AboutEntry { shortcuts: true }
                }
                aside { class: "reader-context reader-stack home-context",
                    section { class: "panel glass-surface home-short",
                        div { class: "panel-heading",
                            h2 { "短记" }
                            a { class: "tap-link", href: SHORTS_URL, "全部短记 →" }
                        }
                        if shorts.is_empty() { {ui::home_empty(Kind::Short,short_next.as_deref())} }
                        for note in shorts {
                            if !highlight.is_some_and(|(lead,_)| lead.key == note.key) {
                                div { class: "short-preview", {short_card(note, site, &mut avatars, NoteSlot::Preview)} }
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

fn article_cards(
    entries: &[PublishedEntry],
    index: bool,
    site: &SiteSettings,
    avatars: &mut authors::Avatars,
) -> Element {
    rsx! {
        ul { class: "article-list", role: "list",
            for entry in entries {
                li { key: "{entry.key}",
                    if let Some(file) = &entry.cover {
                        {photo_nook(
                            &format!("{}media/{file}",detail_path(Kind::Article,&entry.key)),
                            &detail_path(Kind::Article,&entry.key),
                            "阅读全文 →",Kind::Article,
                            avatars.credit(Kind::Article,&entry.key,&listed_authors(entry,site),&credit_date(entry.dates)),false
                        )}
                    }
                    {crate::ui::article_card_link(
                        &detail_path(Kind::Article, &entry.key),
                        &entry.title, if index { "" } else { &entry.summary },
                        article_byline(entry.dates, entry.words, entry.cover.is_none()), index,
                    )}
                    if entry.cover.is_none() { {avatars.links(Kind::Article, &entry.key, listed_authors(entry, site))} }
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

fn author_ids(url: &Url) -> BTreeSet<String> {
    url.query_pairs()
        .filter(|(key, id)| key == "author" && valid_id(id))
        .map(|(_, id)| id.into_owned())
        .collect()
}

fn author_query(ids: BTreeSet<String>) -> String {
    if ids.is_empty() {
        return String::new();
    }
    format!(
        "?author={}",
        ids.into_iter().collect::<Vec<_>>().join("&author=")
    )
}

// The filter uses only bylines from visible publication gates, never Studio's
// private roster. Keep the full set of choices across page, author and date changes.
#[derive(Default)]
struct AuthorFilter {
    choices: BTreeMap<String, String>,
    selected: BTreeSet<String>,
}

impl AuthorFilter {
    fn new(rows: &[PublishedEntry], site: &SiteSettings, requested: BTreeSet<String>) -> Self {
        let mut choices = BTreeMap::new();
        let mut selected = BTreeSet::new();
        for name in rows.iter().flat_map(|row| listed_authors(row, site)) {
            if !choices.contains_key(name) {
                let id = authors::id(name);
                if requested.contains(&id) {
                    selected.insert(id.clone());
                }
                choices.insert(name.to_owned(), id);
            }
        }
        Self { choices, selected }
    }

    fn matches(&self, names: Vec<&str>) -> bool {
        self.selected.is_empty()
            || names.into_iter().any(|name| {
                self.choices
                    .get(name)
                    .is_some_and(|id| self.selected.contains(id))
            })
    }

    fn query(&self, toggle: Option<&str>) -> String {
        let mut ids = self.selected.clone();
        if let Some(id) = toggle
            && !ids.remove(id)
        {
            ids.insert(id.to_owned());
        }
        author_query(ids)
    }

    fn controls(&self, kind: Kind, path: &str) -> Element {
        // Avoid generating a chip for every row on unusually large archives.
        // Even there an active author can still be deselected via their chip.
        let choices = self
            .choices
            .iter()
            .enumerate()
            .filter(|(i, (_, id))| *i < 64 || self.selected.contains(*id))
            .map(|(_, pair)| pair);
        let class = if kind == Kind::Article {
            "article-filters"
        } else {
            "short-filters"
        };
        rsx! {
            if !self.choices.is_empty() {
                nav { class: "{class} byline", aria_label: "按{kind.label()}作者筛选",
                    span { "来自于" }
                    for (name, id) in choices {
                        a { class: "tap-link author-chip", role: "button", "data-im-author": "{id}",
                            aria_pressed: self.selected.contains(id).to_string(),
                            href: format!("{path}{}", self.query(Some(id))),
                            span { aria_hidden: "true", {name.chars().next().unwrap_or_default().to_string()} }
                            "{name}"
                        }
                    }
                }
            }
        }
    }
}

const HOME_ARTICLES: usize = 5;
const ARTICLE_PAGE_SIZE: usize = 10;
const SHORT_PAGE_SIZE: usize = 3;
const CATALOG_BATCH: u32 = 128;
const CATALOG_READS: usize = 8;

async fn catalog(studio: &Studio, kind: Kind) -> Result<(Vec<PublishedEntry>, bool)> {
    catalog_window(studio, kind, CATALOG_BATCH).await
}

async fn catalog_window(
    studio: &Studio,
    kind: Kind,
    batch: u32,
) -> Result<(Vec<PublishedEntry>, bool)> {
    let mut all = Vec::new();
    let mut cursor = None;
    for _ in 0..CATALOG_READS {
        let (rows, next) = studio
            .data
            .published_page(kind, cursor.take(), batch)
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
    url: &Url,
    view: ReaderView,
    kind: Kind,
    page: usize,
    selection: Option<Calendar>,
    archive: Option<&str>,
) -> Result<Response> {
    let mut selected = author_ids(url);
    if let Some(id) = archive {
        selected.insert(id.to_owned());
    }
    let filtering = !selected.is_empty();
    let batch = if filtering { 200 } else { CATALOG_BATCH };
    let first_shorts =
        kind == Kind::Short && page == 1 && selection.is_none() && archive.is_none() && !filtering;
    let mut warm = studio.data.warm_first_shorts(first_shorts);
    let mut index = pin!(catalog_window(studio, kind, batch));
    // The speculative reads do not hold the index response open or delay a
    // different first page. Continue only reads chosen by the fresh LIST.
    let (site, (mut rows, partial)) = try_join!(
        site::published(studio),
        poll_fn(|cx| {
            for candidate in &mut warm {
                candidate.advance(cx);
            }
            index.as_mut().poll(cx)
        })
    )?;
    if filtering && partial {
        return reading_problem(503, "公开内容超出当前作者筛选范围，需先建立完整作者索引。");
    }
    // Older gates need a snapshot read to identify the byline. Keep the
    // previous bound and never guess the author from the site default.
    let legacy = rows.iter().filter(|r| r.authors.is_none()).count();
    if legacy > 8 && filtering {
        return reading_problem(503, "旧文章的作者索引尚未补齐，暂时不能按作者筛选。");
    }
    if filtering && legacy != 0 {
        stream::iter(rows.iter_mut().filter(|r| r.authors.is_none()))
            .map(Ok)
            .try_for_each_concurrent(4, |row| async move {
                if let Some((canonical, snapshot)) = studio.data.published_listed(kind, row).await?
                    && canonical == row.key
                {
                    row.words = Some(snapshot.words());
                    row.authors = Some(
                        snapshot
                            .fields
                            .byline()
                            .into_iter()
                            .map(str::to_owned)
                            .collect(),
                    );
                }
                Ok::<_, worker::Error>(())
            })
            .await?;
    }
    let filter = AuthorFilter::new(&rows, &site, selected);
    if archive.is_some_and(|id| !filter.selected.contains(id)) {
        return reader_not_found(view, Some(&site));
    }
    if !filter.selected.is_empty() {
        rows.retain(|row| filter.matches(listed_authors(row, &site)));
    }
    if kind == Kind::Short {
        return shorts_page(
            studio,
            view,
            rows,
            ShortScope {
                page,
                selection,
                partial,
                filter,
                warm,
                remember_first_short: first_shorts,
                ..Default::default()
            },
            &site,
        )
        .await;
    }
    article_index(studio, view, rows, page, partial, filter, &site).await
}

// Resolve just the visible cards. Never read drafts, rewrite old gates
// or show an obsolete character count when a legacy lookup is unavailable.
async fn resolve_article_words(studio: &Studio, rows: &mut [PublishedEntry], concurrency: usize) {
    stream::iter(rows.iter_mut().filter(|row| row.words.is_none()))
        .for_each_concurrent(concurrency, |row| async move {
            let _ = studio.data.fill_article_words(row).await;
        })
        .await;
}

async fn article_index(
    studio: &Studio,
    view: ReaderView,
    mut entries: Vec<PublishedEntry>,
    page: usize,
    partial: bool,
    filter: AuthorFilter,
    site: &SiteSettings,
) -> Result<Response> {
    let kind = Kind::Article;
    let total = entries.len();
    let pages = total.div_ceil(ARTICLE_PAGE_SIZE).max(1);
    if page > pages {
        return reader_not_found(view, Some(site));
    }
    let offset = (page - 1) * ARTICLE_PAGE_SIZE;
    let end = total.min(offset + ARTICLE_PAGE_SIZE);
    let rows = &mut entries[offset..end];
    resolve_article_words(studio, rows, 4).await;
    let query = filter.query(None);
    let location = |p| numbered_path(kind, p) + &query;
    reader_document(
        view,
        "文章",
        &location(page),
        rsx! {
            div { class: "reader-columns",
                section { class: "panel glass-surface shorts-stream article-catalog",
                    header { class: "timeline-heading",
                        div { class: "panel-heading",
                            h1 { "文章" }
                            span { class: "item-count",
                                if partial { "已加载 {total} 篇" } else { "共 {total} 篇" }
                            }
                        }
                        {filter.controls(kind, list_path(kind))}
                        if partial {
                            p { class: "timeline-intro", "当前仅显示部分公开索引。" }
                        }
                    }
                    if rows.is_empty() { p { class: "empty-notes", "还没有已发布文章。" } }
                    else {
                        {article_cards(rows, true, site, &mut authors::Avatars::default())}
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
    view: ReaderView,
    kind: Kind,
    calendar: Option<Calendar>,
) -> Result<Response> {
    if url.query_pairs().any(|(k, _)| k == "author") {
        return reading_problem(400, "分页链接已过期，请重新选择作者。");
    }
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
            let (mut rows, next) = studio.data.published_list(kind, cursor.clone()).await?;
            resolve_article_words(studio, &mut rows, 4).await;
            Ok((rows, next))
        }
    })?;
    let filter = AuthorFilter::new(&entries, &site, BTreeSet::new());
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
                filter,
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
                section { class: "panel glass-surface shorts-stream",
                    header { class: "timeline-heading",
                        h1 { "{kind.label()}" }
                        {filter.controls(kind, location)}
                        a { class: "tap-link", href: "/archive/", "按月份浏览归档 →" }
                    }
                    if entries.is_empty() {
                        p { class: "empty-notes",
                            if next.is_some() { "此页没有公开内容，可继续浏览下一页。" }
                            else { "本页没有已发布文章。" }
                        }
                    } else { {article_cards(&entries,true,&site,&mut authors::Avatars::default())} }
                    {pager(location,first,next.as_deref())}
                }
                crate::ui::SiteContext { about_link: true }
            }
        },
        &site,
    )
}

fn beijing_today() -> Result<NaiveDate> {
    ui::beijing_time(super::now_millis() as i64)
        .map(|at| at.date_naive())
        .ok_or_else(invalid_object)
}

fn publication_day(entry: &PublishedEntry) -> Option<NaiveDate> {
    ui::beijing_time(entry.dates.at).map(|at| at.date_naive())
}

#[derive(Default)]
struct ShortScope<'a> {
    page: usize,
    filter: AuthorFilter,
    selection: Option<Calendar>,
    cursor: Option<&'a str>,
    next: Option<&'a str>,
    partial: bool,
    warm: Vec<WarmShort<'a>>,
    remember_first_short: bool,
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
        filter,
        cursor,
        next,
        partial,
        selection,
        warm,
        remember_first_short,
    } = scope;
    let today = beijing_today()?;
    let mut dates = CalendarIndex::new();
    for (index, row) in rows.iter().enumerate() {
        let day = publication_day(row).ok_or_else(invalid_object)?;
        let entry = dates.entry(day).or_insert((0, index / SHORT_PAGE_SIZE + 1));
        entry.0 += 1;
    }
    let query = if cursor.is_some() {
        cursor_query(cursor)
    } else {
        filter.query(None)
    };
    let mut heading = "短记".to_owned();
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
        if let Some(path) = &calendar_path {
            if number == 1 {
                format!("{path}{query}")
            } else {
                let joint = if query.is_empty() { '?' } else { '&' };
                format!("{path}{query}{joint}page={number}")
            }
        } else {
            numbered_path(Kind::Short, number) + &query
        }
    };
    let total = rows.len();
    let pages = total.div_ceil(SHORT_PAGE_SIZE).max(1);
    if page > pages {
        return reader_not_found(view, Some(site));
    }
    let offset = (page - 1) * SHORT_PAGE_SIZE;
    let notes = load_shorts(studio, &rows[offset..], Some((&filter, site)), warm).await?;
    if remember_first_short {
        studio.data.remember_first_shorts(&rows, SHORT_PAGE_SIZE);
    }
    let route = location(page);
    let controls = if cursor.is_some() {
        pager(calendar_path.as_deref().unwrap_or(SHORTS_URL), false, next)
    } else {
        pagination(page, pages, location)
    };
    reader_document(
        view,
        &heading,
        &route,
        rsx! {
            div { class: "reader-columns shorts-layout",
                section { class: "panel glass-surface shorts-stream",
                    header { class: "timeline-heading",
                        div { class: "panel-heading",
                            h1 { "{heading}" }
                            span { class: "item-count",
                                if partial { "已收录 {total} 条" } else { "共 {total} 条" }
                            }
                        }
                        {filter.controls(Kind::Short, calendar_path.as_deref().unwrap_or(SHORTS_URL))}
                        if selection.is_some() {
                            a { class: "tap-link", href: format!("{SHORTS_URL}{query}"), "所有日期" }
                        }
                        if partial { p { class: "timeline-intro", "当前仅显示部分公开索引。" } }
                    }
                    if notes.is_empty() {
                        p { class: "empty-notes", "这里还没有公开短记。" }
                    } else { {short_timeline(&notes, site)} }
                    {controls}
                }
                crate::shorts_ui::CalendarPanel { today, month, dates, query, partial }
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

#[derive(Clone, Copy)]
struct LeadPhoto<'a> {
    src: &'a str,
    image: &'a str,
    rest: &'a str,
}

// Accept only a complete, stand-alone image from the existing *public*
// Markdown renderer. Never pull a linked image, inline illustration or an
// arbitrary external URL out of its context. All other HTML stays verbatim.
fn leading_photo<'a>(html: &'a str, kind: Kind, key: &str) -> Option<LeadPhoto<'a>> {
    let (image, rest) = html.strip_prefix("<p>")?.split_once("</p>")?;
    let attrs = image.strip_prefix("<img src=\"")?.strip_suffix('>')?;
    if attrs.contains(['<', '>']) {
        return None;
    }
    let (src, _) = attrs.split_once('"')?;
    let path = format!("{}media/", detail_path(kind, key));
    crate::studio_identifiers::MediaRef::parse(src.strip_prefix(&path)?)?;
    Some(LeadPhoto { src, image, rest })
}

impl Note {
    fn lead(&self) -> Option<LeadPhoto<'_>> {
        leading_photo(&self.html, Kind::Short, &self.key)
    }

    fn postcard(&self) -> bool {
        self.lead().is_some_and(|photo| {
            let body = photo.rest.trim();
            body.is_empty()
                || body
                    .strip_prefix("<p>")
                    .and_then(|s| s.strip_suffix("</p>"))
                    .is_some_and(|s| !s.contains('<') && s.chars().count() <= 24)
        })
    }
}

fn published_note(
    studio: &Studio,
    key: String,
    snapshot: super::publications::Snapshot,
) -> Result<Note> {
    let dates = snapshot.dates(Kind::Short)?;
    let body = media::reader_markdown(studio, Kind::Short, &key, &snapshot)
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
    filter: Option<(&AuthorFilter, &SiteSettings)>,
    mut warm: Vec<WarmShort<'_>>,
) -> Result<Vec<Note>> {
    // Never use the excerpt as Markdown. Verify each visible gate, revision and
    // image grant, and fetch no more than a single page even on a calendar URL.
    let mut snapshots = stream::iter(rows.iter().take(SHORT_PAGE_SIZE))
        .map(|entry| {
            let warmed = warm
                .iter()
                .position(|candidate| candidate.matches(entry))
                .map(|index| warm.swap_remove(index));
            async move {
                if let Some(warmed) = warmed {
                    studio.data.published_short_warm(entry, warmed).await
                } else {
                    studio.data.published_listed(Kind::Short, entry).await
                }
            }
        })
        .buffered(SHORT_PAGE_SIZE);
    let mut notes = Vec::new();
    while let Some(found) = snapshots.try_next().await? {
        if let Some((key, snapshot)) = found {
            if let Some((filter, site)) = filter
                && !filter.matches(site.byline(snapshot.fields.byline()))
            {
                continue;
            }
            notes.push(published_note(studio, key, snapshot)?);
        }
    }
    Ok(notes)
}

fn short_timeline(notes: &[Note], site: &SiteSettings) -> Element {
    let mut avatars = authors::Avatars::default();
    rsx! {
        div { class: "note-feed",
            for group in notes.chunk_by(|a,b| note_date(a) == note_date(b)) {
                div { class: "note-group", id: "shorts-day-{note_date(&group[0])}",
                    h2 { class: "note-day", {note_date(&group[0]).format("%Y 年 %-m 月 %-d 日").to_string()} }
                    for (i,note) in group.iter().enumerate() {
                        {short_card(note, site, &mut avatars, if i+2>=group.len() && group.len()>=2 &&
                            group[group.len()-2..].iter().all(Note::postcard) { NoteSlot::Pair } else { NoteSlot::Timeline })}
                    }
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum NoteSlot {
    Timeline,
    Preview,
    Pair,
}

fn short_card(
    note: &Note,
    site: &SiteSettings,
    avatars: &mut authors::Avatars,
    slot: NoteSlot,
) -> Element {
    let preview = slot == NoteSlot::Preview;
    let names = site.byline(note.authors.iter().map(String::as_str).collect());
    let class = if slot == NoteSlot::Pair {
        "note-card nook-pair"
    } else {
        "note-card"
    };
    rsx! {
        article { class, id: "note-{note.key}",
            span { id: "note:{note.key}", aria_hidden: "true" }
            if let Some(LeadPhoto { src, image, rest }) = note.lead() {
                div { class: "nook-frame nook-entry",
                    a { href: if preview { format!("/shorts/#note-{}",note.key) } else { src.to_owned() },
                        class: if preview { "nook-photo short-target" } else { "nook-photo" },
                        aria_label: if preview { "查看短记" } else { "查看原图" },
                        span { class: "nook-cut", dangerous_inner_html: image }
                    }
                    {avatars.credit(Kind::Short, &note.key, &names, &credit_date(note.dates))}
                }
                if !rest.trim().is_empty() {
                    div { class: "prose markdown-body note-body", dangerous_inner_html: rest }
                }
                if slot == NoteSlot::Pair {
                    if let Some(at) = ui::beijing_time(note.dates.at) {
                        time { class: "nook-time", datetime: at.to_rfc3339(), title: "北京时间", {at.format("%H:%M").to_string()} }
                    }
                }
            } else {
            header { class: "note-header byline",
                {avatars.links(Kind::Short, &note.key, names)}
                if let Some(at) = ui::beijing_time(note.dates.at) {
                    if preview {
                        a {
                            class: "short-target", href: "/shorts/#note-{note.key}",
                            aria_label: format!("在短记中查看 {}", at.format("%Y-%m-%d %H:%M")),
                            time { datetime: at.to_rfc3339(), title: "北京时间", {at.format("%Y-%m-%d %H:%M").to_string()} }
                        }
                    } else {
                        time { datetime: at.to_rfc3339(), title: "北京时间", {at.format("%Y-%m-%d %H:%M").to_string()} }
                    }
                }
            }
            div { class: "prose markdown-body note-body", dangerous_inner_html: note.html.as_str() }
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

fn article_byline(dates: PublishedDates, count: Option<usize>, show_date: bool) -> Element {
    rsx! {
        div { class: "byline",
            if show_date { {public_time(dates)} }
            if let Some(n) = count {
                span { "字数 " {crate::word_count::format_number(n)} }
            }
            if let Some(updated) = dates.updated.filter(|d| Some(*d) != dates.article_day) {
                span { "更新于 " time { datetime: "{updated}", "{updated}" } }
            }
        }
    }
}

async fn read_detail(studio: &Studio, view: ReaderView, kind: Kind, id: &str) -> Result<Response> {
    let (site, published) =
        futures_util::join!(site::published(studio), studio.data.published(kind, id));
    let Some((canonical, snapshot)) = published? else {
        // The article lookup is authoritative even if branding is unreadable.
        return reader_not_found(view, site.as_ref().ok());
    };
    let site = site?;
    if kind == Kind::Short {
        // An internal publication ID is only a key for media and avatar grants.
        if valid_id(&canonical) {
            return permanent_redirect(crate::notes::SHORTS_URL);
        }
        // Previously shared slugs and aliases remain readable, without
        // minting a new permalink or requiring the shell to follow redirects.
        let note = published_note(studio, canonical, snapshot)?;
        return reader_document(
            view,
            "短记",
            crate::notes::SHORTS_URL,
            rsx! {
                div { class: "reader-columns",
                    section { class: "panel glass-surface shorts-stream",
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
    // A native visit keeps the permanent redirect. The shell explicitly
    // refuses redirects: serve the same verified snapshot and canonical link
    // in one response instead of asking it to follow another location.
    if !view.swap && id != canonical && !valid_id(id) {
        return permanent_redirect(&detail_path(kind, &canonical));
    }
    let dates = snapshot.dates(kind)?;
    let rendered = media::reader_markdown(studio, kind, &canonical, &snapshot)
        .map_err(|_| invalid_object())?;
    let title = snapshot.fields.display_title(kind);
    let authors = site.byline(snapshot.fields.byline());
    let path = detail_path(kind, &canonical);
    let preview = crate::ui::SharePreview {
        url: format!("{}{path}", studio.origin),
        summary: snapshot.fields.summary.clone(),
    };
    let detail =
        |page| Response::from_html(ui::reading(title, &path, page, Some(preview), view, &site));
    let count = snapshot.words();
    let mut avatars = authors::Avatars::default();
    let lead = leading_photo(&rendered.html, kind, &canonical).map(|photo| {
        let cover = rsx! {
            div { class: "nook-frame nook-detail",
                a { href: "{photo.src}", class: "nook-photo", aria_label: "查看原图",
                    span { class: "nook-cut", dangerous_inner_html: photo.image }
                }
                {avatars.credit(kind, &canonical, &authors, &credit_date(dates))}
            }
        };
        (cover, photo.rest)
    });
    let article = crate::ui::article_reading(
        title,
        &snapshot.fields.summary,
        rsx! {
            if lead.is_none() { {avatars.links(kind, &canonical, authors.iter().copied())} }
            {article_byline(dates, Some(count), lead.is_none())}
        },
        &rendered,
        lead,
        list_path(kind),
        "返回文章列表",
    );
    let layout = crate::ui::article_layout(
        article,
        &rendered.headings,
        &authors.join("、"),
        public_time(dates),
        &crate::word_count::format_number(count),
    );
    detail(layout)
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

async fn read_not_found(studio: &Studio, view: ReaderView) -> Result<Response> {
    let site = site::published(studio).await.ok();
    reader_not_found(view, site.as_ref())
}

fn reader_not_found(view: ReaderView, site: Option<&SiteSettings>) -> Result<Response> {
    const TITLE: &str = "这一页不存在";
    let fallback;
    let site = if let Some(site) = site {
        site
    } else {
        // Do not show a different brand, a private draft, or a 503 just
        // because the optional published branding could not be read.
        fallback = SiteSettings {
            title: "个人网站".into(),
            ..Default::default()
        };
        &fallback
    };
    // The reader shell deliberately does not adopt non-200 views. Serve
    // a complete error document with native links, but no shell startup.
    let view = ReaderView {
        theme: view.theme,
        ..Default::default()
    };
    Ok(reader_document(
        view,
        TITLE,
        "",
        rsx! {
            section { class: "panel glass-surface article-reading about-reading glass-reading", aria_labelledby: "reader-not-found-title",
                div { class: "article-inner",
                    h1 { id: "reader-not-found-title", "{TITLE}" }
                    p { class: "page-summary", "链接可能写错了，或者内容已不再公开。" }
                    nav { class: "home-actions", aria_label: "继续浏览",
                        a { class: "tap-link reader-button", href: ROOT, "回到首页" }
                        a { class: "tap-link reader-button", href: crate::content::ARTICLES_URL, "看看全部文章" }
                        a { class: "tap-link reader-button", href: crate::notes::SHORTS_URL, "看看短记" }
                    }
                }
            }
        },
        site,
    )?
    .with_status(404))
}

fn reading_problem(code: u16, message: &str) -> Result<Response> {
    let title = match code {
        400 => "分页地址无效",
        _ => "暂时无法读取",
    };
    Ok(reader_document(
        ReaderView::default(),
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
