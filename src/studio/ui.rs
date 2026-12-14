use chrono::{DateTime, FixedOffset, Utc};
use dioxus::prelude::*;
use http::StatusCode;

use crate::{
    content::SITE_NAME,
    markdown,
    ui::{Glyph, OutlineIcon},
};

use super::{
    LOGIN, live_assets,
    model::{ArticleFilter, Draft, DraftListRow, Fields, Kind, ListContext, PublicationFilter},
    site::ReadingFont,
};

pub(super) const SAVED_PREVIEW_TITLE: &str = "已保存草稿预览";

#[derive(Clone, Copy)]
pub(super) enum SaveState {
    New,
    Saved { at: i64, just_saved: bool },
    Error(StatusCode, &'static str),
}

fn render(title: &str, page: Element) -> String {
    document(
        format!("{title} · {SITE_NAME} Studio"),
        page,
        "/studio/theme.css",
        "studio",
    )
}

fn studio_script() -> Option<&'static str> {
    #[cfg(target_arch = "wasm32")]
    {
        live_assets::AVAILABLE.then_some(live_assets::SCRIPT)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        None
    }
}

fn document(title: String, page: Element, stylesheet: &str, body_class: &str) -> String {
    let html = dioxus_ssr::render_element(rsx! {
        Fragment {
            head {
                meta { charset: "utf-8" }
                meta { name: "viewport", content: "width=device-width, initial-scale=1, viewport-fit=cover" }
                meta { name: "robots", content: "noindex, nofollow" }
                title { "{title}" }
                link { rel: "stylesheet", href: "{stylesheet}" }
            }
            body { class: "{body_class} glass-app", {page} }
        }
    });
    format!("<!doctype html>\n<html lang=\"zh-CN\" class=\"studio-document\">{html}</html>\n")
}

#[cfg(target_arch = "wasm32")]
pub(super) fn reading(
    title: &str,
    route: &str,
    page: Element,
    share: Option<crate::ui::SharePreview>,
    list_marker: bool,
    reader_shell: bool,
    site: &super::site::SiteSettings,
) -> String {
    crate::ui::document_shell(dioxus_ssr::render_element(rsx! {
            crate::ui::Document {
                route: route.to_owned(),
                title: title.to_owned(),
                site: site.clone(),
                canonical: route.to_owned(),
                rss: true,
                list_marker,
                reader_shell,
                share,
                {page}
            }
    }))
}

pub(super) fn login(message: Option<&str>, account_login: bool) -> String {
    let intro = if account_login {
        "使用站主账号和密码打开私有草稿。"
    } else {
        "打开本机的文章和短记草稿。"
    };
    render(
        "站主登录",
        rsx! {
            main { class: "studio-login",
                div { class: "studio-signin",
                    StudioBrand {}
                    section { class: "panel glass-surface studio-login-panel glass-lifted", aria_labelledby: "login-heading",
                        h1 { id: "login-heading", "站主登录" }
                        p { class: "studio-muted", "{intro}" }
                        if let Some(message) = message {
                            p { class: "studio-save-error", role: "alert", "{message}" }
                        }
                        form { class: "studio-login-form", method: "post", action: LOGIN,
                            if account_login {
                                label { r#for: "username", "站主账号" }
                                input {
                                    id: "username", name: "username", r#type: "text",
                                    autocomplete: "username", autocapitalize: "none", spellcheck: "false", required: true,
                                }
                            }
                            label { r#for: "password", "Studio 密码" }
                            input {
                                id: "password", name: "password", r#type: "password",
                                autocomplete: "current-password", required: true,
                            }
                            button { class: "studio-button is-primary", r#type: "submit", "登录" }
                        }
                    }
                }
            }
        },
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
                    a { class: "studio-button", href: "/studio/", "返回 Studio" }
                }
            }
        },
    )
}

#[component]
fn StudioBrand() -> Element {
    rsx! {
        div { class: "studio-brand",
            span { class: "studio-brand-mark", aria_hidden: "true", "I" }
            div {
                strong { lang: "en", "{SITE_NAME}" }
                span { lang: "en", "Studio" }
            }
        }
    }
}

