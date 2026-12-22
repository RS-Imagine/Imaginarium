//! Presentational navigation; the host owns destinations, history and current state.
use crate::{Glyph, OutlineIcon};
use dioxus::prelude::*;

#[component]
pub fn ListMarker() -> Element {
    rsx! { span { class: "list-marker", hidden: true, aria_hidden: "true" } }
}

pub struct NavItem<'a> {
    pub href: &'a str,
    pub icon: Glyph,
    pub label: &'a str,
    pub name: &'a str,
    pub current: Option<&'static str>,
}

/// The dock and the header are the same landmark. Keep real URLs for readers
/// without Wasm, and expose the full name even when only an icon fits.
pub fn navigation(
    label: &str,
    class: &str,
    items: &[NavItem<'_>],
    actions: &[NavItem<'_>],
    list_marker: bool,
    menu_id: &str,
    more_label: &str,
) -> Element {
    let count = items.len();
    let link = |item: &NavItem<'_>| {
        rsx! {
            a {
                class: "tap-link", href: "{item.href}", aria_label: "{item.name}", title: "{item.name}",
                aria_current: item.current,
                if list_marker && item.current == Some("page") {
                    ListMarker {}
                }
                OutlineIcon { icon: item.icon }
                span { class: "nav-label", "{item.label}" }
            }
        }
    };
    rsx! {
        nav { class: "primary-nav reader-glass-nav {class}", aria_label: "{label}", "data-items": "{count}",
            span { class: "glass-track", hidden: true, aria_hidden: "true" }
            for item in items {
                {link(item)}
            }
            if let [action] = actions {
                // Keep the shortcut outside the direct-child lens track.
                div { class: "dock-more",
                    a {
                        class: "tap-link", href: "{action.href}", aria_label: "{action.label}",
                        title: "{action.name}", aria_current: action.current,
                        OutlineIcon { icon: action.icon }
                    }
                }
            } else if !actions.is_empty() {
                button {
                    class: "dock-more",
                    r#type: "button", aria_label: "{more_label}", title: "{more_label}",
                    "popovertarget": "{menu_id}",
                    span { aria_hidden: "true" }
                }
                div {
                    class: "dock-actions",
                    id: "{menu_id}", "popover": "auto",
                    for action in actions {
                        {link(action)}
                    }
                }
            }
        }
    }
}
