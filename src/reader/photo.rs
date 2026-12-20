//! Pure linked photo cards shared by the public reader's responsive layouts.
use crate::ui::{Glyph, OutlineIcon};
use dioxus::prelude::*;

pub(crate) enum PhotoKind {
    Article,
    Short,
}

/// Both viewport layouts render a single, linked cover. The author is its
/// sibling: keyboard focus, text selection and author links remain independent.
pub(crate) fn photo_nook(
    src: &str,
    href: &str,
    heading: &str,
    kind: PhotoKind,
    credit: Element,
    hero: bool,
) -> Element {
    let (icon, label) = match kind {
        PhotoKind::Article => (Glyph::Article, "文章"),
        PhotoKind::Short => (Glyph::Notes, "短记"),
    };
    let class = if hero {
        "nook-frame nook-hero"
    } else {
        "nook-frame"
    };
    let loading = if hero { "eager" } else { "lazy" };
    rsx! {
        div { class,
            a { class: "nook-photo", href: "{href}", aria_label: "{heading}",
                span { class: "nook-cut",
                    img { src: "{src}", loading, decoding: "async", alt: "" }
                    span { class: "nook-tag", OutlineIcon { icon } "{label}" }
                    span { class: "nook-caption", "{heading}" }
                }
            }
            {credit}
        }
    }
}
