//! Pure linked photo cards shared by the public reader's responsive layouts.
use imaginarium_ui::{Glyph, OutlineIcon};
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
    rsx! {
        imaginarium_ui::PhotoCard {
            src, href, heading, hero, credit,
            badge: rsx! { OutlineIcon { icon } "{label}" }
        }
    }
}
