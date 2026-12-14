//! Turns public Markdown into a narrowly controlled HTML fragment and an optional outline.
use std::collections::HashSet;

use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd, html};

#[derive(PartialEq, Debug)]
pub struct Heading {
    pub id: String,
    pub label: String,
    pub level: HeadingLevel,
}

pub struct Markdown {
    pub html: String,
    pub headings: Vec<Heading>,
}

pub fn render(source: &str, heading_prefix: &str) -> Markdown {
    render_markdown(
        source,
        heading_prefix,
        None,
        true,
        cfg!(target_arch = "wasm32"),
        None,
        false,
    )
    .expect("draft Markdown renders without publication checks")
}

#[cfg(all(target_arch = "wasm32", feature = "studio-live-client"))]
pub(crate) fn render_live(source: &str, private_media: bool) -> Markdown {
    render_markdown(
        source,
        "studio-live-",
        None,
        false,
        private_media,
        None,
        false,
    )
    .expect("live Markdown renders without publication checks")
}

#[cfg(all(target_arch = "wasm32", not(feature = "studio-live-client")))]
pub(crate) fn render_public(
    source: &str,
    private_link: &dyn Fn(&str) -> bool,
) -> Result<Markdown, &'static str> {
    render_markdown(source, "", Some(private_link), true, false, None, false)
}

/// Render a read-only rehearsal without any image or raw HTML network loads.
/// Publication validation is unchanged for native readers.
#[cfg(all(target_arch = "wasm32", not(feature = "studio-live-client")))]
pub(crate) fn render_public_without_images(
    source: &str,
    private_link: &dyn Fn(&str) -> bool,
) -> Result<Markdown, &'static str> {
    render_markdown(source, "", Some(private_link), true, false, None, true)
}

#[cfg(all(target_arch = "wasm32", not(feature = "studio-live-client")))]
pub(crate) fn render_public_rehearsal_media(
    source: &str,
    private_link: &dyn Fn(&str) -> bool,
    image_url: &mut dyn FnMut(&str) -> Option<String>,
) -> Result<Markdown, &'static str> {
    render_markdown(
        source,
        "",
        Some(private_link),
        true,
        false,
        Some(image_url),
        true,
    )
}

#[cfg(all(target_arch = "wasm32", not(feature = "studio-live-client")))]
pub(crate) fn render_public_media(
    source: &str,
    private_link: &dyn Fn(&str) -> bool,
    image_url: &mut dyn FnMut(&str) -> Option<String>,
) -> Result<Markdown, &'static str> {
    render_markdown(
        source,
        "",
        Some(private_link),
        true,
        false,
        Some(image_url),
        false,
    )
}

