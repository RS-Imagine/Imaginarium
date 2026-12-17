//! Count the readable article body, not Markdown syntax or UTF-8 bytes.
//! Use one traversal for search, published snapshots and the live editor.
use pulldown_cmark::{Event, Tag, TagEnd};

/// None separates blocks. Inline formatting may split one word across events.
pub(crate) fn visible_text(markdown: &str, mut visit: impl FnMut(Option<&str>)) {
    let mut images = 0usize;
    for event in crate::markdown::parser(markdown) {
        match event {
            // Never include image destinations or alternate text.
            Event::Start(Tag::Image { .. }) => {
                images += 1;
                visit(None);
            }
            Event::End(TagEnd::Image) => {
                images -= 1;
                visit(None);
            }
            _ if images != 0 => {}
            Event::Text(text) | Event::Code(text) => visit(Some(&text)),
            Event::SoftBreak
            | Event::HardBreak
            | Event::Rule
            | Event::Html(_)
            | Event::InlineHtml(_)
            | Event::End(
                TagEnd::Paragraph
                | TagEnd::Heading(_)
                | TagEnd::BlockQuote(_)
                | TagEnd::CodeBlock
                | TagEnd::Item
                | TagEnd::List(_)
                | TagEnd::TableCell
                | TagEnd::TableRow
                | TagEnd::Table,
            ) => visit(None),
            // Do not split continuous text at inline emphasis or link
            // boundaries: 中国**地震**局 is still searchable as 中国地震局.
            _ => {}
        }
    }
}

#[derive(Default)]
struct Counter {
    words: usize,
    in_word: bool,
    apostrophe: bool,
}

impl Counter {
    fn boundary(&mut self) {
        self.in_word = false;
        self.apostrophe = false;
    }

    fn push(&mut self, text: &str) {
        for c in text.chars() {
            match c {
                // Ideographic zero, unified and compatibility ideographs,
                // including the supplementary-plane CJK extensions.
                '\u{3007}'
                | '\u{3400}'..='\u{4dbf}'
                | '\u{4e00}'..='\u{9fff}'
                | '\u{f900}'..='\u{faff}'
                | '\u{20000}'..='\u{2a6df}'
                | '\u{2a700}'..='\u{2ee5f}'
                | '\u{2f800}'..='\u{2fa1f}'
                | '\u{30000}'..='\u{3347f}' => {
                    self.words += 1;
                    self.boundary();
                }
                // An internal apostrophe (don't) and combining accents
                // don't add words. Other punctuation is a separator.
                '\'' | '’' if self.in_word && !self.apostrophe => self.apostrophe = true,
                '\u{300}'..='\u{36f}' => {}
                _ if c.is_alphanumeric() => {
                    self.words += usize::from(!self.in_word);
                    self.in_word = true;
                    self.apostrophe = false;
                }
                _ => self.boundary(),
            }
        }
    }
}

#[cfg(not(feature = "studio-live-client"))]
pub(crate) fn from_plain_text(text: &str) -> usize {
    let mut count = Counter::default();
    count.push(text);
    count.words
}

// Only call after the shared size and parser-complexity checks.
pub(crate) fn from_markdown(markdown: &str) -> usize {
    let mut count = Counter::default();
    visible_text(markdown, |chunk| match chunk {
        Some(text) => count.push(text),
        None => count.boundary(),
    });
    count.words
}

pub(crate) fn editor_label(markdown: &str) -> String {
    if crate::markdown::check_source(markdown).is_err() {
        return "字数 —".to_owned();
    }
    format!("字数 {}", format_number(from_markdown(markdown)))
}

pub(crate) fn format_number(n: usize) -> String {
    let digits = n.to_string();
    let mut label = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            label.push(',');
        }
        label.push(c);
    }
    label
}
