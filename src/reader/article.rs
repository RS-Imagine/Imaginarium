//! Public article card, table of contents, reading view and contextual rail.
use imaginarium_ui::{Glyph, OutlineIcon};
use crate::markdown;
use dioxus::prelude::*;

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
        imaginarium_ui::PaneLayout { class: "reader-columns article-layout",
            {body}
            imaginarium_ui::SupportingPane { class: "reader-context reader-stack article-context", label: "文章信息",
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
