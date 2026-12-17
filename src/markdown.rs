//! Turns public Markdown into a narrowly controlled HTML fragment and an optional outline.
use std::{collections::HashMap, fmt};

use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd, html};

// Shared by the editor, Worker and R2 reads. Measure UTF-8 after CRLF
// normalization, independently of form encoding and snapshot JSON escaping.
pub(crate) const MARKDOWN_LIMIT: usize = 1024 * 1024;
pub(crate) const TOO_LONG: &str = "正文超过 1 MiB（UTF-8），请拆分后再保存。";
const TOO_COMPLEX: &str = "Markdown 排版过于复杂，请减少嵌套、表格或标题后重试。";

pub(crate) fn check_source(source: &str) -> Result<(), &'static str> {
    if source.len() > MARKDOWN_LIMIT {
        return Err(TOO_LONG);
    }
    // Bound the parser's first-pass syntax tree before collecting events.
    // In particular, unmatched inline delimiters still allocate nodes.
    const MARKERS: usize = 192 * 1024;
    if source.len() > MARKERS
        && source
            .bytes()
            .filter(|c| {
                matches!(
                    c,
                    b'[' | b']' | b'<' | b'>' | b'*' | b'_' | b'~' | b'|' | b'`' | b'\\'
                )
            })
            .nth(MARKERS)
            .is_some()
    {
        return Err(TOO_COMPLEX);
    }
    Ok(())
}

#[derive(Default)]
struct BoundedHtml(String);

impl fmt::Write for BoundedHtml {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        // Refuse expansion while writing, not after allocating the whole page.
        if self.0.len() + text.len() > 6 * MARKDOWN_LIMIT {
            return Err(fmt::Error);
        }
        self.0.push_str(text);
        Ok(())
    }
}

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

#[cfg(all(target_arch = "wasm32", not(feature = "studio-live-client")))]
impl Markdown {
    pub(crate) fn reserve_images(&mut self, sizes: HashMap<String, (u32, u32)>) {
        use fmt::Write;
        const START: &str = "<img src=\"";
        if sizes.is_empty() {
            return;
        }
        // Only for our rendered public Markdown, which rejects raw HTML.
        // The renderer has already escaped all source URLs, alt and titles.
        let augmented = (|| -> Result<String, fmt::Error> {
            let mut result = BoundedHtml::default();
            let mut rest = self.html.as_str();
            while let Some((prefix, tail)) = rest.split_once(START) {
                let (url, next) = tail.split_once('"').ok_or(fmt::Error)?;
                write!(result, "{prefix}{START}{url}\"")?;
                if let Some((width, height)) = sizes.get(url) {
                    write!(result, " width=\"{width}\" height=\"{height}\"")?;
                }
                rest = next;
            }
            result.write_str(rest)?;
            Ok(result.0)
        })();
        // Sizing is optional; never make an otherwise valid page unreadable.
        if let Ok(html) = augmented {
            self.html = html;
        }
    }
}

fn preview_error(message: &'static str) -> Markdown {
    // Only the renderer's fixed notices are used here, never source HTML.
    Markdown {
        html: message.to_owned(),
        headings: Vec::new(),
    }
}

pub fn render(source: &str, heading_prefix: &str) -> Markdown {
    render_markdown(
        source,
        heading_prefix,
        None,
        true,
        cfg!(target_arch = "wasm32"),
        None,
    )
    .unwrap_or_else(preview_error)
}

#[cfg(all(target_arch = "wasm32", feature = "studio-live-client"))]
pub(crate) fn render_live(source: &str, private_media: bool) -> Markdown {
    render_markdown(source, "studio-live-", None, false, private_media, None)
        .unwrap_or_else(preview_error)
}

#[cfg(all(target_arch = "wasm32", not(feature = "studio-live-client")))]
pub(crate) fn render_public(
    source: &str,
    private_link: &dyn Fn(&str) -> bool,
) -> Result<Markdown, &'static str> {
    render_markdown(source, "", Some(private_link), true, false, None)
}

