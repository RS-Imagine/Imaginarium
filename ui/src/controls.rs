use dioxus::prelude::*;

/// A native button. The caller owns async work, submitting, and feedback.
#[component]
pub fn ActionButton(
    #[props(default = "im-action".to_string())] class: String,
    #[props(default)] primary: bool,
    #[props(default)] busy: bool,
    #[props(default)] disabled: bool,
    #[props(default)] submit: bool,
    #[props(extends = GlobalAttributes, extends = button)] attributes: Vec<Attribute>,
    children: Element,
) -> Element {
    let class = if primary {
        format!("{class} is-primary")
    } else {
        class
    };
    rsx! {
        button {
            class,
            r#type: if submit { "submit" } else { "button" },
            disabled: disabled || busy,
            aria_busy: busy.then_some("true"),
            ..attributes,
            {children}
        }
    }
}

/// Presentation of an entire set of tools, independent of which commands it offers.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum ToolbarSurface {
    #[default]
    Plain,
    Filled,
}

/// A labelled, non-submitting tool. The host supplies its icon, command and target.
#[component]
pub fn ToolbarButton(
    label: String,
    #[props(default)] surface: ToolbarSurface,
    #[props(extends = GlobalAttributes, extends = button)] attributes: Vec<Attribute>,
    children: Element,
) -> Element {
    rsx! {
        button {
            class: match surface {
                ToolbarSurface::Plain => "im-toolbar-button",
                ToolbarSurface::Filled => "im-toolbar-button im-toolbar-filled",
            },
            r#type: "button", aria_label: "{label}", title: "{label}",
            ..attributes,
            {children}
        }
    }
}

/// An adaptive primary/supporting grid. Children stay mounted when the window changes size.
#[component]
pub fn PaneLayout(
    #[props(default = "im-panes".to_string())] class: String,
    children: Element,
) -> Element {
    rsx! { div { class, {children} } }
}

/// A complementary landmark with an accessible name supplied by its host app.
#[component]
pub fn SupportingPane(
    label: String,
    #[props(default = "im-support".to_string())] class: String,
    id: Option<String>,
    children: Element,
) -> Element {
    rsx! { aside { class, id, aria_label: label, {children} } }
}
