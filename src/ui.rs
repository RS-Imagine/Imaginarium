//! Dioxus document shell and page layouts. Content and theme values live in their own modules.
use crate::content::{
    ABOUT_MARKDOWN, ABOUT_TITLE, ABOUT_URL, ARTICLES_URL, Article, SITE_INTRO, SITE_NAME,
    SITE_NAME_LANG,
};
use crate::{
    markdown,
    notes::{PublishedShort, SHORTS_URL, calendar_url, permalink},
    studio::site::SiteSettings,
};
use dioxus::prelude::*;

pub fn document_shell(document: String) -> String {
    format!("<!doctype html>\n<html lang=\"zh-CN\">{document}</html>\n")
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
    #[props(default)] calendar_clock: bool,
    #[props(default)] reader_shell: bool,
    #[props(default)] rss: bool,
    #[props(default)] list_marker: bool,
    canonical: Option<String>,
    children: Element,
) -> Element {
    let document_title = match title.as_deref() {
        Some(title) => format!("{title} · {}", site.title),
        None => site.title.clone(),
    };
    use_context_provider(|| site.clone());
    let language = (site.title == SITE_NAME).then_some(SITE_NAME_LANG);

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
                    link { rel: "icon", r#type: "image/png", sizes: "32x32", href: "/site-icon/32.png?v={id}" }
                    link { rel: "apple-touch-icon", sizes: "180x180", href: "/site-icon/180.png?v={id}" }
                    link { rel: "manifest", href: "/site-icon/manifest.webmanifest?v={id}" }
                }
                link { rel: "stylesheet", href: "/theme.css" }
                if list_marker { link { rel: "stylesheet", href: crate::theme::LIST_MARKER_PATH } }
                if let Some(path) = canonical.filter(|path| !path.is_empty()) {
                    link { rel: "canonical", href: "{path}" }
                }
                if route == ABOUT_URL {
                    meta { property: "og:title", content: ABOUT_TITLE }
                    meta { property: "og:description", content: "{site.description}" }
                    meta { property: "og:type", content: "website" }
                }
                if rss { link { rel: "alternate", r#type: "application/rss+xml", title: "{site.title}", href: "/feed.xml" } }
                if reader_shell || route == SHORTS_URL || route.starts_with("/shorts/page/") {
                    script { r#type: "module", src: "/reader/shell/start.js" }
                }
                if calendar_clock {
                    script { r#type: "module", src: "/reader/calendar-clock/start.js" }
                }
            }
            body { class: "glass-app reader-site", "data-reading-font": site.reading_font.key(),
                a { class: "skip-link", href: "#main", "跳到正文" }
                header { class: "frame workspace-header",
                    a { class: "tap-link workspace-brand", lang: language, href: "/", "{site.title}" }
                }
                Masthead { route, list_marker, site: site.clone() }
                if reader_shell {
                    div { id: "view-status", role: "status", aria_atomic: "true" }
                }
                main { id: "main", class: "frame", tabindex: "-1", {children} }
                if !site.footer.is_empty() {
                    footer { class: "frame site-footer", "{site.footer}" }
                }
            }
        }
    }
}

#[component]
fn Masthead(route: String, list_marker: bool, site: SiteSettings) -> Element {
    reader_masthead(
        &route,
        "/",
        &[
            ("/", Glyph::Home, "首页"),
            (ARTICLES_URL, Glyph::Article, "文章"),
            (SHORTS_URL, Glyph::Notes, "短记"),
            (ABOUT_URL, Glyph::About, "关于"),
        ],
        !matches!(route.as_str(), "/" | ARTICLES_URL | ABOUT_URL),
        list_marker,
        &site,
    )
}

pub(crate) fn reader_masthead(
    route: &str,
    home: &str,
    destinations: &[(&str, Glyph, &str)],
    show_intro: bool,
    list_marker: bool,
    site: &SiteSettings,
) -> Element {
    let language = (site.title == SITE_NAME).then_some(SITE_NAME_LANG);
    let initial = site.title.chars().next().unwrap_or('I');
    let current = |section: &str| {
        if route == section {
            Some("page")
        } else if section != home && route.starts_with(section) {
            Some("location")
        } else {
            None
        }
    };

    rsx! {
        header { class: "masthead",
            a { class: "wordmark tap-link", lang: language, href: home, aria_label: "{site.title}",
                span { class: "brand-mark", aria_hidden: "true", "{initial}" }
                span { class: "site-name", "{site.title}" }
            }
            nav { class: "primary-nav reader-glass-nav", aria_label: "主导航",
                span { class: "glass-track", hidden: true, aria_hidden: "true" }
                for &(path, icon, label) in destinations {
                    a {
                        class: "tap-link", href: path, aria_label: label, title: label,
                        aria_current: current(path),
                        if list_marker && route == path {
                            span { class: "list-marker", hidden: true, aria_hidden: "true" }
                        }
                        OutlineIcon { icon }
                        span { class: "nav-label", "{label}" }
                    }
                }
            }
            if show_intro {
                p { class: "sidebar-intro", "{site.description}" }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Glyph {
    Home,
    Article,
    Notes,
    About,
    Calendar,
    Image,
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
pub fn PageHeading(title: String, summary: &'static str) -> Element {
    rsx! {
        header { class: "page-heading",
            h1 { "{title}" }
            p { class: "page-summary", "{summary}" }
        }
    }
}

#[component]
pub fn Home(articles: Vec<&'static Article>, recent_notes: Vec<PublishedShort>) -> Element {
    let month = recent_notes
        .first()
        .map(|note| calendar_url(note.date.date(), false));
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
                    AboutEntry {}
                }
                div { class: "reader-stack home-writing",
                    section { class: "panel glass-surface feature-panel glass-lifted glass-glint-track", aria_labelledby: "writing-title", id: "writing",
                        if let Some(article) = articles.first() {
                            p { class: "section-label feature-kicker",
                                OutlineIcon { icon: Glyph::Article }
                                "最近发布"
                            }
                            h2 { id: "writing-title", class: "feature-title",
                                a { href: article.url, "{article.title}" }
                            }
                            p { class: "feature-summary", "{article.summary}" }
                            Byline { example: article.example, label: article.date, datetime: article.date.to_owned(), authors: article.authors }
                            a { class: "tap-link feature-read", href: article.url,
                                "阅读全文"
                                span { aria_hidden: "true", "→" }
                            }
                        } else {
                            h2 { id: "writing-title", "还没有文章。" }
                        }
                    }
                    if articles.len() > 1 {
                        section { class: "panel glass-surface more-articles glass-frosted", aria_labelledby: "more-writing",
                            div { class: "panel-heading",
                                h2 { id: "more-writing", "更多文章" }
                                a { class: "tap-link", href: ARTICLES_URL, "全部文章 →" }
                            }
                            ul { class: "article-list",
                                for article in articles.iter().copied().skip(1).take(4) {
                                    li { key: "{article.url}", ArticleCard { article } }
                                }
                            }
                        }
                    }
                }
                aside { class: "reader-context reader-stack home-context",
                    section { class: "panel glass-surface home-short glass-sheen", aria_labelledby: "latest-short-title",
                        div { class: "panel-heading",
                            h2 { id: "latest-short-title", "近期短记" }
                            a { class: "tap-link", href: SHORTS_URL, "全部短记 →" }
                        }
                        if recent_notes.is_empty() {
                            p { class: "empty-notes", "还没有短记。" }
                        }
                        for note in recent_notes {
                            {
                                let stamp = note.date.format("%Y-%m-%dT%H:%M:00+08:00").to_string();
                                let excerpt = note.short.markdown.lines().find(|line| !line.trim().is_empty()).unwrap_or_default();
                                rsx! {
                                    div { class: "short-preview",
                                        Byline { example: note.short.example, label: note.short.beijing_time,
                                            datetime: stamp, authors: note.short.authors }
                                        a { class: "tap-link short-preview-link", href: permalink(note.short.slug),
                                            if let Some(title) = note.short.title {
                                                strong { "{title}" }
                                            }
                                            span { "{excerpt}" }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    if let Some(month_url) = month {
                        a { class: "panel glass-surface tap-link context-link", href: month_url,
                            OutlineIcon { icon: Glyph::Calendar }
                            "按月份浏览短记"
                            span { aria_hidden: "true", "→" }
                        }
                    }
                }
            }
        }
    }
}

#[component]
pub(crate) fn AboutEntry() -> Element {
    rsx! {
        a { class: "tap-link about-entry", href: ABOUT_URL,
            OutlineIcon { icon: Glyph::About }
            "更多关于本站"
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

#[component]
pub fn About() -> Element {
    let body = markdown::render(ABOUT_MARKDOWN, "");
    rsx! {
        div { class: "reader-columns",
            article { class: "panel glass-surface article-reading about-reading glass-reading glass-frosted", aria_labelledby: "about-title",
                div { class: "article-inner",
                    h1 { id: "about-title", "{ABOUT_TITLE}" }
                    div { class: "prose markdown-body article-prose", dangerous_inner_html: body.html }
                }
            }
            SiteContext {}
        }
    }
}

#[component]
pub fn ArticleList(articles: Vec<&'static Article>) -> Element {
    let index = rsx! {
        section { class: "panel glass-surface article-index", aria_labelledby: "all-articles",
            div { class: "panel-heading",
                h1 { id: "all-articles", "文章" }
                span { class: "item-count", "共 {articles.len()} 篇" }
            }
            if articles.is_empty() {
                p { class: "article-index-empty", "还没有发布的文章。" }
            }
            for group in articles.chunk_by(|a, b| article_month(a) == article_month(b)) {
                {
                    let month = article_month(group[0]);
                    let (year, number) = month.rsplit_once('-').expect("validated article month");
                    let number = number.trim_start_matches('0');
                    rsx! {
                        section { key: "{month}", class: "article-month", aria_labelledby: "archive-{month}",
                            h2 { id: "archive-{month}", "{year} 年 {number} 月" }
                            ol { class: "article-archive-list", role: "list",
                                for &article in group {
                                    li { key: "{article.url}", ArticleArchiveEntry { article } }
                                }
                            }
                        }
                    }
                }
            }
        }
    };
    rsx! {
        div { class: "reader-columns",
            {index}
            SiteContext { about_link: true }
        }
    }
}

fn article_month(article: &Article) -> &str {
    // The static build validates article dates and sorts them before rendering.
    article
        .date
        .rsplit_once('-')
        .expect("validated article date")
        .0
}

#[component]
fn ArticleArchiveEntry(article: &'static Article) -> Element {
    let id = article.url.trim_matches('/').replace('/', "-");
    let title_id = format!("{id}-title");
    let date_id = format!("{id}-date");
    let short_date = &article.date[article.date.len() - 5..];
    rsx! {
        a {
            class: "article-archive-link", href: article.url,
            aria_labelledby: "{title_id}", aria_describedby: "{date_id}",
            time { id: "{date_id}", datetime: article.date, title: article.date, "{short_date}" }
            div {
                h3 { id: "{title_id}", "{article.title}" }
                if !article.authors.is_empty() || article.example {
                    div { class: "byline",
                        AuthorList { authors: article.authors }
                        if article.example { span { class: "example-label", "示例" } }
                    }
                }
            }
        }
    }
}

#[component]
fn ArticleCard(article: &'static Article) -> Element {
    let byline = rsx! {
        Byline { example: article.example, label: article.date, datetime: article.date.to_owned(), authors: article.authors }
    };
    article_card_link(article.url, article.title, article.summary, byline, false)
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
            div { class: "article-card-details",
                if has_summary {
                    p { id: "{summary_id}", "{summary}" }
                }
                {byline}
            }
            span { class: "article-arrow", aria_hidden: "true", "→" }
        }
    }
}

#[component]
fn AuthorList(authors: &'static [&'static str], #[props(default)] show_initials: bool) -> Element {
    rsx! {
        if !authors.is_empty() {
            span { class: "author-list",
                for name in authors {
                    {
                        let chip = rsx! { span { class: "author-chip", "{name}" } };
                        if show_initials && let Some(initial) = name.trim_start().chars().next() {
                            rsx! {
                                span { class: "author-credit",
                                    span { class: "author-initial", aria_hidden: "true", "{initial}" }
                                    {chip}
                                }
                            }
                        } else {
                            chip
                        }
                    }
                }
            }
        }
    }
}

#[component]
pub fn Byline(
    example: bool,
    label: &'static str,
    datetime: String,
    authors: &'static [&'static str],
    #[props(default)] time_link: Option<String>,
    #[props(default)] show_initials: bool,
) -> Element {
    rsx! {
        div { class: "byline",
            AuthorList { authors, show_initials }
            if let Some(href) = time_link {
                a { class: "tap-link note-permalink", href, aria_label: "{label}，永久链接", title: "永久链接",
                    time { datetime: "{datetime}", "{label}" }
                }
            } else {
                time { datetime: "{datetime}", "{label}" }
            }
            if example { span { class: "example-label", "示例" } }
        }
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
                OutlineIcon { icon: Glyph::Article }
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
    list_url: &str,
    back_label: &str,
) -> Element {
    rsx! {
        article { class: "panel glass-surface article-reading glass-reading",
            div { class: "article-inner",
                a { class: "tap-link read-back", href: "{list_url}",
                    span { aria_hidden: "true", "←" }
                    "{back_label}"
                }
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
                } else {
                    div { class: "prose markdown-body article-prose", dangerous_inner_html: markdown.html.as_str() }
                }
                footer { class: "article-footer",
                    a { class: "tap-link return-link", href: "{list_url}",
                        span { aria_hidden: "true", "←" }
                        "返回文章列表"
                    }
                }
            }
        }
    }
}

#[component]
pub fn ArticlePage(article: &'static Article) -> Element {
    let markdown = markdown::render(article.markdown, "");
    let authors = article.authors.join("、");
    let byline = rsx! {
        Byline {
            example: article.example, label: article.date, datetime: article.date.to_owned(),
            authors: article.authors, show_initials: true,
        }
    };
    article_layout(
        article_reading(
            article.title,
            article.summary,
            byline,
            &markdown,
            ARTICLES_URL,
            "返回列表",
        ),
        &markdown.headings,
        &authors,
        rsx! { time { datetime: article.date, "{article.date}" } },
    )
}

pub(crate) fn article_layout(
    body: Element,
    headings: &[markdown::Heading],
    authors: &str,
    published: Element,
) -> Element {
    rsx! {
        div { class: "reader-columns article-layout",
            {body}
            aside { class: "reader-context reader-stack article-context", aria_label: "文章信息",
                if !headings.is_empty() {
                    nav { class: "panel glass-surface contents", aria_labelledby: "contents-title",
                        h2 { id: "contents-title", tabindex: "-1", "文章目录" }
                        {article_contents(headings)}
                    }
                }
                section { class: "panel glass-surface article-info", aria_labelledby: "article-info-title",
                    h2 { id: "article-info-title", "关于这篇文章" }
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
                    }
                }
            }
        }
    }
}
