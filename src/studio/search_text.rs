//! Search the reader-visible text of a validated public Markdown snapshot.
//! The caller must enforce publication visibility and bound source size before
//! indexing. This module never looks up or serves data itself.

use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use serde::{Deserialize, Serialize};

/// Store this with the snapshot (or under the same immutable version key).
/// A missing field on an older record is distinct from an empty body.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(transparent)]
pub(crate) struct SearchText(String);

impl SearchText {
    pub(crate) fn from_public_markdown(markdown: &str) -> Self {
        // Keep in step with markdown::render_public; unsupported extensions
        // should be searchable as the literal text that the reader sees.
        let options = Options::ENABLE_TABLES
            | Options::ENABLE_STRIKETHROUGH
            | Options::ENABLE_HEADING_ATTRIBUTES;
        let mut out = PlainText::default();
        let mut images = 0usize;
        for event in Parser::new_ext(markdown, options) {
            match event {
                // The public renderer currently rejects images. Do not index a
                // destination or alternate text from a non-public image.
                Event::Start(Tag::Image { .. }) => {
                    images += 1;
                    out.gap();
                }
                Event::End(TagEnd::Image) => {
                    images -= 1;
                    out.gap();
                }
                _ if images != 0 => {}
                Event::Text(text) | Event::Code(text) => out.push(&text),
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
                ) => out.gap(),
                // Do not split continuous text at inline emphasis or link
                // boundaries: 中国**地震**局 is still searchable as 中国地震局.
                _ => {}
            }
        }
        Self(out.value)
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) fn excerpt(&self, limit: usize) -> String {
        let mut chars = self.0.chars();
        let mut excerpt: String = chars.by_ref().take(limit).collect();
        if chars.next().is_some() {
            excerpt.push('…');
        }
        excerpt
    }

    #[cfg(test)]
    pub(crate) fn matches(&self, query: &Query) -> bool {
        fold(&self.0).contains(&query.0)
    }

    /// Up to 36 chars before and 76 chars after the first match, preserving
    /// the public text's case. Render this as text, never as HTML.
    pub(crate) fn snippet(&self, query: &Query) -> Option<String> {
        let start = fold(&self.0).find(&query.0)?;
        let end = start + query.0.len();
        // Match offsets are bytes in the folded copy; they cannot be used to
        // slice the original (e.g. İ expands when lowercased).
        let (mut byte, mut first) = (0, None);
        for (index, ch) in self.0.chars().enumerate() {
            byte += ch.to_lowercase().map(char::len_utf8).sum::<usize>();
            if first.is_none() && byte > start {
                first = Some(index);
            }
            if byte >= end {
                let left = first?.saturating_sub(36usize);
                let right = index + 1 + 76;
                let mut text = String::new();
                if left != 0 {
                    text.push('…');
                }
                let mut window = self.0.chars().skip(left);
                text.extend(window.by_ref().take(right - left));
                if window.next().is_some() {
                    text.push('…');
                }
                return Some(text);
            }
        }
        None
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Query(String);

impl Query {
    /// Literal case-insensitive substring matching after whitespace
    /// normalization. The HTTP caller still validates length/control chars.
    pub(crate) fn new(input: &str) -> Option<Self> {
        let mut out = PlainText::default();
        out.push(input);
        (!out.value.is_empty()).then(|| Self(fold(&out.value)))
    }

    /// Match one title or summary; do not concatenate fields.
    pub(crate) fn matches(&self, field: &str) -> bool {
        let mut out = PlainText::default();
        out.push(field);
        fold(&out.value).contains(&self.0)
    }
}

fn fold(input: &str) -> String {
    // Per-scalar Unicode lowercasing gives deterministic offsets. This is
    // not fuzzy matching, transliteration, or Unicode normalization.
    input.chars().flat_map(char::to_lowercase).collect()
}

#[derive(Default)]
struct PlainText {
    value: String,
    gap: bool,
}

impl PlainText {
    fn gap(&mut self) {
        self.gap = !self.value.is_empty();
    }

    fn push(&mut self, input: &str) {
        for ch in input.chars() {
            if ch.is_whitespace() || ch.is_control() {
                self.gap();
            } else {
                if std::mem::take(&mut self.gap) {
                    self.value.push(' ');
                }
                self.value.push(ch);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_reader_text_including_chinese_inline_formatting_tables_and_code() {
        let markdown = concat!(
            "# 中国**地震**局 {#custom-anchor}\n\n",
            "河西走廊 &amp; 震源机制。\n有软换行。  \n有硬换行。\n\n",
            "| 部署 | 命令 |\n| --- | --- |\n| 本地模式 | `cargo CHECK` |\n\n",
            "```rust artifact-identifier\nlet value = 42;\n```\n",
        );
        let text = SearchText::from_public_markdown(markdown);
        for query in [
            "中国地震局 河西走廊",
            "河西走廊   &　震源机制。",
            "有软换行。 有硬换行。",
            "部署 命令 本地模式 cargo check",
            "LET value = 42;",
        ] {
            assert!(text.matches(&Query::new(query).unwrap()), "{query}");
        }
        for query in [
            "中国 地震 局",
            "本地模式cargo",
            "custom-anchor",
            "artifact-identifier",
        ] {
            assert!(!text.matches(&Query::new(query).unwrap()), "{query}");
        }
    }

    #[test]
    fn does_not_search_raw_markup_or_hidden_link_and_image_metadata() {
        let text = SearchText::from_public_markdown(
            "[公开文字][example] ![私图说明](/private.png)\n\n[example]: /hidden-path \"hidden-title\"\n\n<!-- hidden-comment -->\n\n<span data-secret=\"hidden-attribute\">可见文字</span>",
        );
        for query in ["公开文字", "可见文字"] {
            assert!(text.matches(&Query::new(query).unwrap()));
        }
        for query in [
            "example",
            "private.png",
            "私图说明",
            "hidden-",
            "data-secret",
        ] {
            assert!(!text.matches(&Query::new(query).unwrap()), "{query}");
        }
        // An explicit autolink is visible text, unlike a hidden destination.
        let autolink = SearchText::from_public_markdown("<https://example.net/visible>");
        assert!(autolink.matches(&Query::new("/visible").unwrap()));
    }

    #[test]
    fn unicode_snippet_keeps_visible_case_and_never_slices_through_a_code_point() {
        let text = SearchText::from_public_markdown(&format!(
            "{}İSTANBUL😀震源 {}",
            "词".repeat(90),
            "文".repeat(100),
        ));
        let query = Query::new("i\u{307}stanbul😀震源").unwrap();
        assert!(text.matches(&query));
        let snippet = text.snippet(&query).unwrap();
        assert!(snippet.starts_with('…') && snippet.ends_with('…'));
        assert!(snippet.contains("İSTANBUL😀震源"));
        assert!(snippet.chars().count() < 130);
        assert_eq!(
            SearchText::from_public_markdown("前İ后").snippet(&Query::new("\u{307}").unwrap()),
            Some("前İ后".into())
        );
        assert!(text.snippet(&Query::new("无匹配").unwrap()).is_none());
    }

    #[test]
    fn wire_round_trip_is_plain_text_and_title_and_summary_are_separate() {
        let text = SearchText::from_public_markdown("# A **title**\n\nline\nsecond");
        let wire = serde_json::to_string(&text).unwrap();
        assert_eq!(wire, "\"A title line second\"");
        assert_eq!(serde_json::from_str::<SearchText>(&wire).unwrap(), text);
        assert_eq!(SearchText::from_public_markdown("").0, "");
        let query = Query::new(" BUILD   WITH  ").unwrap();
        assert!(query.matches("build\twith Rust"));
        assert!(!query.matches("build"));
        assert!(!query.matches("with Rust"));
        assert!(Query::new("　\n ").is_none());
    }
}
