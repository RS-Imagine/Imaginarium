//! Dioxus document shell and page layouts. Content and theme values live in their own modules.
use crate::{
    content::{ABOUT_TITLE, ABOUT_URL, ARTICLES_URL, SITE_NAME, SITE_NAME_LANG},
    markdown,
    notes::SHORTS_URL,
    studio::site::{ReadingFont, SiteSettings},
};
use dioxus::prelude::*;

pub fn document_shell(theme: &str, document: String) -> String {
    format!("<!doctype html>\n<html lang=\"zh-CN\" data-theme=\"{theme}\">{document}</html>\n")
}

// Both documents reference the same published variants. The reader alone
// owns the installable app manifest and its public start URL.
pub(crate) fn site_icon_links(id: &str, swap: bool) -> Element {
    rsx! {
        link { rel: "icon", r#type: "image/png", sizes: "32x32", href: "/site-icon/32.png?v={id}" }
        if !swap {
            link { rel: "apple-touch-icon", sizes: "180x180", href: "/site-icon/180.png?v={id}" }
        }
    }
}

pub(crate) fn reading_font_link(font: ReadingFont) -> Element {
    let href = format!("{}/reading-{}.css", env!("READER_ASSET_BASE"), font.key());
    rsx! { link { rel: "stylesheet", href } }
}

pub(crate) fn brand_mark(class: &str, icon: Option<&str>, title: &str) -> Element {
    let initial = title.chars().next().unwrap_or('I');
    rsx! {
        span { class, aria_hidden: "true",
            if let Some(id) = icon {
                img { src: "/site-icon/180.png?v={id}", alt: "" }
            } else {
                "{initial}"
            }
        }
    }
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

#[component]
pub(crate) fn ThemeToggle() -> Element {
    rsx! {
        button {
            class: "theme-toggle glass-surface glass-lifted glass-glint-track",
            r#type: "button", "popovertarget": "theme-panel", aria_label: "切换外观",
            OutlineIcon { icon: Glyph::Sun }
            OutlineIcon { icon: Glyph::Moon }
            span { class: "nav-label", "外观" }
        }
    }
}

#[component]
pub(crate) fn ThemePanel() -> Element {
    rsx! {
        div {
            id: "theme-panel", "popover": "auto", role: "group", aria_label: "切换外观",
            class: "glass-surface glass-floating glass-glint-track",
            for (mode, label, icon) in [("system", "跟随系统", Glyph::System), ("light", "浅色", Glyph::Sun), ("dark", "深色", Glyph::Moon)] {
                button { r#type: "button", "data-theme-choice": mode,
                    OutlineIcon { icon }
                    "{label}"
                }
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
            {navigation("主导航", "reader-dock", &items, &actions, list_marker)}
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
fn ListMarker() -> Element {
    rsx! { span { class: "list-marker", hidden: true, aria_hidden: "true" } }
}

pub(crate) struct NavItem<'a> {
    pub href: &'a str,
    pub icon: Glyph,
    pub label: &'a str,
    pub name: &'a str,
    pub current: Option<&'static str>,
}

/// The dock and the rail are the same landmark. Keep real URLs for readers
/// without Wasm, and expose the full name even when only an icon fits.
pub(crate) fn navigation(
    label: &str,
    class: &str,
    items: &[NavItem<'_>],
    actions: &[NavItem<'_>],
    list_marker: bool,
) -> Element {
    // Without native popovers every destination stays directly reachable.
    let count = items.len() + actions.len();
    let link = |item: &NavItem<'_>| {
        rsx! {
            a {
                class: "tap-link", href: "{item.href}", aria_label: "{item.name}", title: "{item.name}",
                aria_current: item.current,
                if list_marker && item.current == Some("page") {
                    ListMarker {}
                }
                OutlineIcon { icon: item.icon }
                span { class: "nav-label", "{item.label}" }
            }
        }
    };
    rsx! {
        nav { class: "primary-nav reader-glass-nav {class}", aria_label: "{label}", "data-items": "{count}",
            span { class: "glass-track", hidden: true, aria_hidden: "true" }
            for item in items {
                {link(item)}
            }
            if let [action] = actions {
                // Keep the shortcut outside the direct-child lens track.
                div { class: "dock-more glass-surface glass-lifted glass-glint-track",
                    a {
                        class: "tap-link", href: "{action.href}", aria_label: "{action.label}",
                        title: "{action.name}", aria_current: action.current,
                        OutlineIcon { icon: action.icon }
                    }
                }
            } else if !actions.is_empty() {
                button {
                    class: "dock-more glass-surface glass-lifted glass-glint-track",
                    r#type: "button", aria_label: "更多", title: "更多",
                    "popovertarget": "dock-actions",
                    span { aria_hidden: "true" }
                }
                div {
                    class: "dock-actions glass-surface glass-floating glass-glint-track",
                    id: "dock-actions", "popover": "auto",
                    for action in actions {
                        {link(action)}
                    }
                }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Glyph {
    Home,
    Sun,
    Moon,
    System,
    Search,
    Clear,
    Contents,
    ToTop,
    Article,
    Notes,
    About,
    Calendar,
    Rss,
    Image,
    Settings,
    Read,
    LogOut,
}

#[component]
pub fn OutlineIcon(icon: Glyph) -> Element {
    rsx! {
        svg {
            class: "ui-icon", view_box: "0 0 24 24", fill: "none", stroke: "currentColor",
            stroke_width: "1.75", stroke_linecap: "round", stroke_linejoin: "round",
            "aria-hidden": "true",
            match icon {
                Glyph::Home => rsx! {
                    rect { x: "3.5", y: "3.5", width: "6.5", height: "6.5", rx: "1.5" }
                    rect { x: "14", y: "3.5", width: "6.5", height: "6.5", rx: "1.5" }
                    rect { x: "3.5", y: "14", width: "6.5", height: "6.5", rx: "1.5" }
                    rect { x: "14", y: "14", width: "6.5", height: "6.5", rx: "1.5" }
                },
                Glyph::Sun => rsx! {
                    circle { cx: "12", cy: "12", r: "4.25" }
                    path { d: "M12 2v2m0 16v2M2 12h2m16 0h2M5 5l1.5 1.5m11 11L19 19M5 19l1.5-1.5m11-11L19 5" }
                },
                Glyph::Moon => rsx! {
                    path { d: "M20.5 14.3A9 9 0 0 1 9.7 3.5a9 9 0 1 0 10.8 10.8Z" }
                },
                Glyph::System => rsx! {
                    rect { x: "2.5", y: "4.5", width: "19", height: "13", rx: "2.5" }
                    path { d: "M12 17.5V21m-4 0h8" }
                },
                Glyph::Search => rsx! {
                    circle { cx: "10.5", cy: "10.5", r: "6.75" }
                    path { d: "M15.5 15.5 21 21" }
                },
                Glyph::Clear => rsx! {
                    circle { cx: "12", cy: "12", r: "9" }
                    path { d: "m9 9 6 6m0-6-6 6" }
                },
                Glyph::Contents => rsx! {
                    path { d: "M9 5.5h11M9 12h11M9 18.5h11" }
                    path { d: "M4 5.5h.1M4 12h.1M4 18.5h.1", stroke_width: "3" }
                },
                Glyph::ToTop => rsx! {
                    path { d: "M5 4h14M6 14l6-6 6 6M12 8v12" }
                },
                Glyph::Article => rsx! {
                    path { d: "M7 3.5h7l4 4V19a1.5 1.5 0 0 1-1.5 1.5h-10A1.5 1.5 0 0 1 5 19V5a1.5 1.5 0 0 1 2-1.5Z" }
                    path { d: "M13.5 3.5V8H18M8 12h7M8 16h5" }
                },
                Glyph::Notes => rsx! {
                    path { d: "M6 4.5h12A2.5 2.5 0 0 1 20.5 7v8a2.5 2.5 0 0 1-2.5 2.5h-6l-4.5 3v-3H6A2.5 2.5 0 0 1 3.5 15V7A2.5 2.5 0 0 1 6 4.5Z" }
                    path { d: "M7.5 9h9m-9 4h6" }
                },
                Glyph::About => rsx! {
                    circle { cx: "12", cy: "8", r: "3.5" }
                    path { d: "M5.5 20v-1a4.5 4.5 0 0 1 4.5-4.5h4a4.5 4.5 0 0 1 4.5 4.5v1" }
                },
                Glyph::Calendar => rsx! {
                    rect { x: "3.5", y: "5.5", width: "17", height: "15", rx: "2" }
                    path { d: "M8 3.5v4m8-4v4m-12.5 3h17m-13 5h2m4 0h2" }
                },
                Glyph::Rss => rsx! {
                    circle { cx: "5.5", cy: "18.5", r: "1.5", fill: "currentColor", stroke: "none" }
                    path { d: "M4.5 11A8.5 8.5 0 0 1 13 19.5M4.5 4.5a15 15 0 0 1 15 15" }
                },
                Glyph::Settings => rsx! {
                    path { d: "M3 7h3m5 0h10M3 17h10m5 0h3" }
                    circle { cx: "8.5", cy: "7", r: "2.5" }
                    circle { cx: "15.5", cy: "17", r: "2.5" }
                },
                Glyph::Read => rsx! {
                    path { d: "M12 6C9 4 6 4 2.5 5v14c3.5-1 6.5-1 9.5 1 3-2 6-2 9.5-1V5c-3.5-1-6.5-1-9.5 1v14" }
                },
                Glyph::LogOut => rsx! {
                    path { d: "M10 4H5a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h5M9 12h12m-4-4 4 4-4 4" }
                },
                Glyph::Image => rsx! {
                    rect { x: "3.5", y: "3.5", width: "17", height: "17", rx: "3" }
                    circle { cx: "8.25", cy: "8.5", r: "1.25" }
                    path { d: "m4 16 5-4 3 3 3-3 5 5" }
                },
            }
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

pub(crate) fn article_card_link(
    href: &str,
    title: &str,
    summary: &str,
    byline: Element,
    on_index: bool,
) -> Element {
    let id = href.trim_matches('/').replace('/', "-");
    let title_id = format!("{id}-title");
    let summary_id = format!("{id}-summary");
    let has_summary = !summary.trim().is_empty();
    rsx! {
        a {
            class: "article-link", href: "{href}",
            aria_labelledby: "{title_id}", aria_describedby: has_summary.then_some(summary_id.as_str()),
            if on_index {
                h2 { id: "{title_id}", "{title}" }
            } else {
                h3 { id: "{title_id}", "{title}" }
            }
            if has_summary {
                p { id: "{summary_id}", "{summary}" }
            }
            span { class: "article-arrow", aria_hidden: "true", "→" }
        }
        {byline}
    }
}

fn article_contents(headings: &[markdown::Heading]) -> Element {
    rsx! {
        ul { role: "list",
            for heading in headings {
                li {
                    a {
                        class: "tap-link", href: "#{heading.id}",
                        "data-heading-level": (heading.level as u8).to_string(),
                        "{heading.label}"
                    }
                }
            }
        }
    }
}

pub(crate) fn compact_article_contents(headings: &[markdown::Heading]) -> Element {
    rsx! {
        details { class: "compact-contents contents",
            summary { class: "tap-link",
                OutlineIcon { icon: Glyph::Contents }
                "文章目录"
            }
            {article_contents(headings)}
        }
    }
}

pub(crate) fn article_reading(
    title: &str,
    summary: &str,
    byline: Element,
    markdown: &markdown::Markdown,
    cover: Option<(Element, &str)>,
    list_url: &str,
    back_label: &str,
) -> Element {
    let (photo, body) = match cover {
        Some((image, rest)) => (Some(image), rest),
        None => (None, markdown.html.as_str()),
    };
    rsx! {
        article { class: "panel glass-surface article-reading glass-reading",
            div { class: "article-inner",
                a { class: "tap-link read-back", href: "{list_url}",
                    span { aria_hidden: "true", "←" }
                    "{back_label}"
                }
                {photo}
                header { class: "article-headline",
                    h1 { "{title}" }
                    if !summary.trim().is_empty() {
                        p { class: "article-deck", "{summary}" }
                    }
                    {byline}
                    if !markdown.headings.is_empty() {
                        a { class: "skip-link outline-jump", href: "#contents-title", "跳到文章目录" }
                        {compact_article_contents(&markdown.headings)}
                    }
                }
                if markdown.html.trim().is_empty() {
                    p { class: "page-summary", "正文为空。" }
                } else if !body.trim().is_empty() {
                    div { class: "prose markdown-body article-prose", dangerous_inner_html: body }
                }
                footer { class: "article-footer",
                    a { class: "tap-link reader-button", href: "{list_url}",
                        span { aria_hidden: "true", "←" }
                        "返回文章列表"
                    }
                }
            }
        }
    }
}

pub(crate) fn article_layout(
    body: Element,
    headings: &[markdown::Heading],
    authors: &str,
    published: Element,
    words: &str,
) -> Element {
    rsx! {
        div { class: "reader-columns article-layout",
            {body}
            aside { class: "reader-context reader-stack article-context", aria_label: "文章信息",
                if !headings.is_empty() {
                    nav {
                        class: "panel glass-surface contents", id: "article_outline",
                        "popover": "auto", aria_labelledby: "contents-title",
                        div { class: "contents-header",
                            h2 { id: "contents-title", tabindex: "-1", "文章目录" }
                            button {
                                class: "tap-link reader-button", r#type: "button",
                                "popovertarget": "article_outline", "popovertargetaction": "hide",
                                aria_label: "关闭文章目录", autofocus: true,
                                OutlineIcon { icon: Glyph::Clear }
                            }
                        }
                        {article_contents(headings)}
                    }
                }
                section { class: "panel glass-surface article-info", aria_labelledby: "article-info-title",
                    div { class: "article-tools",
                        h2 { id: "article-info-title", "关于这篇文章" }
                        button { r#type: "button", class: "tap-link reader-button", id: "article-copy", hidden: true, "复制链接" }
                    }
                    span { id: "article-copy-result", role: "status" }
                    dl {
                        if !authors.is_empty() {
                            div {
                                dt { "署名" }
                                dd { "{authors}" }
                            }
                        }
                        div {
                            dt { "发布日期" }
                            dd { {published} }
                        }
                        div {
                            dt { "字数" }
                            dd { "{words}" }
                        }
                        div { id: "article-progress", hidden: true,
                            dt { "阅读进度" }
                            dd { "0%" }
                        }
                    }
                }
            }
        }
        div { class: "reading-actions", id: "reading_actions", "data-hidden": "",
            if !headings.is_empty() {
                button {
                    class: "tap-link reader-button", r#type: "button", "popovertarget": "article_outline",
                    aria_label: "打开文章目录", title: "文章目录",
                    OutlineIcon { icon: Glyph::Contents }
                }
            }
            a { class: "tap-link reader-button", href: "#", title: "回到顶部", aria_label: "回到顶部",
                OutlineIcon { icon: Glyph::ToTop }
            }
        }
    }
}