pub(super) fn workspace(
    title: &str,
    active: Option<Kind>,
    csrf: &str,
    page: Element,
    local: bool,
    _editing: bool,
) -> String {
    render(
        title,
        rsx! {
            a { class: "skip-link", href: "#main", "跳到工作区" }
            div { class: "studio-shell",
                aside { class: "studio-rail",
                    a { class: "studio-home", href: "/studio/", aria_label: "{SITE_NAME} Studio",
                        StudioBrand {}
                    }
                    nav { class: if local { "studio-nav" } else { "studio-nav studio-nav-cloud" }, aria_label: "写作空间导航",
                        for (kind, icon, label) in [(Kind::Article, Glyph::Article, "文章管理"), (Kind::Short, Glyph::Notes, "短记")] {
                            a {
                                href: kind.list_url(),
                                        aria_current: (Some(kind) == active).then_some("location"),
                                OutlineIcon { icon }
                                span { "{label}" }
                            }
                        }
                        if !local {
                            a { href: "/studio/media", aria_current: (title == "私有图片").then_some("location"),
                                        OutlineIcon { icon: Glyph::Image }
                                span { "私有图片" }
                            }
                            a { href: "/studio/authors", aria_current: (title == "作者头像").then_some("location"),
                                span { "作者头像" }
                            }
                            a { href: "/studio/settings", aria_current: (title == "网站设置").then_some("location"),
                                span { "网站设置" }
                            }
                        }
                    }
                    div { class: "studio-rail-footer", StudioTools { csrf: csrf.to_owned(), local } }
                }
                div { class: "studio-workspace",
                    header { class: "studio-mobile-bar",
                        a { class: "studio-home", href: "/studio/", "{SITE_NAME} Studio" }
                        details { class: "studio-quick-menu",
                            summary { class: "studio-button", "更多" }
                            div { class: "panel glass-surface studio-quick-panel glass-floating",
                                a { class: "studio-back", href: "/studio/", "{SITE_NAME} Studio" }
                                a { class: "studio-back", href: "/studio/articles", "文章管理" }
                                a { class: "studio-back", href: "/studio/shorts", "短记管理" }
                                if !local {
                                    a { class: "studio-back", href: "/studio/media", "私有图片" }
                                    a { class: "studio-back", href: "/studio/authors", "作者头像" }
                                    a { class: "studio-back", href: "/studio/settings", "网站设置" }
                                }
                                StudioTools { csrf: csrf.to_owned(), local }
                            }
                        }
                    }
                    div { id: "studio-workspace-status", class: "studio-workspace-status", role: "status", aria_live: "polite" }
                    p { id: "studio-workspace-error", class: "studio-save-error", role: "alert", hidden: true }
                    main { id: "main", class: "studio-main", tabindex: "-1", {page} }
                    dialog { id: "studio-image-dialog", class: "panel glass-surface studio-image-dialog", aria_label: "私有图片预览",
                        button { class: "studio-button", r#type: "button", "data-close-image": "true", "关闭图片预览" }
                        img { id: "studio-image-dialog-content", alt: "私有图库图片" }
                    }
                    if let Some(script) = studio_script() {
                        script { r#type: "module", src: script }
                    }
                }
            }
        },
    )
}

#[component]
fn StudioTools(csrf: String, local: bool) -> Element {
    rsx! {
        if !local {
            a { class: "studio-back", href: "/",
                "公开阅读"
            }
        }
        form { method: "post", action: "/studio/logout",
            input { r#type: "hidden", name: "csrf", value: "{csrf}" }
            button { class: "studio-button", r#type: "submit", "退出登录" }
        }
    }
}

pub(super) fn draft_list(
    context: ListContext,
    rows: &[DraftListRow],
    total: Option<usize>,
    filter: ArticleFilter<'_>,
) -> Element {
    let kind = context.kind;
    let paged = total.is_none();
    let empty_articles = kind == Kind::Article && total == Some(0);
    let filtering = filter.active() && !empty_articles;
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
        Kind::Short => "短记管理",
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
            a { class: "studio-button", href: "{list_url}#studio-article-query", "清除筛选" }
        }
    };
    rsx! {
        header { class: "studio-page-heading studio-list-masthead",
            h1 { "{heading}" }
            if !empty_articles { {new_draft()} }
        }
        div { class: "studio-manage-layout",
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
                                    href: format!("{list_url}?filter={}#studio-article-query", filter.publication.value()),
                                    "只清除关键词"
                                }
                            }
                        }
                    }
                }
                div { class: "panel glass-surface studio-list-surface glass-frosted",
                    if kind == Kind::Article && !empty_articles {
                        form { class: "studio-title-filter", role: "search", aria_label: "文章筛选",
                            method: "get", action: "{list_url}", "data-current-filter": filter.publication.value(),
                            label { r#for: "studio-article-query", "按标题或摘要筛选" }
                            div { class: "studio-title-filter-controls",
                                input { id: "studio-article-query", name: "q", r#type: "search",
                                    value: "{filter.keyword}", autocomplete: "off", enterkeyhint: "search",
                                }
                                button {
                                    class: "studio-button", r#type: "submit",
                                    name: "filter", value: filter.publication.value(), "筛选"
                                }
                                if filtering && !rows.is_empty() { {clear_filter()} }
                            }
                            div { class: "studio-publication-filters", role: "group", aria_label: "发布状态",
                                for option in PublicationFilter::OPTIONS {
                                    button {
                                        class: if option == filter.publication { "studio-button is-primary" } else { "studio-button" },
                                        r#type: "submit", name: "filter", value: option.value(),
                                        aria_pressed: (option == filter.publication).to_string(),
                                        "{option.label()}"
                                    }
                                }
                            }
                        }
                    }
                    if empty_articles {
                        div { class: "studio-empty",
                            p { "还没有文章草稿。" }
                            {new_draft()}
                        }
                    } else if rows.is_empty() && filtering {
                        div { class: "studio-empty studio-filter-empty",
                            h3 { if paged { "本页没有匹配的文章" } else { "没有匹配的文章" } }
                            p {
                                if paged {
                                    "可翻页继续查找，或清除筛选。"
                                } else if cfg!(not(target_arch = "wasm32")) && filter.publication == PublicationFilter::Published {
                                    "本机 Studio 的文章都是私有草稿。"
                                } else {
                                    "可调整标题或摘要关键词，或更改发布状态。"
                                }
                            }
                            {clear_filter()}
                        }
                    } else if rows.is_empty() && kind == Kind::Article && paged {
                        p { class: "studio-empty", "本页没有文章草稿。" }
                    } else if rows.is_empty() {
                        p { class: "studio-empty", "还没有{kind.label()}草稿。" }
                    } else {
                        div { class: "studio-list-caption", aria_hidden: "true",
                            span { "标题" }
                            span { "发布状态" }
                            span { "最近保存" }
                            span { "操作" }
                        }
                        ul { class: "studio-draft-list",
                            for row in rows {
                                li { class: "studio-draft-row", key: "{row.draft.id}",
                                    div { class: "studio-draft-name",
                                        h3 { a { href: context.edit_url(&row.draft.id), "{row.draft.fields.display_title(kind)}" } }
                                    }
                                    { let (tone, label) = row.publication.badge(kind); rsx! {
                                        span { class: "studio-saved-badge studio-publication-badge", "data-tone": tone, "{label}" }
                                    } }
                                    span { class: "studio-row-time studio-muted",
                                        if kind == Kind::Short {
                                            span { class: "studio-row-time-label", "最近保存 " }
                                        }
                                        SavedTime { at: row.draft.updated_at }
                                    }
                                    a { class: "studio-button", href: context.edit_url(&row.draft.id),
                                        aria_label: format!("编辑 {}", row.draft.fields.display_title(kind)), "编辑"
                                    }
                                }
                            }
                        }
                    }
                }
            }
            if let Some(row) = rows.first() {
                aside { class: "panel glass-surface studio-list-context", aria_labelledby: "studio-first-draft",
                    p { class: "studio-muted", "本页第一项" }
                    h2 { id: "studio-first-draft", "{row.draft.fields.display_title(kind)}" }
                    if !row.draft.fields.summary.is_empty() {
                        p { class: "studio-muted", "{row.draft.fields.summary}" }
                    }
                    a { class: "studio-button", href: context.preview_url(&row.draft.id), "预览已保存版本" }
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
                    href: "{back_href}",
                    span { class: "studio-back-arrow", aria_hidden: "true", "←" }
                    "{back_label}"
                }
                h1 { "{title}" }
            }
            div { class: "studio-editor-commands", {children} }
        }
    }
}

