//! Turns public Markdown into a narrowly controlled HTML fragment and an optional outline.
use std::{collections::HashMap, fmt};

mod highlight;
use crate::markdown_links;
use linkify::{LinkFinder, LinkKind};
use pulldown_cmark::{
    Alignment, CodeBlockKind, CowStr, Event, HeadingLevel, LinkType, Options, Parser, Tag, TagEnd,
    TextMergeStream, html,
};

use crate::markdown_limits::TOO_COMPLEX;
pub(crate) use crate::markdown_limits::{MARKDOWN_LIMIT, check_source};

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

#[cfg(all(target_arch = "wasm32", feature = "studio-worker"))]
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

// Keep generated IDs clear of Studio controls in live and saved previews.
pub(crate) fn preview(source: &str, private_media: bool) -> Markdown {
    render_markdown(source, "md-preview-", None, private_media, None).unwrap_or_else(preview_error)
}

#[cfg(all(target_arch = "wasm32", feature = "studio-worker"))]
pub(crate) fn render_public(
    source: &str,
    private_link: &dyn Fn(&str) -> bool,
) -> Result<Markdown, &'static str> {
    render_markdown(source, "", Some(private_link), false, None)
}

#[cfg(all(target_arch = "wasm32", feature = "studio-worker"))]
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
        false,
        Some(image_url),
    )
}

pub(crate) fn parser(source: &str) -> Parser<'_> {
    Parser::new_ext(
        source,
        Options::ENABLE_TABLES
            | Options::ENABLE_TASKLISTS
            | Options::ENABLE_GFM
            | Options::ENABLE_STRIKETHROUGH
            | Options::ENABLE_HEADING_ATTRIBUTES,
    )
}

type ImageUrl<'a> = dyn FnMut(&str) -> Option<String> + 'a;