fn render_markdown(
    source: &str,
    heading_prefix: &str,
    publication: Option<&dyn Fn(&str) -> bool>,
    linkify: bool,
    private_media: bool,
    mut image_url: Option<&mut dyn FnMut(&str) -> Option<String>>,
    without_images: bool,
) -> Result<Markdown, &'static str> {
    let options =
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_HEADING_ATTRIBUTES;
    let mut input = Parser::new_ext(source, options);
    let mut output = Vec::new();
    let mut headings = Vec::new();
    let mut ids = HashSet::from([
        "main".to_owned(),
        "contents-title".to_owned(),
        "article-info-title".to_owned(),
    ]);
    let mut links = Vec::new();
    let mut images = Vec::new();

    while let Some(event) = input.next() {
        match event {
            Event::Html(raw) | Event::InlineHtml(raw) if without_images => {
                // Retain the source text, not markup. Even malformed tags
                // cannot fall through to the HTML-writing event.
                output.push(Event::Text(raw));
            }
            Event::Html(_) | Event::InlineHtml(_) => {
                if publication.is_some() {
                    return Err("公开发布暂不支持原始 HTML，请改用 Markdown。");
                }
            }
            Event::Start(Tag::Heading { level, id, .. }) => {
                let level = level.max(HeadingLevel::H2);
                let index = headings.len() + 1;
                let base = id
                    .as_deref()
                    .filter(|id| slug_is_safe(id))
                    .map(str::to_owned)
                    .unwrap_or_else(|| format!("heading-{index}"));
                let candidate = format!("{heading_prefix}{base}");
                let mut id = candidate.clone();
                let mut suffix = 2;
                while !ids.insert(id.clone()) {
                    id = format!("{candidate}-{suffix}");
                    suffix += 1;
                }
                headings.push(Heading {
                    id: id.clone(),
                    label: String::new(),
                    level,
                });
                output.push(Event::Start(Tag::Heading {
                    level,
                    id: Some(id.into()),
                    classes: Vec::new(),
                    attrs: Vec::new(),
                }));
            }
            Event::End(TagEnd::Heading(level)) => {
                output.push(Event::End(TagEnd::Heading(level.max(HeadingLevel::H2))));
            }
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(info)))
                if info
                    .split_whitespace()
                    .next()
                    .is_some_and(|lang| matches!(lang, "rust" | "rs")) =>
            {
                let mut code = String::new();
                for line in input.by_ref() {
                    match line {
                        Event::Text(text) => code.push_str(&text),
                        Event::End(TagEnd::CodeBlock) => break,
                        _ => {}
                    }
                }
                if let Some(highlighted) = rust_code(&code) {
                    output.push(Event::Html(highlighted.into()));
                } else {
                    output.extend([
                        Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced("rust".into()))),
                        Event::Text(code.into()),
                        Event::End(TagEnd::CodeBlock),
                    ]);
                }
            }
            Event::Start(Tag::Link { ref dest_url, .. }) => {
                let private = publication.is_some_and(|private_link| private_link(dest_url));
                if private && !without_images {
                    return Err("正文包含私有 Studio 链接，请移除后再发布。");
                }
                let keep = !private && linkify && safe_link(dest_url);
                links.push(keep);
                if keep {
                    output.push(event);
                }
            }
            Event::End(TagEnd::Link) => {
                if links.pop() == Some(true) {
                    output.push(event);
                }
            }
            Event::Start(Tag::Image { .. }) if without_images && image_url.is_none() => {
                output.push(Event::Text(hidden_image(&mut input).into()));
            }
            Event::Start(Tag::Image {
                link_type,
                dest_url,
                title,
                id,
            }) => {
                let destination = match (publication.is_some(), image_url.as_deref_mut()) {
                    (true, Some(map)) => match map(&dest_url) {
                        Some(path) => Some(path.into()),
                        None if without_images => {
                            output.push(Event::Text(hidden_image(&mut input).into()));
                            continue;
                        }
                        None => {
                            return Err(
                                "公开正文只支持 Studio 上传的图片，每篇最多引用 12 张不同图片。",
                            );
                        }
                    },
                    (true, None) => return Err("此处不支持发布图片。"),
                    (false, _) if safe_image(&dest_url, private_media) => Some(dest_url),
                    _ => None,
                };
                images.push(destination.is_some());
                if let Some(dest_url) = destination {
                    output.push(Event::Start(Tag::Image {
                        link_type,
                        dest_url,
                        title,
                        id,
                    }));
                }
            }
            Event::End(TagEnd::Image) => {
                if images.pop() == Some(true) {
                    output.push(event);
                }
            }
            _ => output.push(event),
        }
    }

    // Outline labels share the exact text rendered by the corresponding heading.
    let mut labels = output
        .split(|event| matches!(event, Event::End(TagEnd::Heading(_))))
        .filter_map(|events| {
            let start = events
                .iter()
                .position(|event| matches!(event, Event::Start(Tag::Heading { .. })))?;
            Some(
                events[start..]
                    .iter()
                    .filter_map(|event| match event {
                        Event::Text(text) | Event::Code(text) => Some(text.as_ref()),
                        Event::SoftBreak | Event::HardBreak => Some(" "),
                        _ => None,
                    })
                    .collect::<String>(),
            )
        });
    for heading in &mut headings {
        heading.label = labels
            .next()
            .filter(|label| !label.trim().is_empty())
            .unwrap_or_else(|| "章节".to_owned());
    }

    let mut result = String::new();
    html::push_html(&mut result, output.into_iter());
    Ok(Markdown {
        html: result,
        headings,
    })
}

fn hidden_image<'a>(events: &mut impl Iterator<Item = Event<'a>>) -> String {
    let mut remaining = 160;
    let mut depth = 1;
    let mut label = String::new();
    for event in events {
        let text = match event {
            Event::Start(Tag::Image { .. }) => {
                depth += 1;
                continue;
            }
            Event::End(TagEnd::Image) => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
                continue;
            }
            Event::Text(text) | Event::Code(text) => text,
            Event::SoftBreak | Event::HardBreak => " ".into(),
            _ => continue,
        };
        for ch in text.chars().filter(|ch| !ch.is_control()).take(remaining) {
            label.push(ch);
            remaining -= 1;
        }
    }
    let label = label.trim();
    if label.is_empty() {
        "［图片未加载］".to_owned()
    } else {
        format!("［图片未加载：{label}］")
    }
}

pub fn slug_is_safe(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

fn safe_image(url: &str, private_media: bool) -> bool {
    if private_media && crate::studio_identifiers::private_media(url).is_some() {
        return true;
    }
    crate::content::PUBLIC_IMAGES
        .iter()
        .any(|(path, _)| *path == url)
}

fn safe_link(url: &str) -> bool {
    if url
        .chars()
        .any(|c| c.is_whitespace() || c.is_control() || c == '\\')
    {
        return false;
    }
    if let Some(anchor) = url.strip_prefix('#') {
        return slug_is_safe(anchor);
    }
    if let Some(path) = url.strip_prefix('/') {
        return path.split('/').enumerate().all(|(index, part)| {
            slug_is_safe(part) || (part.is_empty() && (index > 0 || path.is_empty()))
        }) && !path.contains("//")
            && !url.starts_with("//");
    }
    ["https://", "http://"].iter().any(|prefix| {
        url.strip_prefix(prefix).is_some_and(|tail| {
            let host = tail.split(['/', '#', '?']).next().unwrap_or_default();
            !host.is_empty() && !host.contains('@')
        })
    })
}

// The hosted preview escapes and preserves Rust blocks without loading a syntax database per isolate.
#[cfg(target_arch = "wasm32")]
fn rust_code(_: &str) -> Option<String> {
    None
}