#[cfg(all(target_arch = "wasm32", not(feature = "studio-live-client")))]
pub(crate) fn render_public_media(
    source: &str,
    heading_prefix: &str,
    private_link: &dyn Fn(&str) -> bool,
    image_url: &mut dyn FnMut(&str) -> Option<String>,
) -> Result<Markdown, &'static str> {
    render_markdown(
        source,
        heading_prefix,
        Some(private_link),
        true,
        false,
        Some(image_url),
    )
}

pub(crate) fn parser(source: &str) -> Parser<'_> {
    Parser::new_ext(
        source,
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_HEADING_ATTRIBUTES,
    )
}

fn render_markdown(
    source: &str,
    heading_prefix: &str,
    publication: Option<&dyn Fn(&str) -> bool>,
    linkify: bool,
    private_media: bool,
    mut image_url: Option<&mut dyn FnMut(&str) -> Option<String>>,
) -> Result<Markdown, &'static str> {
    check_source(source)?;
    let mut input = parser(source);
    let mut output = Vec::new();
    let mut headings = Vec::new();
    // Remember the next free suffix per base rather than rescanning all
    // previous duplicates for every explicit heading ID.
    let mut ids = HashMap::from([
        ("main".to_owned(), 2usize),
        ("contents-title".to_owned(), 2),
        ("article-info-title".to_owned(), 2),
        ("article-copy".to_owned(), 2),
        ("article-copy-result".to_owned(), 2),
        ("article-progress".to_owned(), 2),
    ]);
    let mut links = Vec::new();
    let mut images = Vec::new();

    while let Some(event) = input.next() {
        if output.len() >= 128 * 1024 {
            return Err(TOO_COMPLEX);
        }
        match event {
            Event::Html(_) | Event::InlineHtml(_) => {
                if publication.is_some() {
                    return Err("公开发布暂不支持原始 HTML，请改用 Markdown。");
                }
            }
            Event::Start(Tag::Heading { level, id, .. }) => {
                if headings.len() >= 4096 {
                    return Err(TOO_COMPLEX);
                }
                let level = level.max(HeadingLevel::H2);
                let index = headings.len() + 1;
                let base = id
                    .as_deref()
                    .filter(|id| slug_is_safe(id))
                    .map(str::to_owned)
                    .unwrap_or_else(|| format!("heading-{index}"));
                let candidate = format!("{heading_prefix}{base}");
                let mut id = candidate.clone();
                if let Some(mut suffix) = ids.get(&candidate).copied() {
                    loop {
                        id = format!("{candidate}-{suffix}");
                        suffix += 1;
                        if !ids.contains_key(&id) {
                            break;
                        }
                    }
                    ids.insert(candidate, suffix);
                }
                ids.insert(id.clone(), 2);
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
                output.extend([
                    Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced("rust".into()))),
                    Event::Text(code.into()),
                    Event::End(TagEnd::CodeBlock),
                ]);
            }
            Event::Start(Tag::Link {
                link_type,
                dest_url,
                title,
                id,
            }) => {
                let private = publication.is_some_and(|private_link| private_link(&dest_url));
                if private {
                    return Err("正文包含私有 Studio 链接，请移除后再发布。");
                }
                let keep = linkify && safe_link(&dest_url);
                links.push(keep);
                if keep {
                    // A note lives alongside other Markdown documents on one page.
                    let dest_url = match dest_url.strip_prefix('#') {
                        Some(anchor) if !heading_prefix.is_empty() && publication.is_some() => {
                            format!("#{heading_prefix}{anchor}").into()
                        }
                        _ => dest_url,
                    };
                    output.push(Event::Start(Tag::Link {
                        link_type,
                        dest_url,
                        title,
                        id,
                    }));
                }
            }
            Event::End(TagEnd::Link) => {
                if links.pop() == Some(true) {
                    output.push(event);
                }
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

    let mut result = BoundedHtml::default();
    html::write_html_fmt(&mut result, output.into_iter()).map_err(|_| TOO_COMPLEX)?;
    Ok(Markdown {
        html: result.0,
        headings,
    })
}

pub fn slug_is_safe(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

fn safe_image(url: &str, private_media: bool) -> bool {
    private_media && crate::studio_identifiers::private_media(url).is_some()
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
        let path = match path.split_once('#') {
            Some((path, anchor)) if slug_is_safe(anchor) => path,
            Some(_) => return false,
            None => path,
        };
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