fn render_markdown(
    source: &str,
    heading_prefix: &str,
    publication: Option<&dyn Fn(&str) -> bool>,
    private_media: bool,
    mut image_url: Option<&mut ImageUrl<'_>>,
) -> Result<Markdown, &'static str> {
    check_source(source)?;
    let input = TextMergeStream::new(parser(source));
    let mut finder = LinkFinder::new();
    finder.url_must_have_scheme(false);
    let mut alignments = Vec::new();
    let (mut header, mut column) = (false, 0);
    let mut language = None;
    let mut highlight_budget = 8192;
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

    for event in input {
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
                    .filter(|id| markdown_links::anchor(id))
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
            Event::Start(Tag::CodeBlock(kind)) => {
                let lang = match &kind {
                    CodeBlockKind::Fenced(info) => info.split_whitespace().next().unwrap_or(""),
                    CodeBlockKind::Indented => "",
                };
                // Only a short identifier can become a class. Never copy attributes.
                let lang = if lang.len() <= 32
                    && lang
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"+#-_".contains(&b))
                {
                    lang.to_ascii_lowercase()
                } else {
                    String::new()
                };
                let lang = highlight::canonical(&lang);
                language = Some(lang.to_owned());
                output.push(Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(
                    lang.to_owned().into(),
                ))));
            }
            Event::End(TagEnd::CodeBlock) => {
                language = None;
                output.push(event);
            }
            Event::Text(text) => {
                if let Some(lang) = &language {
                    highlight::emit(&mut output, lang, text, &mut highlight_budget);
                } else if images.is_empty() && links.is_empty() {
                    autolink(&mut output, &finder, text, publication)?;
                } else {
                    output.push(Event::Text(text));
                }
            }
            Event::Start(Tag::Table(columns)) => {
                alignments = columns;
                output.push(Event::Html(
                    r#"<div class="md-table" role="region" aria-label="表格" tabindex="0">"#.into(),
                ));
                output.push(Event::Start(Tag::Table(Vec::new())));
            }
            Event::End(TagEnd::Table) => {
                output.push(event);
                output.push(Event::Html("</div>\n".into()));
            }
            Event::Start(Tag::TableHead | Tag::TableRow) => {
                column = 0;
                header = matches!(event, Event::Start(Tag::TableHead));
                output.push(event);
            }
            // pulldown's inline style attributes are blocked by our CSP.
            // Emit only static tags here; cell contents follow the usual escaping.
            Event::Start(Tag::TableCell) => {
                let tag = match (header, alignments.get(column)) {
                    (true, Some(Alignment::Center)) => r#"<th scope="col" class="md-center">"#,
                    (true, Some(Alignment::Right)) => r#"<th scope="col" class="md-right">"#,
                    (true, _) => r#"<th scope="col">"#,
                    (false, Some(Alignment::Center)) => r#"<td class="md-center">"#,
                    (false, Some(Alignment::Right)) => r#"<td class="md-right">"#,
                    (false, _) => "<td>",
                };
                column += 1;
                output.push(Event::Html(tag.into()));
            }
            Event::End(TagEnd::TableCell) => {
                output.push(Event::Html(if header { "</th>" } else { "</td>" }.into()));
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
                let keep = if link_type == LinkType::Email {
                    markdown_links::email(&dest_url)
                } else {
                    markdown_links::safe(&dest_url)
                };
                links.push(keep);
                if keep {
                    // A note lives alongside other Markdown documents on one page.
                    let dest_url = match dest_url.strip_prefix('#') {
                        Some(anchor) if !heading_prefix.is_empty() => {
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
                            return Err("公开正文只支持 Studio 上传的图片。");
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

fn safe_image(url: &str, private_media: bool) -> bool {
    private_media && crate::studio_identifiers::private_media(url).is_some()
}

// Only run over ordinary merged text, never code, image alt text or link labels.
// Keep the original text even if a candidate fails destination policy.
fn autolink<'a>(
    output: &mut Vec<Event<'a>>,
    finder: &LinkFinder,
    text: CowStr<'a>,
    publication: Option<&dyn Fn(&str) -> bool>,
) -> Result<(), &'static str> {
    // linkify accepts Unicode paths, including Chinese sentence punctuation.
    // Split at prose boundaries while retaining byte offsets into the original.
    const BREAKS: &[char] = &[
        '。', '，', '；', '！', '？', '、', '：', '（', '）', '【', '】', '《', '》', '“', '”',
        '「', '」',
    ];
    let mut end = 0;
    let mut offset = 0;
    for part in text.split_inclusive(BREAKS) {
        let base = offset;
        offset += part.len();
        if !part.contains(['.', '@', ':']) {
            continue;
        }
        for link in finder.links(part.trim_end_matches(BREAKS)) {
            let label = link.as_str();
            let start = base + link.start();
            let url = match link.kind() {
                LinkKind::Email => format!("mailto:{label}"),
                _ if label
                    .get(..4)
                    .is_some_and(|s| s.eq_ignore_ascii_case("www.")) =>
                {
                    format!("https://{label}")
                }
                _ if label.contains("://") => label.to_owned(),
                _ => continue,
            };
            if !markdown_links::safe(&url) || publication.is_some_and(|private| private(&url)) {
                continue;
            }
            if output.len() >= 128 * 1024 {
                return Err(TOO_COMPLEX);
            }
            if end < start {
                output.push(Event::Text(text[end..start].to_owned().into()));
            }
            output.extend([
                Event::Start(Tag::Link {
                    link_type: LinkType::Autolink,
                    dest_url: url.into(),
                    title: "".into(),
                    id: "".into(),
                }),
                Event::Text(label.to_owned().into()),
                Event::End(TagEnd::Link),
            ]);
            end = base + link.end();
        }
    }
    if end == 0 {
        output.push(Event::Text(text));
    } else if end < text.len() {
        output.push(Event::Text(text[end..].to_owned().into()));
    }
    Ok(())
}
