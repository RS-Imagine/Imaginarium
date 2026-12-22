//! Public document, navigation composition and reader-only panels. Never loads storage.
pub(crate) mod article;
pub(crate) mod calendar;
pub(crate) mod photo;
use crate::{
    content::{ABOUT_TITLE, ABOUT_URL, ARTICLES_URL, SITE_NAME, SITE_NAME_LANG},
    notes::SHORTS_URL,
    site::SiteSettings,
    chrome::{brand_mark, reading_font_link, site_icon_links},
};
use dioxus::prelude::*;
use imaginarium_ui::{Glyph, ListMarker, NavItem, OutlineIcon, ThemePanel, ThemeToggle, navigation};
pub fn document_shell(theme: &str, document: String) -> String {
    format!("<!doctype html>\n<html lang=\"zh-CN\" data-theme=\"{theme}\">{document}</html>\n")
}

#[derive(Clone, Copy, Default)]
pub(crate) struct ReaderView {
    pub(crate) theme: &'static str,
    pub(crate) preload_wasm: bool,
    pub(crate) list_marker: bool,
    pub(crate) swap: bool,
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn render(
    title: &str,
    route: &str,
    page: Element,
    share: Option<SharePreview>,
    view: ReaderView,
    site: &SiteSettings,
) -> String {
    document_shell(
        view.theme,
        dioxus_ssr::render_element(rsx! {
                Document {
                    route: route.to_owned(),
                    title: title.to_owned(),
                    site: site.clone(),
                    canonical: route.to_owned(),
                    rss: true,
                    list_marker: view.list_marker,
                    preload_wasm: view.preload_wasm,
                    reader_shell: !route.is_empty(),
                    swap: view.swap,
                    share,
                    {page}
                }
        }),
    )
}

#[derive(Clone, PartialEq)]
pub struct SharePreview {
    pub url: String,
    pub summary: String,
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn list_marker_for(path: &str, query: Option<&str>) -> bool {
    query.is_none() && matches!(path, ARTICLES_URL | SHORTS_URL)
}

#[component]
pub(crate) fn Document(
    share: Option<SharePreview>,
    route: String,
    title: Option<String>,
    site: SiteSettings,
    #[props(default)] reader_shell: bool,
    #[props(default)] preload_wasm: bool,
    #[props(default)] swap: bool,
    #[props(default)] rss: bool,
    #[props(default)] list_marker: bool,
    canonical: Option<String>,
    children: Element,
) -> Element {
    const ASSETS: &str = env!("READER_ASSET_BASE");
    let document_title = match title.as_deref() {
        // Site sections share the configured title, including when the shell
        // swaps them in place. Keep a distinct title for permalinks and errors.
        Some(title) if share.is_some() || route.is_empty() => format!("{title} · {}", site.title),
        _ => site.title.clone(),
    };
    use_context_provider(|| site.clone());
    let language = (site.title == SITE_NAME).then_some(SITE_NAME_LANG);
    // A detail page reveals its copy button and progress row during startup.
    // Keep its existing paint order rather than moving already visible text.
    let article = share.is_some();
    let has_footer = !route.is_empty() && !site.footer.is_empty();

    rsx! {
        Fragment {
            head {
                meta { charset: "utf-8" }
                meta { name: "viewport", content: "width=device-width, initial-scale=1, viewport-fit=cover" }
                if let (Some(preview), Some(heading)) = (share.as_ref(), title.as_deref()) {
                    meta { property: "og:type", content: "article" }
                    meta { property: "og:url", content: "{preview.url}" }
                    meta { property: "og:title", content: "{heading}" }
                    meta { name: "twitter:card", content: "summary" }
                    meta { name: "twitter:title", content: "{heading}" }
                    if !preview.summary.trim().is_empty() {
                        meta { name: "description", content: "{preview.summary}" }
                        meta { property: "og:description", content: "{preview.summary}" }
                        meta { name: "twitter:description", content: "{preview.summary}" }
                    }
                } else {
                    meta { name: "description", content: "{site.description}" }
                }
                meta { property: "og:site_name", content: "{site.title}" }
                title { "{document_title}" }
                if let Some(id) = &site.icon_id {
                    {site_icon_links(id, swap)}
                    if !swap {
                        link { rel: "manifest", href: "/site-icon/manifest.webmanifest?v={id}" }
                    }
                }
                if !swap {
                    link { rel: "stylesheet", href: "{ASSETS}/theme.css" }
                    if article {
                        {reading_font_link(site.reading_font)}
                    }
                    if reader_shell || list_marker {
                        link {
                            id: "reader-list-style", rel: "stylesheet", href: format!("{ASSETS}{}", crate::theme::LIST_MARKER_PATH),
                            media: if list_marker { "all" } else { "not all" }
                        }
                    }
                }
                if let Some(path) = canonical.filter(|path| !path.is_empty()) {
                    link { rel: "canonical", href: "{path}" }
                }
                if route == ABOUT_URL {
                    meta { property: "og:title", content: ABOUT_TITLE }
                    meta { property: "og:description", content: "{site.description}" }
                    meta { property: "og:type", content: "website" }
                }
                if rss && !swap { link { rel: "alternate", r#type: "application/rss+xml", title: "{site.title}", href: "/feed.xml" } }
                if reader_shell && !swap {
                    link { rel: "modulepreload", href: "{ASSETS}/reader/shell/shell.js" }
                    if preload_wasm {
                        link {
                            rel: "preload", href: "{ASSETS}/reader/shell/shell_bg.wasm",
                            "as": "fetch", r#type: "application/wasm", crossorigin: "anonymous",
                            media: "(scripting: enabled)",
                        }
                    }
                    script { r#type: "module", src: "{ASSETS}/reader/shell/start.js" }
                }
            }
            body { class: "glass-app reader-site", "data-reading-font": site.reading_font.key(),
                if swap {
                    // The mounted shell only adopts these two pieces of chrome.
                    header { class: "masthead",
                        if list_marker { nav { class: "primary-nav", ListMarker {} } }
                        {sidebar_intro(&route, &site)}
                    }
                } else {
                    a { class: "skip-link", href: "#main", "跳到正文" }
                    header { class: "frame workspace-header",
                        a { class: "tap-link workspace-brand", lang: language, href: "/",
                            {brand_mark("brand-mark", site.icon_id.as_deref(), &site.title)}
                            span { class: "site-name", "{site.title}" }
                        }
                        if reader_shell { ReaderTools {} }
                    }
                    Masthead { route, list_marker, reader_shell, site: site.clone() }
                }
                if reader_shell {
                    div { id: "view-status", role: "status", aria_atomic: "true" }
                    if !swap {
                        ThemePanel {}
                        SearchDialog {}
                    }
                }
                main { id: "main", class: "frame", tabindex: "-1", {children} }
                if !swap {
                    if has_footer {
                        footer { class: "frame site-footer", "{site.footer}" }
                    }
                    // Only @font-face rules: let the styled page paint in its
                    // fallback face first, even when scripting is unavailable.
                    if !article {
                        {reading_font_link(site.reading_font)}
                    }
                }
            }
        }
    }
}

#[component]
fn ReaderTools() -> Element {
    rsx! {
        div { class: "reader-tools",
            ThemeToggle {}
            a {
                href: "/search/", class: "tap-link search-entry", "data-reader-search-open": "",
                aria_label: "搜索文章", aria_haspopup: "dialog", aria_controls: "reader-search-dialog",
                aria_keyshortcuts: "Control+k Meta+k",
                OutlineIcon { icon: Glyph::Search }
                span { "搜索" }
            }
        }
    }
}

// Keep this outside the replaceable reader content. The real search URL is
// still available to readers without Wasm and to modified link clicks.
#[component]
fn SearchDialog() -> Element {
    rsx! {
        dialog {
            id: "reader-search-dialog", aria_label: "搜索文章",
            class: "glass-surface glass-floating glass-glint-track",
            form { id: "reader-search-form", role: "search", method: "get", action: "/search/",
                button { r#type: "submit", aria_label: "搜索", OutlineIcon { icon: Glyph::Search } }
                input {
                    id: "reader-search-input", name: "q", r#type: "search", maxlength: "64",
                    aria_label: "搜索文章标题、摘要或正文", aria_controls: "reader-search-results",
                    aria_describedby: "reader-search-status",
                    placeholder: "搜索文章", autocomplete: "off", autocapitalize: "none",
                    autofocus: true, enterkeyhint: "search",
                }
                button { r#type: "button", "data-reader-search-clear": "", aria_label: "清空搜索",
                    OutlineIcon { icon: Glyph::Clear }
                }
                button { r#type: "button", "data-reader-search-close": "", "取消" }
            }
            div { class: "search-tray",
                div { class: "search-scroll",
                    p { id: "reader-search-status", role: "status", aria_live: "polite", aria_atomic: "true" }
                    div { id: "reader-search-results", role: "region", aria_label: "搜索结果" }
                }
            }
        }
    }
}

#[component]
fn Masthead(route: String, list_marker: bool, reader_shell: bool, site: SiteSettings) -> Element {
    let language = (site.title == SITE_NAME).then_some(SITE_NAME_LANG);
    let item = |(href, icon, label)| {
        let current = if route == href {
            Some("page")
        } else if (href != "/" && route.starts_with(href))
            || (href == ARTICLES_URL && route.starts_with("/post/author/"))
        {
            Some("location")
        } else {
            None
        };
        NavItem {
            href,
            icon,
            label,
            name: label,
            current,
        }
    };
    let items = [
        ("/", Glyph::Home, "首页"),
        (ARTICLES_URL, Glyph::Article, "文章"),
        (SHORTS_URL, Glyph::Notes, "短记"),
    ]
    .map(item);
    let actions = [
        (ABOUT_URL, Glyph::About, "关于"),
        ("/archive/", Glyph::Calendar, "归档"),
    ]
    .map(item);
    rsx! {
        header { class: "masthead",
            a { class: "wordmark tap-link", lang: language, href: "/", aria_label: "{site.title}",
                {brand_mark("brand-mark", site.icon_id.as_deref(), &site.title)}
                span { class: "site-name", "{site.title}" }
            }
            {navigation("主导航", "reader-dock", &items, &actions, list_marker, "dock-actions", "更多")}
            if reader_shell { ReaderTools {} }
            {sidebar_intro(&route, &site)}
        }
    }
}

fn sidebar_intro(route: &str, site: &SiteSettings) -> Element {
    rsx! {
        if !matches!(route, "/" | ARTICLES_URL | ABOUT_URL) {
            p { class: "sidebar-intro", "{site.description}" }
        }
    }
}

#[component]
pub(crate) fn AboutEntry(#[props(default)] shortcuts: bool) -> Element {
    let class = if shortcuts {
        "tap-link about-entry reader-button"
    } else {
        "tap-link about-entry"
    };
    let link = |href: &str, icon: Glyph, label: &str| {
        rsx! {
            a { class, href: "{href}", OutlineIcon { icon } "{label}" }
        }
    };
    let about = link(ABOUT_URL, Glyph::About, "更多关于本站");
    if !shortcuts {
        return about;
    }
    rsx! {
        div { class: "home-actions",
            {about}
            {link("/feed.xml", Glyph::Rss, "订阅 RSS")}
            {link("/archive/", Glyph::Calendar, "文章归档")}
        }
    }
}

#[component]
pub(crate) fn SiteContext(#[props(default)] about_link: bool) -> Element {
    let site = try_consume_context::<SiteSettings>().unwrap_or_default();
    let language = (site.title == SITE_NAME).then_some(SITE_NAME_LANG);
    rsx! {
        aside { class: "panel glass-surface site-context", aria_labelledby: "site-context-title",
            h2 { id: "site-context-title", lang: language, "{site.title}" }
            p { class: "page-summary", "{site.description}" }
            if about_link { AboutEntry {} }
        }
    }
}
