use chrono::NaiveDate;
use dioxus::prelude::*;
use serde::Deserialize;
use worker::{Request, Response, Result, Url};

use crate::markdown::{self, Markdown};

use super::super::{
    feed,
    model::{Kind, ListContext, valid_id},
    routes::{self, Calendar, Reader, detail_path, list_path, valid_slug},
    ui::{self, DraftHeading, SavedTime},
};
use super::{
    Studio, accepts_csrf, invalid_form, missing,
    publications::{PublishedEntry, Transition},
    read_form, redirect,
    repository::{Grant, invalid_object},
    screen, unauthorized,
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
    let state = studio.data.publication(kind, id).await?;
    let draft = studio.data.draft_header(kind, id).await?;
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
                p { class: "studio-muted", "公开发布支持文字 Markdown。图片仍可在 Studio 保存和私有预览。" }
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
            if let Err(message) = public_markdown(&draft.fields.markdown, &studio.origin) {
                return manage(studio, grant, context, id, Some((422, message))).await;
            }
            Some(draft)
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

pub(super) async fn read(studio: &Studio, url: &Url) -> Result<Response> {
    let response = read_page(studio, url).await;
    match response {
        Ok(response) => Ok(response),
        Err(_) => reading_problem(503, "暂时无法读取发布内容，请稍后重试。"),
    }
}

async fn read_page(studio: &Studio, url: &Url) -> Result<Response> {
    match routes::reader(url.path()) {
        Reader::Robots => Response::ok(format!(
            "User-agent: *\nDisallow: /studio\nDisallow: /admin\nDisallow: /api/\nSitemap: {}/sitemap.xml\n",
            studio.origin
        )),
        Reader::Feed => {
            publication_xml(studio, feed::render, "application/rss+xml; charset=utf-8").await
        }
        Reader::Sitemap => {
            publication_xml(studio, feed::sitemap, "application/xml; charset=utf-8").await
        }
        Reader::Search => search(studio, url).await,
        Reader::Home => {
            // Exactly one bounded metadata page per section. No draft or body reads.
            let (articles, article_cursor) =
                studio.data.published_list(Kind::Article, None).await?;
            let (shorts, short_cursor) = studio.data.published_list(Kind::Short, None).await?;
            let page = home(
                &articles,
                &shorts,
                next_page(Kind::Article, article_cursor),
                next_page(Kind::Short, short_cursor),
            );
            if url.path() != ROOT || url.query().is_some() {
                return reading("首页", ROOT, page);
            }
            let mut response =
                Response::from_html(ui::reading("首页", ROOT, page, None, false, true))?;
            // Only this document loads the optional public Wasm. Preserve all other policies.
            response.headers_mut().set("content-security-policy", concat!(
                "default-src 'none'; style-src 'self'; img-src 'self'; form-action 'none'; ",
                "base-uri 'none'; frame-ancestors 'none'; script-src 'self' 'wasm-unsafe-eval'; connect-src 'self'"
            ))?;
            Ok(response)
        }
        Reader::About => reading(
            crate::content::ABOUT_TITLE,
            crate::content::ABOUT_URL,
            rsx! {
                div { class: "reader-columns",
                    article { class: "panel glass-surface article-reading about-reading glass-reading glass-frosted",
                        div { class: "article-inner",
                            h1 { "关于本站" }
                            div { class: "prose",
                                p { "文章留给需要多写几段的事，短记留给当天想记下的一句话。" }
                                p { a { href: crate::content::ARTICLES_URL, "读文章" } " · " a { href: crate::notes::SHORTS_URL, "看短记" } }
                            }
                        }
                    }
                    crate::ui::SiteContext {}
                }
            },
        ),
        Reader::Theme => redirect("/theme.css"),
        Reader::List(kind) => read_list(studio, url, kind, None).await,
        Reader::Calendar(selection) => read_list(studio, url, Kind::Short, Some(selection)).await,
        Reader::Detail(kind, key) => read_detail(studio, kind, key).await,
        Reader::Missing => reading_problem(404, "此内容当前不可见。"),
    }
}

async fn publication_window(studio: &Studio) -> Result<(Vec<feed::Item>, bool)> {
    let mut items = Vec::new();
    let mut partial = false;
    // Keys reflect draft creation order. Limit each section independently.
    for kind in [Kind::Article, Kind::Short] {
        let mut cursor = None;
        for _ in 0..2 {
            let (rows, next) = studio.data.published_list(kind, cursor.take()).await?;
            items.extend(rows.into_iter().map(|row| feed::Item {
                kind,
                key: row.key,
                title: row.title,
                summary: row.summary,
                published_at: row.published_at,
            }));
            cursor = next;
            if cursor.is_none() {
                break;
            }
        }
        partial |= cursor.is_some();
    }
    Ok((items, partial))
}

async fn search(studio: &Studio, url: &Url) -> Result<Response> {
    let parsed = feed::query(url.query().unwrap_or_default());
    let keyword = parsed.as_deref().unwrap_or_default();
    let (mut matches, partial) = if keyword.is_empty() {
        (Vec::new(), false)
    } else {
        publication_window(studio).await?
    };
    let needle = keyword.to_lowercase();
    matches.retain(|item| {
        item.title.to_lowercase().contains(&needle) || item.summary.to_lowercase().contains(&needle)
    });
    matches.sort_by_key(|item| std::cmp::Reverse(item.published_at));
    let page = rsx! {
        div { class: "reader-columns",
            section { class: "panel glass-surface shorts-stream glass-frosted",
                header { class: "timeline-heading",
                    h1 { "搜索文章和短记" }
                    form { role: "search", class: "reader-search", method: "get", action: "/search/",
                        label { r#for: "query", "公开标题或列表摘要" }
                        div {
                            input { id:"query", name:"q", r#type:"search", maxlength:"64", value:"{keyword}", autocomplete:"off", enterkeyhint:"search", aria_describedby:"search-scope" }
                            button { r#type:"submit", "搜索" }
                        }
                    }
                    p { id:"search-scope",class:"timeline-intro", "每栏只查前两页发布记录（最多 40 条），不搜索全文。关键词最多 64 个字符。" }
                    if partial { p { class:"timeline-intro", "还有更早的记录未检索。可在栏目中继续翻页。" } }
                    if !keyword.is_empty() || parsed.is_err() {
                        div { class:"panel-heading",
                            p { role:"status",
                                if parsed.is_err() { "关键词无效，请输入不超过 64 个字符的单行文字。" }
                                else if matches.is_empty() { "检索范围内没有匹配结果。" }
                                else { "范围内匹配 {matches.len()} 条" }
                            }
                            a { class:"tap-link", href:"/search/#query", "清除搜索" }
                        }
                    }
                }
                for item in matches {
                    article { class:"note-card",
                        div { class:"byline", "{item.kind.label()}" SavedTime { at:item.published_at } }
                        h2 { class:"note-title",
                            a { class:"tap-link", href:detail_path(item.kind,&item.key), "{item.title}" }
                        }
                        if !item.summary.is_empty() { p { class:"prose", "{item.summary}" } }
                    }
                }
                nav { class:"panel-heading", aria_label:"继续浏览",
                    a { class:"tap-link", href:crate::content::ARTICLES_URL,"浏览文章" }
                    a { class:"tap-link", href:crate::notes::SHORTS_URL,"浏览短记" }
                }
            }
            crate::ui::SiteContext { about_link:true }
        }
    };
    Ok(reading("搜索", "/search/", page)?.with_status(if parsed.is_err() { 400 } else { 200 }))
}

async fn publication_xml(
    studio: &Studio,
    render: fn(&str, Vec<feed::Item>, bool) -> Option<String>,
    mime: &str,
) -> Result<Response> {
    let (items, partial) = publication_window(studio).await?;
    let xml = render(&studio.origin, items, partial).ok_or_else(invalid_object)?;
    let mut response = Response::from_bytes(xml.into_bytes())?;
    response.headers_mut().set("content-type", mime)?;
    Ok(response)
}

fn home(
    articles: &[PublishedEntry],
    shorts: &[PublishedEntry],
    article_next: Option<String>,
    short_next: Option<String>,
) -> Element {
    use crate::{
        content::{ABOUT_TITLE, ARTICLES_URL, SITE_INTRO},
        notes::SHORTS_URL,
        ui::{AboutEntry, Glyph, OutlineIcon},
    };
    rsx! {
        div { class: "home",
            header { class: "page-heading home-heading",
                p { class: "reader-kicker", "笔记与文章" }
                h1 { "个人写作空间" }
            }
            div { class: "reader-columns home-columns",
                aside { class: "home-intro glass-surface glass-sheen glass-glint-track", aria_label: "站点简介",
                    h2 { "{ABOUT_TITLE}" }
                    p { class: "page-summary", "{SITE_INTRO}" }
                    a { class:"tap-link about-entry", href:"/search/", "搜索" }
                    span { aria_hidden:"true", " · " }
                    AboutEntry {}
                    span { aria_hidden: "true", " · " }
                    a { class: "tap-link about-entry", href: "/feed.xml", "订阅 RSS" }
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
                            {article_byline("", article.published_at)}
                            a { class: "tap-link feature-read", href: detail_path(Kind::Article,&article.key),
                                "阅读全文" span { aria_hidden: "true", "→" }
                            }
                        } else { {ui::home_empty(Kind::Article,article_next.as_deref())} }
                    }
                    if articles.len() > 1 {
                        section { class: "panel glass-surface more-articles glass-frosted",
                            h2 { "更多文章" }
                            {article_cards(&articles[1..articles.len().min(5)],false)}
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
                                div { class: "byline", SavedTime { at: entry.published_at } }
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

fn article_cards(entries: &[PublishedEntry], index: bool) -> Element {
    rsx! {
        ul { class: "article-list", role: "list",
            for entry in entries {
                li { key: "{entry.key}",
                    {crate::ui::article_card_link(
                        &detail_path(Kind::Article, &entry.key),
                        &entry.title, &entry.summary, article_byline("", entry.published_at), index,
                    )}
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

fn next_page(kind: Kind, next: Option<String>) -> Option<String> {
    next.map(|cursor| format!("{}{}", list_path(kind), cursor_query(Some(&cursor))))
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
    let (entries, next) = studio.data.published_list(kind, cursor.clone()).await?;
    // The canonical route alone also represents aliases and paginated results.
    let list_marker = crate::ui::list_marker_for(url.path(), url.query());
    if kind == Kind::Short {
        return shorts_page(
            entries,
            cursor.as_deref(),
            next.as_deref(),
            calendar,
            list_marker,
        );
    }
    let location = list_path(kind);
    list_document(
        list_marker,
        kind.label(),
        location,
        rsx! {
            div { class: "reader-columns",
                section { class: "panel glass-surface shorts-stream glass-frosted",
                    header { class: "timeline-heading",
                        h1 { "{kind.label()}" }
                        p { class: "timeline-intro", "本页按发布时间倒序排列（北京时间）" }
                    }
                    if entries.is_empty() {
                        p { class: "empty-notes",
                            if next.is_some() { "此页没有公开内容，可继续浏览下一页。" }
                            else { "本页没有已发布文章。" }
                        }
                    } else { {article_cards(&entries,true)} }
                    {pager(location,first,next.as_deref())}
                }
                crate::ui::SiteContext { about_link: true }
            }
        },
    )
}

fn publication_day(entry: &PublishedEntry) -> Option<NaiveDate> {
    ui::beijing_time(entry.published_at).map(|at| at.date_naive())
}

fn shorts_page(
    mut entries: Vec<PublishedEntry>,
    cursor: Option<&str>,
    next: Option<&str>,
    calendar: Option<Calendar>,
    list_marker: bool,
) -> Result<Response> {
    use crate::{
        notes::{SHORTS_URL, calendar_url, month_start},
        shorts_ui::{CalendarGrid, CalendarLauncher, CalendarMonthNav, calendar_heading},
        ui::{Glyph, OutlineIcon},
    };
    let filtered = calendar.is_some();
    let daily = matches!(calendar, Some(Calendar::Day(_)));
    let dates = entries
        .iter()
        .map(publication_day)
        .collect::<Option<std::collections::BTreeSet<_>>>()
        .ok_or_else(invalid_object)?;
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
    let partial = cursor.is_some() || next.is_some();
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
        ("短记".to_owned(), SHORTS_URL.to_owned())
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
                p { class: "timeline-intro", "日历只标记本页的短记。其他页也可能有同月的短记。" }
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
            } else { {short_timeline(&entries)} }
            {pager(&location,cursor.is_none(),next)}
        }
    };
    list_document(
        list_marker,
        &heading,
        &location,
        rsx! {
            if filtered {
                div { class: "reader-columns context-first", {panel} {feed} }
            } else {
                div { class: "reader-columns", {feed} {panel} }
            }
        },
    )
}

fn short_timeline(entries: &[PublishedEntry]) -> Element {
    rsx! {
        div { class: "note-feed",
            for group in entries.chunk_by(|a,b| publication_day(a)==publication_day(b)) {
                section { class: "note-group",
                    if let Some(date) = publication_day(&group[0]) {
                        {crate::shorts_ui::note_day(date)}
                    } else { h2 { class: "note-day", "发布时间未知" } }
                    for entry in group {
                        article { class: "note-card", id: "note-{entry.key}",
                            header { class: "note-header",
                                div { class: "byline",
                                    if let Some(at) = ui::beijing_time(entry.published_at) {
                                        time { datetime: at.to_rfc3339(), {at.format("%H:%M").to_string()} }
                                    }
                                }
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

fn article_byline(authors: &str, published_at: i64) -> Element {
    rsx! {
        div { class: "byline",
            if !authors.trim().is_empty() {
                span { class: "author-chip", "作者 {authors}" }
            }
            span {
                "发布时间 "
                SavedTime { at: published_at }
                "（北京时间）"
            }
        }
    }
}

async fn read_detail(studio: &Studio, kind: Kind, id: &str) -> Result<Response> {
    let Some((canonical, snapshot)) = studio.data.published(kind, id).await? else {
        return reading_problem(404, "此内容当前不可见。");
    };
    let rendered =
        public_markdown(&snapshot.fields.markdown, &studio.origin).map_err(|_| invalid_object())?;
    let title = snapshot.fields.display_title(kind);
    let path = detail_path(kind, &canonical);
    let preview = crate::ui::SharePreview {
        url: format!("{}{path}", studio.origin),
        summary: match kind {
            Kind::Article => snapshot.fields.summary.clone(),
            Kind::Short => super::publications::short_excerpt(&snapshot.fields.markdown),
        },
    };
    let detail =
        |page| Response::from_html(ui::reading(title, &path, page, Some(preview), false, false));
    if kind == Kind::Article {
        let article = crate::ui::article_reading(
            title,
            &snapshot.fields.summary,
            article_byline(&snapshot.fields.authors, snapshot.published_at),
            &rendered,
            list_path(kind),
            "返回文章列表",
        );
        let layout = crate::ui::article_layout(
            article,
            &rendered.headings,
            &snapshot.fields.authors,
            rsx! {SavedTime { at: snapshot.published_at }},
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
                    if !snapshot.fields.authors.trim().is_empty() {
                        span { class: "author-chip", "来自于 {snapshot.fields.authors}" }
                    }
                    span {
                        "发布时间 "
                        SavedTime { at: snapshot.published_at }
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
                a { class: "tap-link return-link", href: list_path(kind),
                    span { aria_hidden: "true", "←" }
                    "返回{kind.label()}列表"
                }
            }
        }
    })
}

fn public_markdown(source: &str, origin: &str) -> std::result::Result<Markdown, &'static str> {
    let base = Url::parse(origin).expect("validated Studio origin");
    markdown::render_public(source, &|link| {
        base.join(link).is_ok_and(|target| {
            target.host_str() == base.host_str() && routes::studio(target.path())
        })
    })
}

fn reading(title: &str, route: &str, page: Element) -> Result<Response> {
    list_document(false, title, route, page)
}

fn list_document(list_marker: bool, title: &str, route: &str, page: Element) -> Result<Response> {
    Response::from_html(ui::reading(title, route, page, None, list_marker, false))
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
                a { class: "tap-link return-link", href: ROOT, "返回公开阅读" }
            }
        },
    )?
    .with_status(code))
}
