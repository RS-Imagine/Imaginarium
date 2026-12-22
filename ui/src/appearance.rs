//! Shared appearance selector. The host applies and persists a selected value.
use crate::{Glyph, OutlineIcon};
use dioxus::prelude::*;

#[component]
pub fn ThemeToggle() -> Element {
    rsx! {
        button {
            class: "theme-toggle glass-surface glass-lifted glass-glint-track",
            r#type: "button", "popovertarget": "theme-panel", aria_label: "切换外观",
            OutlineIcon { icon: Glyph::Sun }
            OutlineIcon { icon: Glyph::Moon }
            span { class: "nav-label", "外观" }
        }
    }
}

#[component]
pub fn ThemePanel(selected: Option<String>, on_choice: Option<EventHandler<String>>) -> Element {
    rsx! {
        div {
            id: "theme-panel", "popover": "auto", role: "group", aria_label: "切换外观",
            class: "glass-surface glass-floating glass-glint-track",
            for (mode, label, icon) in [("system", "跟随系统", Glyph::System), ("light", "浅色", Glyph::Sun), ("dark", "深色", Glyph::Moon)] {
                button { r#type: "button", "data-theme-choice": mode,
                    aria_pressed: selected.as_ref().map(|choice| if choice == mode { "true" } else { "false" }),
                    onclick: move |_| { if let Some(handler) = on_choice { handler.call(mode.to_string()); } },
                    OutlineIcon { icon }
                    "{label}"
                }
            }
        }
    }
}
