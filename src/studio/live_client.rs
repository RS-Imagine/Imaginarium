use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use wasm_bindgen::{JsCast, prelude::*};
use web_sys::{
    Document, Element, Event, HtmlElement, HtmlInputElement, HtmlTextAreaElement, InputEvent,
};

use crate::markdown;

#[wasm_bindgen(start)]
fn start() -> Result<(), JsValue> {
    let window = web_sys::window().ok_or("没有浏览器窗口")?;
    let document = window.document().ok_or("没有编辑页文档")?;
    let source = element(&document, "draft-markdown")?.dyn_into::<HtmlTextAreaElement>()?;
    let panes = element(&document, "studio-editor-panes")?;
    let controls = element(&document, "studio-live-switch")?;
    let after = element(&document, "studio-live-page")?;
    let description = element(&document, "studio-live-description")?;
    let output = element(&document, "studio-live-output")?;
    let hint = element(&document, "studio-live-hint")?;
    let writing = element(&document, "studio-show-writing")?;
    let preview = element(&document, "studio-show-preview")?;
    let private_media = panes.has_attribute("data-private-media");
    let baseline = source.default_value()?;

    let repaint = Rc::new({
        let source = source.clone();
        let previous = RefCell::new(None::<String>);
        move || {
            let markdown = source.value();
            if previous.borrow().as_ref() == Some(&markdown) {
                return;
            }
            description.set_text_content(Some(if markdown == baseline {
                "仅预览当前正文"
            } else {
                "正文有未保存的修改"
            }));
            let message = if markdown.len() > 128 * 1024 {
                Some("正文超过 128 KiB，缩短后可继续预览。")
            } else if markdown.trim().is_empty() {
                Some("输入 Markdown 后在这里预览。")
            } else {
                None
            };
            hint.set_hidden(message.is_none());
            if let Some(message) = message {
                output.set_text_content(None);
                hint.set_text_content(Some(message));
            } else {
                let html = markdown::render_live(&markdown, private_media).html;
                output.set_inner_html(&html);
            }
            *previous.borrow_mut() = Some(markdown);
        }
    });
    repaint();

    let scheduled = Rc::new(Cell::new(false));
    let draw = Rc::new(Closure::<dyn FnMut()>::new({
        let repaint = repaint.clone();
        let scheduled = scheduled.clone();
        move || {
            scheduled.set(false);
            repaint();
        }
    }));
    let schedule = Closure::<dyn FnMut(Event)>::new(move |event: Event| {
        if event
            .dyn_ref::<InputEvent>()
            .is_some_and(InputEvent::is_composing)
            || scheduled.replace(true)
        {
            return;
        }
        if window
            .set_timeout_with_callback_and_timeout_and_arguments_0(
                draw.as_ref().as_ref().unchecked_ref(),
                100,
            )
            .is_err()
        {
            scheduled.set(false);
        }
    });
    source.add_event_listener_with_callback("input", schedule.as_ref().unchecked_ref())?;
    source.add_event_listener_with_callback("compositionend", schedule.as_ref().unchecked_ref())?;
    schedule.forget();

    for (button, mode) in [(&writing, "write"), (&preview, "preview")] {
        let (panes, writing, preview, repaint) = (
            panes.clone(),
            writing.clone(),
            preview.clone(),
            repaint.clone(),
        );
        let change = Closure::<dyn FnMut()>::new(move || {
            if mode == "preview" {
                repaint();
            }
            let _ = panes.set_attribute("data-live-view", mode);
            let _ = writing.set_attribute(
                "aria-pressed",
                if mode == "write" { "true" } else { "false" },
            );
            let _ = preview.set_attribute(
                "aria-pressed",
                if mode == "preview" { "true" } else { "false" },
            );
        });
        button.add_event_listener_with_callback("click", change.as_ref().unchecked_ref())?;
        change.forget();
    }

    track_draft_navigation(&document)?;
    panes.set_attribute("data-live-view", "write")?;
    after.set_hidden(false);
    controls.set_hidden(false);
    Ok(())
}

fn track_draft_navigation(document: &Document) -> Result<(), JsValue> {
    let form = element(document, "studio-edit-form")?;
    let uncommitted = form.has_attribute("data-uncommitted");
    let title = element(document, "draft-title")?.dyn_into::<HtmlInputElement>()?;
    let authors = element(document, "draft-authors")?.dyn_into::<HtmlInputElement>()?;
    let textareas = ["draft-markdown", "draft-summary"]
        .iter()
        .filter_map(|id| document.get_element_by_id(id))
        .map(|node| {
            let field = node.dyn_into::<HtmlTextAreaElement>()?;
            let baseline = field.default_value()?;
            Ok((field, baseline))
        })
        .collect::<Result<Vec<_>, JsValue>>()?;
    let links = document.query_selector_all("a[data-draft-switch]")?;
    let hints = document.query_selector_all("[data-draft-switch-hint]")?;
    let confirmation = document.get_element_by_id("studio-save-confirmation");
    let expires = confirmation
        .as_ref()
        .is_some_and(|label| label.has_attribute("data-save-timeout"));
    let clear_confirmation = move || {
        if let Some(label) = &confirmation
            && let Some(last_saved) = label.get_attribute("data-last-saved-label")
        {
            label.set_text_content(Some(&last_saved));
            let _ = label.remove_attribute("data-last-saved-label");
        }
    };
    if expires && let Some(window) = web_sys::window() {
        let dismiss = Closure::once_into_js(clear_confirmation.clone());
        let _ = window
            .set_timeout_with_callback_and_timeout_and_arguments_0(dismiss.unchecked_ref(), 6_500);
    }

    let refresh = {
        let previous = Cell::new(None);
        move || {
            let dirty = uncommitted
                || title.value() != title.default_value()
                || authors.value() != authors.default_value()
                || textareas
                    .iter()
                    .any(|(field, baseline)| field.value() != *baseline);
            if previous.replace(Some(dirty)) == Some(dirty) {
                return;
            }
            if dirty {
                clear_confirmation();
            }
            for link in
                (0..links.length()).filter_map(|i| links.item(i)?.dyn_into::<Element>().ok())
            {
                if dirty {
                    let _ = link.set_attribute("target", "_blank");
                } else {
                    let _ = link.remove_attribute("target");
                }
            }
            for hint in
                (0..hints.length()).filter_map(|i| hints.item(i)?.dyn_into::<HtmlElement>().ok())
            {
                hint.set_hidden(!dirty);
            }
        }
    };
    refresh();
    let update = Closure::<dyn FnMut()>::new(refresh);
    form.add_event_listener_with_callback("input", update.as_ref().unchecked_ref())?;
    form.add_event_listener_with_callback("change", update.as_ref().unchecked_ref())?;
    document.add_event_listener_with_callback_and_bool(
        "click",
        update.as_ref().unchecked_ref(),
        true,
    )?;
    update.forget();
    Ok(())
}

fn element(document: &Document, id: &str) -> Result<HtmlElement, JsValue> {
    document
        .get_element_by_id(id)
        .ok_or_else(|| JsValue::from_str(id))?
        .dyn_into::<HtmlElement>()
        .map_err(Into::into)
}
