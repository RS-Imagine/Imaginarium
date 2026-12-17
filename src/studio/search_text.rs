//! Search the reader-visible text of a validated public Markdown snapshot.
//! The caller must enforce publication visibility and bound source size before
//! indexing. This module never looks up or serves data itself.

use serde::{Deserialize, Serialize};

/// Store this with the snapshot (or under the same immutable version key).
/// A missing field on an older record is distinct from an empty body.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(transparent)]
pub(crate) struct SearchText(String);

impl SearchText {
    pub(crate) fn from_public_markdown(markdown: &str) -> Self {
        let mut out = PlainText::default();
        crate::word_count::visible_text(markdown, |chunk| match chunk {
            Some(text) => out.push(text),
            None => out.gap(),
        });
        Self(out.value)
    }

    pub(crate) fn words(&self) -> usize {
        crate::word_count::from_plain_text(&self.0)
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
