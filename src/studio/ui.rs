use dioxus::prelude::*;
use http::StatusCode;
use imaginarium_ui::{Glyph, NavItem, OutlineIcon, navigation};

use crate::{
    chrome::{SavedTime, brand_mark},
    content::SITE_NAME,
    markdown,
    site::ReadingFont,
};

use super::{
    LOGIN, live_assets,
    model::{Draft, DraftFilter, DraftListRow, Fields, Kind, ListContext, PublicationFilter},
};

pub(super) const SAVED_PREVIEW_TITLE: &str = "已保存草稿预览";

#[derive(Clone, Copy)]
pub(super) enum SaveState {
    New,
    Withdrawn,
    Saved {
        at: i64,
        just_saved: bool,
        warning: Option<&'static str>,
    },
    Error(StatusCode, &'static str),
}

pub(super) struct Chrome<'a> {
    pub(super) site_title: &'a str,
    pub(super) icon: Option<&'a str>,
    pub(super) theme: &'static str,
}

fn render(title: &str, page: Element, script: Option<&'static str>, chrome: Chrome<'_>) -> String {
    let Chrome {
        icon,
        theme,
        site_title,
    } = chrome;
    let label = if title.is_empty() {
        format!("{site_title} Studio")
    } else {
        format!("{title} · {site_title} Studio")
    };
    let html = dioxus_ssr::render_element(rsx! {
        Fragment {
            head {
                meta { charset: "utf-8" }
                meta { name: "viewport", content: "width=device-width, initial-scale=1, viewport-fit=cover" }
                meta { name: "robots", content: "noindex, nofollow" }
                title { "{label}" }
                if let Some(id) = icon {
                    {crate::chrome::site_icon_links(id, false)}
                }
                link { rel: "stylesheet", href: "/studio/theme.css" }
                if let Some(src) = script {
                    link { rel: "modulepreload", href: "/studio/live/preview.js" }
                    link { rel: "preload", href: "/studio/live/preview_bg.wasm", "as": "fetch", crossorigin: "anonymous", media: "(scripting: enabled)" }
                    script { r#type: "module", src }
                }
            }
            body { class: "studio glass-app", {page} }
        }
    });
    format!(
        "<!doctype html>\n<html lang=\"zh-CN\" class=\"studio-document\" data-theme=\"{theme}\">{html}</html>\n"
    )
}

pub(super) fn login(message: Option<&str>, chrome: Chrome<'_>) -> String {
    let site_title = chrome.site_title;
    render(
        "站主登录",
        rsx! {
            main { class: "studio-login",
                div { class: "studio-signin",
                    div { class: "studio-brand",
                        {brand_mark("studio-brand-mark", chrome.icon, site_title)}
                        div {
                            strong { "{site_title}" }
                            span { lang: "en", "Studio" }
                        }
                    }
                    section { class: "panel glass-surface studio-login-panel glass-lifted", aria_labelledby: "login-heading",
                        h1 { id: "login-heading", "站主登录" }
                        p { class: "studio-muted", "使用站主账号和密码打开私有草稿。" }
                        if let Some(message) = message {
                            p { class: "studio-save-error", role: "alert", "{message}" }
                        }
                        form { class: "studio-login-form", method: "post", action: LOGIN,
                            label { r#for: "username", "站主账号" }
                            input {
                                id: "username", name: "username", r#type: "text",
                                autocomplete: "username", autocapitalize: "none", spellcheck: "false", required: true,
                            }
                            label { r#for: "password", "Studio 密码" }
                            input {
                                id: "password", name: "password", r#type: "password",
                                autocomplete: "current-password", required: true,
                            }
                            imaginarium_ui::ActionButton { class: "studio-button", submit: true, primary: true, "登录" }
                        }
                    }
                }
            }
        },
        None,
        chrome,
    )
}

pub(super) fn problem(message: &str) -> String {
    render(
        "无法继续",
        rsx! {
            main { class: "studio-login",
                section { class: "panel glass-surface studio-login-panel glass-lifted",
                    h1 { "无法继续" }
                    p { role: "alert", "{message}" }
                    a { class: "studio-button", href: crate::content::STUDIO_URL, "返回 Studio" }
                }
            }
        },
        None,
        Chrome {
            site_title: SITE_NAME,
            icon: None,
            theme: "system",
        },
    )
}

pub(super) fn workspace(
    title: &str,
    active: Option<Kind>,
    csrf: &str,
    page: Element,
    swap: bool,
    chrome: Chrome<'_>,
) -> String {
    let site_title = chrome.site_title;
    let articles = Kind::Article.list_url();
    let shorts = Kind::Short.list_url();
    let destinations = [
        (
            articles.as_str(),
            Glyph::Article,
            "文章",
            "文章管理",
            active == Some(Kind::Article),
        ),
        (
            shorts.as_str(),
            Glyph::Notes,
            "短记",
            "短记管理",
            active == Some(Kind::Short),
        ),
        (
            "/studio/media",
            Glyph::Image,
            "图片",
            "私有图片",
            title == "私有图片",
        ),
        (
            "/studio/settings",
            Glyph::Settings,
            "设置",
            "网站设置",
            title == "网站设置",
        ),
    ]
    .map(|(href, icon, label, name, selected)| NavItem {
        href,
        icon,
        label,
        name,
        current: selected.then_some("location"),
    });
    if swap {
        // Keep the current-link marker compatible with already mounted clients.
        // No duplicate SVGs, dialogs, logout forms, or preload instructions.
        let section = destinations
            .iter()
            .find(|link| link.current.is_some())
            .map(|v| v.href);
        return render(
            title,
            rsx! {
                div { class: "studio-shell",
                    if let Some(path) = section {
                        nav { class: "studio-nav", a { href: "{path}", aria_current: "location" } }
                    }
                    main { id: "main", class: "studio-main", tabindex: "-1", "data-page-title": "{title}", {page} }
                }
            },
            None,
            chrome,
        );
    }
    render(
        title,
        rsx! {
            a { class: "skip-link", href: "#main", "跳到工作区" }
            div { class: "studio-shell",
                aside { class: "masthead studio-rail",
                    a { class: "wordmark tap-link", href: crate::content::STUDIO_URL, aria_label: "{site_title} Studio",
                        {brand_mark("brand-mark", chrome.icon, site_title)}
                        span { class: "site-name", "{site_title} Studio" }
                    }
                    {navigation("写作空间导航", "studio-nav reader-dock", &destinations[..3], &destinations[3..], false, "dock-actions", "更多")}
                    div { class: "studio-rail-footer",
                        imaginarium_ui::ThemeToggle {}
                        StudioTools { csrf: csrf.to_owned() }
                    }
                }
                div { class: "studio-workspace",
                    header { class: "workspace-header studio-mobile-bar",
                        a { class: "tap-link workspace-brand", href: crate::content::STUDIO_URL,
                            {brand_mark("brand-mark", chrome.icon, site_title)}
                            span { class: "site-name", "{site_title} Studio" }
                        }
                        imaginarium_ui::ThemeToggle {}
                        details { class: "studio-quick-menu",
                            summary { class: "studio-button", "更多" }
                            div { class: "panel glass-surface studio-quick-panel glass-floating",
                                StudioTools { csrf: csrf.to_owned() }
                            }
                        }
                    }
                    imaginarium_ui::ThemePanel {}
                    div { id: "studio-workspace-status", class: "studio-workspace-status", role: "status", aria_live: "polite" }
                    p { id: "studio-workspace-error", class: "studio-save-error", role: "alert", hidden: true }
                    main { id: "main", class: "studio-main", tabindex: "-1", {page} }
                    dialog { id: "studio-image-dialog", class: "panel glass-surface studio-image-dialog", aria_label: "私有图片预览",
                        button { class: "studio-button", r#type: "button", "data-close-image": "true", "关闭图片预览" }
                        img { id: "studio-image-dialog-content", alt: "私有图库图片" }
                    }
                }
            }
        },
        live_assets::AVAILABLE.then_some(live_assets::SCRIPT),
        chrome,
    )
}

#[component]
fn StudioTools(csrf: String) -> Element {
    rsx! {
        a { class: "studio-tool tap-link", href: "/", aria_label: "公开阅读", title: "公开阅读",
            OutlineIcon { icon: Glyph::Read }
            span { class: "nav-label", "公开阅读" }
        }
        form { method: "post", action: "/studio/logout",
            input { r#type: "hidden", name: "csrf", value: "{csrf}" }
            button { class: "studio-tool", r#type: "submit", aria_label: "退出登录", title: "退出登录",
                OutlineIcon { icon: Glyph::LogOut }
                span { class: "nav-label", "退出登录" }
            }
        }
    }
}

// Only display totals from a complete scan. Never infer traffic or release
// dates from draft saves. The calendar maps the author's own article dates.
fn article_overview(totals: [usize; 3], rows: &[DraftListRow]) -> Element {
    use chrono::{Datelike, NaiveDate};
    let [all, published, drafts] = totals;
    let dates = rows
        .iter()
        .filter_map(|row| {
            row.draft
                .fields
                .dates
                .date
                .as_deref()?
                .parse::<NaiveDate>()
                .ok()
        })
        .collect::<Vec<_>>();
    let month = dates.iter().max().and_then(|day| day.with_day(1));
    rsx! {
        section { class: "studio-overview", aria_label: "文章概览",
            div { class: "studio-counts",
                div { class: "studio-count-main",
                    div { class: "studio-count-cut",
                        // A single contour avoids seams between mask tiles at fractional zoom.
                        // No viewBox: the 48px badge, 7px gap and 20px arcs stay fixed.
                        svg { class: "studio-count-shape", width: "100%", height: "100%", "aria-hidden": "true",
                            path { d: "M75 0 H4096 V4096 H0 V75 A20 20 0 0 1 20 55 H35 A20 20 0 0 0 55 35 V20 A20 20 0 0 1 75 0 Z" }
                        }
                        span { "全部文章" }
                        strong { "{all}" }
                        small { "已发布与草稿" }
                    }
                    span { class: "studio-count-icon", OutlineIcon { icon: Glyph::Article } }
                }
                for (value, label) in [(published, "已发布"), (drafts, "草稿")] {
                    div { class: "studio-count", strong { "{value}" } span { "{label}" } }
                }
            }
            if let Some(first) = month {
                div { class: "studio-month",
                    h2 { "文章日历" small { {first.format("%Y 年 %-m 月").to_string()} } }
                    div { class: "studio-days",
                        for label in ["一","二","三","四","五","六","日"] {
                            span { "{label}" }
                        }
                        for _ in 0..first.weekday().num_days_from_monday() {
                            span { aria_hidden: "true" }
                        }
                        for day in (1..=31).filter_map(|n| first.with_day(n)) {
                            if dates.contains(&day) {
                                time { datetime: "{day}", class: "has-entry", aria_label: format!("{day} 有文章"), "{day.day()}" }
                            } else {
                                time { datetime: "{day}", "{day.day()}" }
                            }
                        }
                    }
                }
            }
        }
    }
}

pub(super) fn draft_list(
    context: ListContext,
    rows: &[DraftListRow],
    total: Option<usize>,
    filter: DraftFilter<'_>,
    counts: Option<[usize; 3]>,
    csrf: &str,
) -> Element {
    let kind = context.kind;
    let paged = total.is_none();
    let short = kind == Kind::Short;
    let empty = total == Some(0);
    let query_id = if short {
        "studio-short-query"
    } else {
        "studio-article-query"
    };
    let filtering = filter.active() && !empty;
    let applied_keyword = (filtering && !filter.keyword.is_empty()).then(|| {
        let mut chars = filter.keyword.chars();
        let mut display: String = chars.by_ref().take(16).collect();
        if chars.next().is_some() {
            display.push('…');
        }
        display
    });
    let count = match (filtering, paged) {
        (false, false) => "共",
        (false, true) => "本页",
        (true, false) => "匹配",
        (true, true) => "本页匹配",
    };
    let noun = match kind {
        Kind::Article => "篇",
        Kind::Short => "条",
    };
    let new_label = match kind {
        Kind::Article => "新建文章",
        Kind::Short => "写短记",
    };
    let heading = match kind {
        Kind::Article => "文章管理",
        Kind::Short => "短记",
    };
    let new_draft = || {
        rsx! {
            a { class: "studio-button is-primary", href: context.new_url(),
                span { aria_hidden: "true", "+" }
                "{new_label}"
            }
        }
    };
    let list_url = kind.list_url();
    let clear_filter = || {
        rsx! {
            a { class: "studio-button", href: "{list_url}#{query_id}", "清除筛选" }
        }
    };
    rsx! {
        header { class: "studio-page-heading studio-list-masthead",
            h1 { "{heading}" }
            if !empty { {new_draft()} }
        }
        if !short && !filtering {
            if let Some(totals) = counts { {article_overview(totals, rows)} }
        }
        div { class: if short { "studio-short-list" } else { "studio-manage-layout" },
            section { class: "studio-list-panel studio-publication-list", aria_labelledby: "studio-list-title",
                header { class: "studio-list-heading",
                    h2 { id: "studio-list-title", "{kind.label()}列表" }
                    p { class: "studio-muted", "{count} {rows.len()} {noun}" }
                    if let Some(keyword) = applied_keyword {
                        p { id: "studio-applied-keyword", class: "studio-muted",
                            "已应用关键词 "
                            bdi { "{keyword}" }
                            if filter.publication != PublicationFilter::All {
                                a { class: "studio-back studio-clear-keyword",
                                    href: format!("{list_url}?filter={}#{query_id}", filter.publication.value()),
                                    "只清除关键词"
                                }
                            }
                        }
                    }
                }
                div { class: "panel glass-surface studio-list-surface",
                    if !empty {
                        form { class: "studio-title-filter", role: "search", aria_label: "{kind.label()}筛选",
                            method: "get", action: "{list_url}", "data-current-filter": filter.publication.value(),
                            label { r#for: "{query_id}",
                                if short { "按正文、作者或时间筛选" } else { "按标题、摘要或地址筛选" }
                            }
                            div { class: "studio-title-filter-controls",
                                input { id: "{query_id}", name: "q", r#type: "search",
                                    placeholder: if short { "搜索正文、作者或时间" } else { "搜索标题、摘要或地址" },
                                    value: "{filter.keyword}", autocomplete: "off", enterkeyhint: "search",
                                }
                                button {
                                    class: "studio-button", r#type: "submit",
                                    name: "filter", value: filter.publication.value(), "筛选"
                                }
                                if filtering && !rows.is_empty() { {clear_filter()} }
                            }
                            div { class: "studio-publication-filters", role: "group", aria_label: "发布状态",
                                for (i, option) in PublicationFilter::OPTIONS.into_iter().enumerate() {
                                    button {
                                        class: if option == filter.publication { "studio-button is-primary" } else { "studio-button" },
                                        r#type: "submit", name: "filter", value: option.value(),
                                        aria_pressed: (option == filter.publication).to_string(),
                                        "{option.label()}"
                                        if let Some(totals) = counts { span { " {totals[i]}" } }
                                    }
                                }
                            }
                        }
                    }
                    if empty {
                        div { class: "studio-empty",
                            p { if short { "还没有短记，写第一条吧。" } else { "还没有文章草稿。" } }
                            {new_draft()}
                        }
                    } else if rows.is_empty() && filtering {
                        div { class: "studio-empty studio-filter-empty",
                            h3 { if paged { "本页" } "没有匹配的{kind.label()}" }
                            p {
                                if paged {
                                    "可翻页继续查找，或清除筛选。"
                                } else if short {
                                    "可尝试其他关键词，或更改发布状态。"
                                } else if cfg!(not(target_arch = "wasm32")) && filter.publication == PublicationFilter::Published {
                                    "本机 Studio 的文章都是私有草稿。"
                                } else {
                                    "可调整标题、摘要或地址关键词，或更改发布状态。"
                                }
                            }
                            {clear_filter()}
                        }
                    } else if rows.is_empty() && paged {
                        p { class: "studio-empty", "本页没有{kind.label()}草稿。" }
                    } else if rows.is_empty() {
                        p { class: "studio-empty", "还没有{kind.label()}草稿。" }
                    } else if short {
                        ul { class: "studio-draft-list",
                            for row in rows {
                                {short_card(&context, row, csrf)}
                            }
                        }
                    } else {
                        div { class: "studio-list-caption", aria_hidden: "true",
                            span { "标题 / 地址" }
                            span { "发布状态" }
                            span { "文章日期" }
                            span { "操作" }
                        }
                        ul { class: "studio-draft-list",
                            for (i, row) in rows.iter().enumerate() {
                                li { class: "studio-draft-row", key: "{row.draft.id}",
                                    div { class: "studio-draft-name",
                                        h3 {
                                            a { href: context.preview_url(&row.draft.id),
                                                "data-select-article": "studio-selection-{row.draft.id}",
                                                aria_controls: "studio-selection-{row.draft.id}",
                                                aria_current: (i == 0).then_some("true"),
                                                "{row.draft.fields.title}"
                                            }
                                        }
                                        if let Some(path) = &row.article_path {
                                            small { class: "studio-muted", "{path}" }
                                        }
                                    }
                                    {article_badge(row)}
                                    span { class: "studio-row-time studio-muted", {article_date(row)} }
                                    a { class: "studio-button", href: context.edit_url(&row.draft.id),
                                        aria_label: format!("编辑 {}", row.draft.fields.title), "编辑"
                                    }
                                }
                            }
                        }
                        p { class: "studio-muted", "保存草稿不会更新公开版本。" }
                    }
                }
            }
            if !short && !rows.is_empty() {
                aside { class: "panel glass-surface studio-list-context", aria_label: "所选文章", aria_live: "polite",
                    for (i, row) in rows.iter().enumerate() {
                        section { class: "studio-article-selection", id: "studio-selection-{row.draft.id}",
                            hidden: i != 0, tabindex: "-1", key: "{row.draft.id}",
                            p { class: "studio-muted", "所选文章" }
                            h2 { "{row.draft.fields.title}" }
                            {article_badge(row)}
                            if !row.draft.fields.summary.is_empty() {
                                p { class: "studio-muted", "{row.draft.fields.summary}" }
                            }
                            if !row.draft.fields.byline().is_empty() {
                                p { class: "studio-muted", {row.draft.fields.byline().join("、")} }
                            }
                            p { class: "studio-muted", "文章日期 · " {article_date(row)} }
                            p { class: "studio-muted", "上次保存 · " SavedTime { at: row.draft.updated_at } }
                            a { class: "studio-button is-primary", href: context.edit_url(&row.draft.id), "编辑这篇文章" }
                            a { class: "studio-button", href: context.preview_url(&row.draft.id),
                                "data-article-editor": context.edit_url(&row.draft.id), "预览已保存版本"
                            }
                            if row.publication.visible() == Some(true) {
                                if let Some(path) = &row.article_path {
                                    a { class: "studio-back", href: "{path}", "查看公开版本" }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

fn article_date(row: &DraftListRow) -> Element {
    rsx! {
        if let Some(day) = &row.draft.fields.dates.date {
            time { datetime: "{day}", "{day}" }
        } else if row.article_path.is_some() { "日期待确认" }
        else { "首次发布时确定" }
    }
}

fn article_badge(row: &DraftListRow) -> Element {
    let (tone, label) = row.publication.badge();
    rsx! {
        span { class: "studio-saved-badge studio-publication-badge", "data-tone": tone, "{label}" }
    }
}

/// A real submitter even before the workbench module has loaded. Only
/// editor releases submit a generation directly; management uses its form.
#[component]
pub(super) fn PublishAction(label: String, generation: Option<u64>) -> Element {
    rsx! {
        button {
            class: "studio-button is-primary studio-publish", r#type: "submit",
            name: if generation.is_some() { "publish" } else { "action" },
            value: generation.map_or_else(|| "publish".to_owned(), |n| n.to_string()),
            "data-label": "{label}",
            span { class: "studio-publish-label", "{label}" }
            span { class: "studio-publish-drop", aria_hidden: "true",
                svg { width: "18", height: "18", view_box: "0 0 20 20", fill: "none",
                    stroke: "currentColor", stroke_width: "2", stroke_linecap: "round", stroke_linejoin: "round",
                    path { class: "publish-arrow", d: "M4 10h12m-5.5-5.5L16 10l-5.5 5.5" }
                    path { class: "publish-check", display: "none", d: "m3.5 10 4 4 9-9" }
                }
            }
        }
    }
}

fn short_card(context: &ListContext, row: &DraftListRow, csrf: &str) -> Element {
    let draft = &row.draft;
    let fields = &draft.fields;
    let (tone, badge) = row.publication.badge();
    let authors = fields.byline().join(" · ");
    rsx! {
        li { class: "studio-short-card", key: "{draft.id}",
            header { class: "studio-short-meta",
                span { class: "studio-muted studio-row-time",
                    if let Some(date) = &fields.dates.date {
                        time { title: "北京时间", "{date}" }
                    } else {
                        "保存于 " SavedTime { at: draft.updated_at }
                    }
                }
                strong { if authors.is_empty() { "站点作者" } else { "{authors}" } }
                span { class: "studio-saved-badge studio-publication-badge", "data-tone": tone, "{badge}" }
            }
            a { class: "studio-short-body", href: context.edit_url(&draft.id), "data-short": "{draft.id}",
                if fields.summary.trim().is_empty() { "查看短记内容" } else { "{fields.summary}" }
            }
            div { class: "studio-actions",
                a { class: "studio-button", href: context.edit_url(&draft.id), "编辑" }
                a { class: "studio-button", href: context.publication_url(&draft.id), "管理发布" }
                if let Some(generation) = row.publish_generation {
                    form { method: "post", action: context.publication_url(&draft.id),
                        input { r#type: "hidden", name: "csrf", value: "{csrf}" }
                        input { r#type: "hidden", name: "generation", value: "{generation}" }
                        input { r#type: "hidden", name: "revision", value: "{draft.revision}" }
                        input { r#type: "hidden", name: "quick", value: "true" }
                        PublishAction { label: if tone == "changed" { "发布新版" } else { "发布" } }
                    }
                }
            }
        }
    }
}

pub(super) fn editor_title(kind: Kind, editing: bool) -> String {
    let verb = if editing { "编辑" } else { "新建" };
    format!("{verb}{}", kind.label())
}

#[component]
pub(super) fn DraftHeading(
    title: String,
    back_href: String,
    back_label: &'static str,
    children: Element,
) -> Element {
    rsx! {
        header { class: "studio-page-heading studio-editor-heading",
            div { class: "studio-editor-heading-copy",
                a {
                    class: "studio-button studio-back-icon",
                    href: "{back_href}", aria_label: "{back_label}",
                    span { class: "studio-back-arrow", aria_hidden: "true", "←" }
                    span { class: "studio-back-label", "{back_label}" }
                }
                h1 { "{title}" }
            }
            div { class: "studio-editor-commands", {children} }
        }
    }
}

fn byline_picker(fields: &Fields, choices: Option<Vec<String>>) -> Element {
    // Draft bylines may include deliberately removed authors. Never use
    // historical drafts to reconstruct an unavailable private roster.
    let unavailable = choices.is_none();
    let choices = choices.unwrap_or_default();
    let current = fields.byline().join("、");
    rsx! {
        details { id: "studio-byline-tools", class: "studio-field",
            summary {
                strong { "作者" }
                span { id: "studio-byline-current", role: "status",
                    if current.is_empty() { "选择作者" } else { "{current}" }
                }
            }
            if live_assets::AVAILABLE {
                div { id: "studio-byline-options", hidden: true,
                    div { class: "studio-byline-row", role: "group", aria_label: "选择作者，可多选",
                        for name in choices {
                            button { class: "studio-button", r#type: "button", "data-byline-choice": "{name}", aria_pressed: "false", "{name}" }
                        }
                    }
                    small { class: "studio-muted",
                        if unavailable { "暂时无法读取作者名单，可手动填写署名。" }
                        else { "在「设置 → 作者与署名」添加常用作者，也可把旧署名加入名单。" }
                    }
                }
            }
            details { id: "studio-byline-manual", open: !live_assets::AVAILABLE,
                summary { "手动填写" }
                textarea {
                    id: "draft-authors", name: "author_names", rows: "2", maxlength: "600",
                    aria_label: "作者（每行一位）", placeholder: "每行一位",
                    "{fields.author_input()}"
                }
            }
            small { class: "studio-muted", "按选择顺序署名，留空使用站点作者。" }
        }
    }
}

pub(super) struct EditorResources<'a> {
    pub(super) drafts: Option<&'a [Draft]>,
    pub(super) byline_choices: Option<Vec<String>>,
    pub(super) canonical: Option<&'a str>,
    pub(super) generation: Option<u64>,
    pub(super) live_revision: Option<u64>,
    pub(super) reading_font: ReadingFont,
}

pub(super) fn editor(
    context: ListContext,
    id: &str,
    revision: Option<u64>,
    fields: &Fields,
    saved: SaveState,
    csrf: &str,
    resources: EditorResources<'_>,
) -> Element {
    let EditorResources {
        drafts,
        byline_choices,
        canonical,
        generation,
        live_revision,
        reading_font,
    } = resources;
    let kind = context.kind;
    let action = if revision.is_some() {
        context.edit_url(id)
    } else {
        context.new_url()
    };
    let short = kind == Kind::Short;
    let date_locked = short && generation != Some(0);
    let delete = rsx! {
        if revision.is_some() && live_revision.is_none() && let Some(token) = generation {
            details { class: "studio-delete-draft",
                summary { "删除草稿" }
                p { class: "studio-muted", "草稿和未保存的修改将永久删除，图库图片会保留。" }
                button {
                    class: "studio-button is-danger", r#type: "submit", formnovalidate: true,
                    name: "delete", value: "{token}", "确认删除"
                }
            }
        }
    };
    let can_publish = cfg!(target_arch = "wasm32") && revision.is_some();
    let choices = draft_choices(drafts, kind, id, fields, revision.is_some(), saved);
    let choices_unavailable = drafts.is_none();
    let address = fields.slug.as_deref().or(canonical).unwrap_or_default();
    let public_path = super::routes::detail_path(kind, canonical.unwrap_or(id));
    let saved_message = match kind {
        Kind::Article if revision.is_some() && revision == live_revision => "文章已发布。",
        Kind::Article if live_revision.is_some() && live_revision != revision => {
            "草稿已保存，公开版本未变。"
        }
        Kind::Article if cfg!(target_arch = "wasm32") => "草稿已保存到云端。",
        Kind::Article => "草稿已保存到本机。",
        Kind::Short if revision.is_some() && revision == live_revision => "短记已发布。",
        Kind::Short if live_revision.is_some() => "草稿已保存，公开版本未变。",
        Kind::Short => "草稿已保存。",
    };

    let details = rsx! {
        {byline_picker(fields, byline_choices)}
        div { class: "studio-field",
            if short {
                label { r#for: "draft-date", "发布时间（北京时间）" }
                input {
                    id: "draft-date", name: "date", r#type: "text", maxlength: "16",
                    value: fields.dates.date.as_deref().unwrap_or_default(),
                    placeholder: if date_locked { "使用首次发布时间" } else { "YYYY-MM-DD HH:MM" },
                    readonly: date_locked, aria_describedby: "draft-date-hint",
                }
            } else {
                label { r#for: "draft-date", "文章日期" }
                {article_date_input("date", fields.dates.date.as_deref())}
            }
            small { id: "draft-date-hint", class: "studio-muted",
                if date_locked { "首次发布后时间固定，撤回后也会保留。" }
                else if short { "留空使用首次发布时间，不定时发布。" }
                else { "留空取首次发布日期，不定时发布。" }
            }
        }
        if kind == Kind::Article {
            div { class: "studio-field",
                label { r#for: "draft-updated", "更新日期" small { class: "studio-muted", "（可选）" } }
                {article_date_input("updated", fields.dates.updated.as_deref())}
            }
            div { class: "studio-field",
                label { r#for: "draft-slug", "文章地址" }
                input {
                    id: "draft-slug", name: "slug", value: "{address}", maxlength: "64",
                    autocomplete: "off", autocapitalize: "none", spellcheck: "false",
                    placeholder: "lilac-knots", aria_describedby: "draft-slug-hint",
                }
                small { class: "studio-muted", id: "draft-slug-hint",
                    "/articles/ 后填小写字母、数字或连字符。发布后旧链接仍可用。"
                }
            }
            button { id: "studio-download-draft", class: "studio-back", r#type: "button", hidden: true, "下载原稿" }
        }
    };

    rsx! {
        form { id: "studio-edit-form", class: if short { "studio-edit-grid studio-short-editor" } else { "studio-edit-grid studio-article-editor" }, method: "post", action: "{action}",
            "data-uncommitted": matches!(saved, SaveState::Error(..) | SaveState::Withdrawn).then_some("true"),
            "data-withdrawn": matches!(saved, SaveState::Withdrawn).then_some("true"),
            "data-autosave": (kind == Kind::Article).then_some("true"),
            "data-short": short.then_some(id),
            input { r#type: "hidden", name: "csrf", value: "{csrf}" }
            if let Some(revision) = revision {
                input { r#type: "hidden", name: "revision", value: "{revision}" }
            } else {
                input { r#type: "hidden", name: "draft_id", value: "{id}" }
            }
            if !short {
                DraftHeading {
                    title: editor_title(kind, revision.is_some()),
                    back_href: context.list_url(),
                    back_label: "返回列表",
                    imaginarium_ui::ActionButton { class: "studio-button", submit: true, "保存草稿" }
                    if let Some(token) = generation {
                        PublishAction { generation: token, label: if live_revision.is_some() { "发布新版" } else { "发布这篇" } }
                    }
                }
            }
            if let SaveState::Error(_, message) = saved {
                p { class: "studio-save-error studio-edit-error", role: "alert", "操作未完成：{message}" }
            }
            section { class: "studio-editor-document", aria_label: if short { "短记状态" } else { "草稿标题与状态" },
                if !short {
                    div { class: "studio-field",
                        label { class: "studio-document-label", r#for: "draft-title", "文章标题" }
                        input {
                            id: "draft-title", name: "title", value: "{fields.title}", placeholder: "输入文章标题",
                            maxlength: "160", required: true,
                        }
                    }
                    div { class: "studio-field",
                        label { class: "studio-document-label", r#for: "draft-summary", "摘要（可选）" }
                        textarea { id: "draft-summary", name: "summary", placeholder: "填写摘要（可选）", rows: "2", maxlength: "500", "\n{fields.summary}" }
                    }
                    p { id: "studio-autosave-status", class: "studio-muted", role: "status", hidden: true }
                }
                div { class: "studio-save-state", role: "status",
                    span { class: "studio-state-dot", aria_hidden: "true" }
                    if short {
                        strong { class: "studio-short-title", {editor_title(kind, revision.is_some())} }
                    }
                    if generation.is_none() {
                        span { class: "studio-save-error", role: "alert", "发布状态暂时不可用，可先保存草稿。" }
                    }
                    match saved {
                        SaveState::New => rsx! { span { "尚未保存" } },
                        SaveState::Withdrawn => rsx! { span { "已取消发布，当前修改尚未保存。" } },
                        SaveState::Saved { warning: Some(message), .. } => rsx! {
                            span { class: "studio-save-error", role: "alert", "data-release-warning": "", "{message}" }
                        },
                        SaveState::Saved { at, just_saved, .. } => rsx! {
                            strong {
                                id: just_saved.then_some("studio-save-confirmation"),
                                "data-last-saved-label": just_saved.then_some("上次保存"),
                                "data-save-timeout": (just_saved && kind == Kind::Article).then_some("true"),
                                if just_saved { "{saved_message}" } else { "上次保存" }
                            }
                            SavedTime { at }
                        },
                        SaveState::Error(..) => rsx! { span { "当前修改尚未保存。" } },
                    }
                }
            }
            div { class: if short { "studio-short-layout" } else { "studio-edit-layout" },
                section { class: "panel glass-surface studio-editor glass-reading", aria_label: "草稿正文",
                    if short {
                        div { class: "studio-short-fields", {details.clone()} }
                    }
                    if live_assets::AVAILABLE {
                        div { class: "studio-live-toolbar",
                            if short { {format_tools(true)} }
                            div { id: "studio-live-switch", class: "studio-live-switch", role: "group", aria_label: "编辑视图", hidden: true,
                                button { id: "studio-show-writing", r#type: "button", aria_controls: "studio-writing", aria_pressed: "true", "写作" }
                                if !short {
                                    button { id: "studio-show-split", r#type: "button", aria_controls: "studio-writing studio-live-page", aria_pressed: "false", "分栏" }
                                }
                                button { id: "studio-show-preview", r#type: "button", aria_controls: "studio-live-page", aria_pressed: "false", "预览" }
                                if !short {
                                    button { id: "studio-show-info", r#type: "button", aria_controls: "studio-article-context", aria_pressed: "false", "文章信息" }
                                }
                            }
                            if !short { {format_tools(false)} }
                        }
                    }
                    div { id: "studio-editor-panes", class: "studio-editor-panes",
                        "data-private-media": cfg!(target_arch = "wasm32").then_some("true"),
                        div { id: "studio-writing", class: "studio-field studio-markdown-field",
                            label { r#for: "draft-markdown",
                                if short { "短记内容（Markdown）" } else { "正文（Markdown）" }
                            }
                            textarea {
                                id: "draft-markdown", name: "markdown", rows: if short { "8" } else { "14" },
                                required: short, placeholder: short.then_some("记下此刻的想法…"), spellcheck: "false", autocomplete: "off",
                                aria_describedby: short.then_some("studio-short-count"),
                                "\n{fields.markdown}"
                            }
                            if short {
                                p { id: "studio-preview-length", class: "studio-muted",
                                    span { id: "studio-short-count", "{fields.markdown.chars().filter(|c| !c.is_whitespace()).count()} 字" }
                                }
                            }
                        }
                        if live_assets::AVAILABLE {
                            section { id: "studio-live-page", class: "studio-live-page", "data-reading-font": reading_font.key(), aria_labelledby: "studio-live-title", tabindex: "0", hidden: true,
                                template { {crate::chrome::reading_font_link(reading_font)} }
                                header { class: "studio-live-heading",
                                    h2 { id: "studio-live-title", "实时预览" }
                                    p { id: "studio-live-description", class: "studio-muted", "仅预览当前正文" }
                                }
                                p { id: "studio-live-hint", class: "studio-muted", "输入 Markdown 后在这里预览。" }
                                a { id: "studio-live-saved", class: "tap-link studio-back", href: context.preview_url(id), hidden: true, "打开已保存预览" }
                                div { id: "studio-live-output", class: "prose markdown-body" }
                            }
                        }
                    }
                    if !short {
                        footer { class: "studio-article-count studio-muted",
                            span { id: "studio-article-count", {crate::word_count::editor_label(&fields.markdown)} }
                            span { "Markdown" }
                        }
                    }
                    if short {
                        footer { class: "studio-editor-heading studio-editor-commands",
                            imaginarium_ui::ActionButton { class: "studio-button", submit: true, "保存草稿" }
                            if let Some(token) = generation {
                                PublishAction { generation: token, label: if live_revision.is_some() { "发布新版" } else { "发布" } }
                            }
                            a { class: "studio-button studio-short-cancel", href: context.list_url(), "取消" }
                            if can_publish {
                                a { class: "studio-button", href: context.publication_url(id), "管理发布" }
                            }
                            {delete.clone()}
                        }
                    }
                }
                if !short {
                    imaginarium_ui::SupportingPane { id: "studio-article-context", class: "studio-editor-context panel glass-surface", label: "文章信息与发布状态",
                        details { id: "studio-document-info", open: true,
                            summary { h2 { "文章信息" } }
                            div { class: "studio-editor-actions", {details} }
                        }
                        section { class: "studio-article-release", aria_labelledby: "studio-release-title",
                            div { class: "studio-release-heading",
                                h2 { id: "studio-release-title", "发布状态" }
                                strong { class: "studio-saved-badge studio-publication-badge", role: "status",
                                    if let Some(live) = live_revision {
                                        if Some(live) == revision { "已发布" }
                                        else { "已发布 · 有未发布修改" }
                                    } else if generation == Some(0) { "私有草稿" }
                                    else if generation.is_some() { "已撤回" }
                                    else { "发布状态待确认" }
                                }
                            }
                            if let (Some(_), Some(token)) = (live_revision, generation) {
                                div { class: "studio-release-actions",
                                    a { class: "studio-back", href: "{public_path}", "查看公开版本 ↗" }
                                    button { class: "studio-back is-danger", r#type: "submit", name: "withdraw", value: "{token}",
                                        formnovalidate: true, aria_describedby: "studio-withdraw-hint", "取消发布" }
                                }
                                small { id: "studio-withdraw-hint", class: "studio-muted", "保存不影响公开版，撤回保留草稿。" }
                            }
                            if revision.is_some() {
                                a { class: "studio-back studio-fallback-preview", href: context.preview_url(id), "预览已保存版本" }
                            }
                            {delete}
                        }
                        if !choices.is_empty() {
                            details { class: "studio-draft-switcher",
                                summary { h2 { "切换稿件" } }
                                DraftNavigation { context: context.clone(), choices, unavailable: choices_unavailable }
                            }
                        }
                    }
                }
            }
        }
        if live_assets::AVAILABLE {
            {media_picker()}
            {insert_dialog("link", "插入链接")}
            {insert_dialog("table", "插入表格")}
        }
    }
}

fn article_date_input(name: &str, value: Option<&str>) -> Element {
    let iso = value.unwrap_or_default();
    let picker_label = if name == "date" {
        "选择文章日期"
    } else {
        "选择更新日期"
    };
    rsx! {
        div { class: "studio-date",
            input {
                id: "draft-{name}", name: "{name}", r#type: "text", maxlength: "10",
                value: iso.replace('-', "/"), placeholder: "yyyy/mm/dd", autocomplete: "off",
                pattern: r"[0-9]{{4}}(/|-)[0-9]{{2}}(/|-)[0-9]{{2}}", title: "yyyy/mm/dd",
                aria_describedby: (name == "date").then_some("draft-date-hint"),
            }
            span { class: "studio-calendar",
                OutlineIcon { icon: Glyph::Calendar }
                input {
                    r#type: "date", value: "{iso}", "data-date-field": "draft-{name}",
                    aria_label: "{picker_label}", title: "{picker_label}",
                }
            }
        }
    }
}

fn choose_image(surface: imaginarium_ui::ToolbarSurface) -> Element {
    rsx! {
        imaginarium_ui::ToolbarButton {
            surface, label: "插入图片", id: "studio-choose-image",
            aria_controls: "studio-media-picker", aria_haspopup: "dialog", hidden: true,
            OutlineIcon { icon: Glyph::Image }
            if surface == imaginarium_ui::ToolbarSurface::Filled { "插入图片" }
        }
    }
}

fn insert_dialog(command: &'static str, title: &'static str) -> Element {
    rsx! {
        dialog { class: "panel glass-surface glass-lifted studio-md-dialog",
            id: "studio-{command}-dialog", aria_labelledby: "studio-{command}-title",
            form { method: "dialog", "data-insert": command,
                h2 { id: "studio-{command}-title", "{title}" }
                if command == "link" {
                    label { class: "studio-field", "链接文字"
                        input { id: "studio-link-label", placeholder: "留空时显示地址", autocomplete: "off" }
                    }
                    label { class: "studio-field", "地址"
                        input { id: "studio-link-url", required: true, placeholder: "https://", inputmode: "url",
                            spellcheck: "false", autocapitalize: "none", autocomplete: "off" }
                    }
                    small { class: "studio-muted", "支持 HTTP、HTTPS、邮箱、/ 开头的站内路径和 # 锚点。" }
                } else {
                    div { class: "studio-md-sizes",
                        label { class: "studio-field", "列数"
                            input { id: "studio-table-cols", r#type: "number", inputmode: "numeric", required: true, min: "1", max: "16", value: "3" }
                        }
                        label { class: "studio-field", "数据行数"
                            input { id: "studio-table-rows", r#type: "number", inputmode: "numeric", required: true, min: "1", max: "50", value: "2" }
                        }
                    }
                    label { class: "studio-field", "表头（可选，用逗号分隔）"
                        input { id: "studio-table-head", placeholder: "表头 1，表头 2，表头 3", autocomplete: "off" }
                    }
                }
                p { role: "alert", class: "studio-muted", hidden: true }
                div { class: "studio-actions",
                    imaginarium_ui::ActionButton { class: "studio-button", "data-markdown": "cancel", "取消" }
                    imaginarium_ui::ActionButton { class: "studio-button", submit: true, primary: true, "插入" }
                }
            }
        }
    }
}

fn format_tools(short: bool) -> Element {
    use imaginarium_ui::ToolbarSurface;
    let surface = if short {
        ToolbarSurface::Filled
    } else {
        ToolbarSurface::Plain
    };
    let commands = [
        (
            "heading",
            "二级标题",
            "M4 5v14M14 5v14M4 12h10m3 2a2.5 2.5 0 1 1 4 2l-4 4h5",
        ),
        (
            "bold",
            "加粗",
            "M6.5 4.5h7a3.75 3.75 0 0 1 0 7.5h-7Zm0 7.5h8a3.75 3.75 0 0 1 0 7.5h-8Z",
        ),
        ("italic", "斜体", "M10 4.5h8M6 19.5h8m1-15-6 15"),
        (
            "quote",
            "引用",
            "M4 12V6h6v6c0 3-2 5.5-5 6M4 12h6m4 0V6h6v6c0 3-2 5.5-5 6M14 12h6",
        ),
        (
            "list",
            "无序列表",
            "M4 6h.6M4 12h.6M4 18h.6M9 6h11M9 12h11M9 18h11",
        ),
        (
            "ordered",
            "有序列表",
            "M3 6l2-1v5m-2 4a1.5 1.5 0 1 1 2.5 1.5L3 19h3m4-12h11M10 17h11",
        ),
        (
            "task",
            "任务列表",
            "M3 5h7v7H3zM5 8l1.5 1.5L9 7M13 8h8M3 17h18",
        ),
        (
            "table",
            "插入表格",
            "M3 4h18v16H3zM3 9h18M3 14.5h18M9 9v11M15 9v11",
        ),
        ("code", "行内代码", "m7.5 7-5 5 5 5m9-10 5 5-5 5m-3-13-3 16"),
        (
            "code-block",
            "代码块",
            "M5 4h14q2 0 2 2v12q0 2-2 2H5q-2 0-2-2V6q0-2 2-2Zm5 5-3 3 3 3m4-6 3 3-3 3",
        ),
        (
            "link",
            "插入链接",
            "m9 15 6-6m-5.5-1.5 2.8-2.8a5 5 0 0 1 7 7l-2.8 2.8m-2 2-2.8 2.8a5 5 0 0 1-7-7l2.8-2.8",
        ),
    ];
    rsx! {
        div { class: if short { "studio-short-tools" } else { "studio-format-tools" }, role: "group", aria_label: "Markdown 格式",
            for (command, label, path) in commands.into_iter().filter(|(cmd, _, _)| !short || matches!(*cmd, "link" | "table")) {
                imaginarium_ui::ToolbarButton { surface, label, "data-markdown": command,
                    aria_controls: "draft-markdown", aria_haspopup: matches!(command, "link" | "table").then_some("dialog"),
                    svg { class: "ui-icon", view_box: "0 0 24 24", fill: "none", stroke: "currentColor",
                        stroke_width: if command == "bold" { "2.5" } else { "1.85" },
                        stroke_linecap: "round", stroke_linejoin: "round", "aria-hidden": "true",
                        path { d: path }
                    }
                }
            }
            {choose_image(surface)}
        }
        if !short {
            button { id: "studio-immersive", r#type: "button", "data-markdown": "immersive",
                aria_label: "沉浸写作", title: "沉浸写作", aria_pressed: "false", aria_controls: "studio-editor-panes",
                svg { class: "ui-icon", view_box: "0 0 24 24", fill: "none", stroke: "currentColor",
                    stroke_width: "1.8", stroke_linecap: "round", stroke_linejoin: "round", "aria-hidden": "true",
                    path { d: "M4 9V4h5m6 0h5v5M4 15v5h5m6 0h5v-5" }
                    path { d: "M4 9h5V4m6 0v5h5M4 15h5v5m6 0v-5h5" }
                }
                span { "退出" }
            }
        }
    }
}

pub(super) fn media_picker() -> Element {
    rsx! {
        dialog { id: "studio-media-picker", class: "panel glass-surface studio-media-picker glass-lifted",
            aria_labelledby: "studio-picker-title",
            header { class: "studio-picker-head",
                h2 { id: "studio-picker-title", "选择图片" }
                button { id: "studio-picker-close", class: "studio-button", r#type: "button", "关闭" }
            }
            p { id: "studio-picker-status", class: "studio-muted", role: "status" }
            div { id: "studio-picker-panel",
                div { id: "studio-picker-results" }
                div { class: "studio-media-grid studio-picker-skeleton", aria_hidden: "true",
                    for _ in 0..6 { span {} }
                }
            }
        }
    }
}

#[derive(Clone, PartialEq)]
struct DraftChoice {
    id: String,
    title: String,
    saved_at: Option<i64>,
    current: bool,
}

fn draft_choices(
    drafts: Option<&[Draft]>,
    kind: Kind,
    id: &str,
    fields: &Fields,
    editing_existing: bool,
    saved: SaveState,
) -> Vec<DraftChoice> {
    let mut choices = drafts
        .unwrap_or_default()
        .iter()
        .take(8)
        .map(|draft| DraftChoice {
            id: draft.id.clone(),
            title: draft.fields.display_title(kind).to_owned(),
            saved_at: Some(draft.updated_at),
            current: editing_existing && draft.id == id,
        })
        .collect::<Vec<_>>();
    if let Some(index) = choices.iter().position(|choice| choice.current) {
        // Keep the current draft in view without reordering the other choices.
        choices[..=index].rotate_right(1);
    } else if editing_existing {
        choices.insert(
            0,
            DraftChoice {
                id: id.to_owned(),
                title: fields.display_title(kind).to_owned(),
                saved_at: match saved {
                    SaveState::Saved { at, .. } => Some(at),
                    _ => None,
                },
                current: true,
            },
        );
    }
    choices
}

#[component]
fn DraftNavigation(context: ListContext, choices: Vec<DraftChoice>, unavailable: bool) -> Element {
    let kind = context.kind;
    rsx! {
        nav { class: "studio-picker-nav", aria_label: "稿件导航",
            if unavailable {
                p { class: "studio-muted studio-picker-note", "暂时无法读取稿件列表。" }
            } else if choices.is_empty() {
                p { class: "studio-muted studio-picker-note", "还没有可切换的{kind.label()}稿件。" }
            }
            if !choices.is_empty() {
                ul { class: "studio-picker-list",
                    for choice in choices {
                        li { key: "{choice.id}",
                            if choice.current {
                                div { class: "studio-picker-item", aria_current: "page",
                                    span { class: "studio-picker-title", "{choice.title}" }
                                    span { class: "studio-picker-meta", "当前稿件" }
                                }
                            } else {
                                a { class: "studio-picker-item", href: context.edit_url(&choice.id), title: "{choice.title}",
                                    span { class: "studio-picker-title", "{choice.title}" }
                                    if let Some(at) = choice.saved_at {
                                        span { class: "studio-picker-meta", SavedTime { at, precise: true } }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            a { class: "studio-back studio-picker-return", href: context.list_url(), "返回列表" }
            p { class: "studio-muted studio-picker-note", "data-draft-switch-hint": "true", hidden: true,
                "当前有未保存的修改，切换前请先保存。"
            }
        }
    }
}

pub(super) fn preview(context: ListContext, draft: &Draft, reading_font: ReadingFont) -> Element {
    let kind = context.kind;
    let rendered = markdown::preview(&draft.fields.markdown, true);
    let empty = rendered.html.trim().is_empty();
    rsx! {
        DraftHeading {
            title: SAVED_PREVIEW_TITLE.to_owned(),
            back_href: context.edit_url(&draft.id),
            back_label: "返回编辑",
            if cfg!(target_arch = "wasm32") {
                a { class: "studio-button is-primary", href: context.publication_url(&draft.id), "管理发布" }
            }
        }
        article { class: "panel glass-surface studio-preview-panel glass-reading", "data-reading-font": reading_font.key(),
            {crate::chrome::reading_font_link(reading_font)}
            header { class: "studio-preview-heading",
                p { class: "studio-muted", "此预览仅在 Studio 内可见。保存草稿不会更新公开版本。" }
                if kind == Kind::Article {
                    h2 { "{draft.fields.display_title(kind)}" }
                    if !draft.fields.summary.is_empty() {
                        p { class: "studio-preview-summary", "{draft.fields.summary}" }
                    }
                }
                div { class: "byline",
                    for name in draft.fields.byline() {
                        span { class: "author-chip", "{name}" }
                    }
                    if let Some(date) = &draft.fields.dates.date {
                        span { "原发布：{date}" }
                    }
                    if let Some(updated) = &draft.fields.dates.updated {
                        span { "更新：{updated}" }
                    }
                    span { "草稿保存：" SavedTime { at: draft.updated_at } }
                }
            }
            if empty {
                p { class: "studio-muted", "正文为空。" }
            } else {
                div { class: "prose markdown-body", dangerous_inner_html: rendered.html }
            }
        }
    }
}