pub(super) struct EditorResources<'a> {
    pub(super) drafts: Option<&'a [Draft]>,
    pub(super) date_locked: bool,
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
        date_locked,
        reading_font,
    } = resources;
    let kind = context.kind;
    let action = if revision.is_some() {
        context.edit_url(id)
    } else {
        context.new_url()
    };
    let title_label = if kind == Kind::Article {
        "文章标题"
    } else {
        "短记标题（可选）"
    };
    let can_publish = cfg!(target_arch = "wasm32") && revision.is_some();
    let (date_label, date_format) = if kind == Kind::Short {
        ("原发布时间（北京时间）", "YYYY-MM-DD HH:MM")
    } else {
        ("原发布日期", "YYYY-MM-DD")
    };
    let choices = draft_choices(drafts, kind, id, fields, revision.is_some(), saved);
    let choices_unavailable = drafts.is_none();
    let saved_message = match kind {
        Kind::Article if cfg!(target_arch = "wasm32") => "草稿已保存到云端。",
        Kind::Article => "草稿已保存到本机。",
        Kind::Short => "草稿已保存。",
    };

    rsx! {
        form { id: "studio-edit-form", class: "studio-edit-grid", method: "post", action: "{action}",
            "data-uncommitted": matches!(saved, SaveState::Error(..)).then_some("true"),
            "data-autosave": (kind == Kind::Article).then_some("true"),
            input { r#type: "hidden", name: "csrf", value: "{csrf}" }
            if let Some(revision) = revision {
                input { r#type: "hidden", name: "revision", value: "{revision}" }
            } else {
                input { r#type: "hidden", name: "draft_id", value: "{id}" }
            }
            DraftHeading {
                title: editor_title(kind, revision.is_some()),
                back_href: context.list_url(),
                back_label: "返回列表",
                if revision.is_some() {
                    a { class: "studio-button", href: context.preview_url(id),
                        "预览已保存版本"
                    }
                }
                button { class: if can_publish { "studio-button" } else { "studio-button is-primary" }, r#type: "submit", "保存草稿" }
                if can_publish {
                    a { class: "studio-button is-primary", href: context.publication_url(id),
                        "管理发布"
                    }
                }
            }
            if let SaveState::Error(_, message) = saved {
                p { class: "studio-save-error studio-edit-error", role: "alert", "保存失败：{message}" }
            }
            section { class: "studio-editor-document", aria_label: "草稿标题与状态",
                div { class: "studio-field",
                    label { class: "studio-document-label", r#for: "draft-title", "{title_label}" }
                    input {
                        id: "draft-title", name: "title", value: "{fields.title}", placeholder: "输入{title_label}",
                        maxlength: "160", required: kind == Kind::Article,
                    }
                }
                if kind == Kind::Article {
                    div { class: "studio-field",
                        label { class: "studio-document-label", r#for: "draft-summary", "摘要（可选）" }
                        textarea { id: "draft-summary", name: "summary", placeholder: "填写摘要（可选）", rows: "2", maxlength: "500", "\n{fields.summary}" }
                    }
                }
                if kind == Kind::Article {
                    p { id: "studio-autosave-status", class: "studio-muted", role: "status", hidden: true }
                }
                div { class: "studio-save-state", role: "status",
                    span { class: "studio-state-dot", aria_hidden: "true" }
                    match saved {
                        SaveState::New => rsx! { span { "尚未保存" } },
                        SaveState::Saved { at, just_saved } => rsx! {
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
            div { class: "studio-edit-layout",
                details { class: "studio-picker-mobile",
                    summary { class: "studio-button", "切换稿件" }
                    div { class: "panel glass-surface studio-picker-sheet glass-floating",
                        DraftNavigation { context: context.clone(), choices: choices.clone(), unavailable: choices_unavailable }
                    }
                }
                section { class: "panel glass-surface studio-editor glass-reading", aria_label: "草稿正文",
                    if live_assets::AVAILABLE {
                        div { class: "studio-live-toolbar",
                            div { id: "studio-live-switch", class: "studio-live-switch", role: "group", aria_label: "编辑视图", hidden: true,
                                button { id: "studio-show-writing", r#type: "button", aria_controls: "studio-writing", aria_pressed: "true", "写作" }
                                button { id: "studio-show-preview", r#type: "button", aria_controls: "studio-live-page", aria_pressed: "false", "预览" }
                            }
                        }
                    }
                    div { id: "studio-editor-panes", class: "studio-editor-panes",
                        "data-private-media": cfg!(target_arch = "wasm32").then_some("true"),
                        div { id: "studio-writing", class: "studio-field studio-markdown-field",
                            label { r#for: "draft-markdown", "正文（Markdown）" }
                            textarea {
                                id: "draft-markdown", name: "markdown", rows: "14", spellcheck: "false", autocomplete: "off",
                                aria_describedby: cfg!(target_arch = "wasm32").then_some("studio-preview-length"),
                                "\n{fields.markdown}"
                            }
                            if cfg!(target_arch = "wasm32") {
                                p { id: "studio-preview-length", class: "studio-muted", "线上试用正文上限 8 KiB。" }
                            }
                        }
                        if live_assets::AVAILABLE {
                            section { id: "studio-live-page", class: "studio-live-page", "data-reading-font": reading_font.key(), aria_labelledby: "studio-live-title", tabindex: "0", hidden: true,
                                header { class: "studio-live-heading",
                                    h2 { id: "studio-live-title", "实时预览" }
                                    p { id: "studio-live-description", class: "studio-muted", "仅预览当前正文" }
                                }
                                p { id: "studio-live-hint", class: "studio-muted", "输入 Markdown 后在这里预览。" }
                                div { id: "studio-live-output", class: "prose markdown-body" }
                            }
                        }
                    }
                    if live_assets::AVAILABLE {
                    }
                }
                aside { class: "studio-editor-context", aria_label: "稿件与文档信息",
                    section { class: "panel glass-surface studio-picker-desktop glass-frosted",
                        h2 { "{kind.label()}稿件" }
                        DraftNavigation { context: context.clone(), choices, unavailable: choices_unavailable }
                    }
                    section { class: "panel glass-surface studio-editor-actions glass-frosted", aria_labelledby: "studio-document-info",
                        h2 { id: "studio-document-info", "文档信息" }
                        div { class: "studio-field",
                            label { r#for: "draft-authors",
                                if kind == Kind::Short { "来自于（可选）" } else { "作者（可选）" }
                            }
                            textarea {
                                id: "draft-authors", name: "author_names", rows: "3", maxlength: "600",
                                aria_describedby: "draft-authors-hint",
                                "{fields.author_input()}"
                            }
                            small { id: "draft-authors-hint", class: "studio-muted", "每行填一位作者，按填写顺序署名。姓名中的标点会保留。" }
                        }
                        div { class: "studio-field",
                            label { r#for: "draft-date", "{date_label}" }
                            input {
                                id: "draft-date", name: "date", maxlength: "16",
                                value: fields.dates.date.as_deref().unwrap_or_default(),
                                placeholder: if date_locked { "使用首次发布时间" } else { date_format },
                                readonly: date_locked, aria_describedby: "draft-date-hint",
                            }
                            small { id: "draft-date-hint", class: "studio-muted",
                                if date_locked { "首次发布后原日期固定，撤回后也会保留。" }
                                else { "留空使用首次发布时间。仅用于显示和排序，不会定时发布。" }
                            }
                        }
                        if kind == Kind::Article {
                            div { class: "studio-field",
                                label { r#for: "draft-updated", "更新日期（可选）" }
                                input {
                                    id: "draft-updated", name: "updated", maxlength: "10",
                                    value: fields.dates.updated.as_deref().unwrap_or_default(),
                                    placeholder: "YYYY-MM-DD",
                                }
                            }
                        }
                    }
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
    let rendered = markdown::render(&draft.fields.markdown, "");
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
            header { class: "studio-preview-heading",
                p { class: "studio-muted", "此预览仅在 Studio 内可见。保存草稿不会更新公开版本。" }
                h2 { "{draft.fields.display_title(kind)}" }
                if !draft.fields.summary.is_empty() {
                    p { class: "studio-preview-summary", "{draft.fields.summary}" }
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

pub(super) fn beijing_time(at: i64) -> Option<DateTime<FixedOffset>> {
    let beijing = FixedOffset::east_opt(8 * 3600).expect("eight hours is a valid UTC offset");
    Some(DateTime::<Utc>::from_timestamp_millis(at)?.with_timezone(&beijing))
}

#[component]
pub(super) fn SavedTime(at: i64, #[props(default)] precise: bool) -> Element {
    let Some(time) = beijing_time(at) else {
        return rsx! { span { "时间未知" } };
    };
    let datetime = time.to_rfc3339();
    let display = time
        .format(if precise {
            "%Y-%m-%d %H:%M:%S"
        } else {
            "%Y-%m-%d %H:%M"
        })
        .to_string();
    rsx! { time { datetime: "{datetime}", title: "北京时间", "{display}" } }
}

#[cfg(target_arch = "wasm32")]
pub(super) fn home_empty(kind: Kind, next: Option<&str>) -> Element {
    let label = kind.label();
    let message = if next.is_some() {
        format!("本页没有可见的{label}。")
    } else {
        format!("暂无已发布的{label}。")
    };
    rsx! {
        if kind == Kind::Article {
            h2 { id: "writing-title", "{message}" }
        } else {
            p { class: "empty-notes", "{message}" }
        }
        if let Some(href) = next {
            a { class: "tap-link feature-read", href: "{href}",
                "浏览下一页{label}" span { aria_hidden: "true", "→" }
            }
        }
    }
}
