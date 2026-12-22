//! Linked media card with a separate credit slot, never a nested link.
use dioxus::prelude::*;
#[component]
pub fn PhotoCard(
    src: String,
    href: String,
    heading: String,
    badge: Element,
    credit: Element,
    #[props(default)] hero: bool,
) -> Element {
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
                    span { class: "nook-tag", {badge} }
                    span { class: "nook-caption", "{heading}" }
                }
            }
            {credit}
        }
    }
}
