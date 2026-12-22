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
