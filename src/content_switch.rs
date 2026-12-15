//! Shared by the two browser Wasm entry points, never the server.
//! Fast loads never paint a placeholder. Superseding a read drops its timer.
#[path = "appearance.rs"]
mod appearance;
use std::{cell::Cell, rc::Rc};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use web_sys::{
    AbortController, Document, Element, Event, EventTarget, FocusOptions, HtmlElement,
    PointerEvent, Window,
};

// A listener has document lifetime. JS owns the closure after registration.
pub fn listen(
    target: &EventTarget,
    name: &str,
    f: impl FnMut(Event) + 'static,
) -> Result<(), JsValue> {
    let callback = Closure::wrap(Box::new(f) as Box<dyn FnMut(Event)>);
    target.add_event_listener_with_callback(name, callback.as_ref().unchecked_ref())?;
    callback.forget();
    Ok(())
}

// Native hash activations append history even for skip links and headings.
// Keep their keyboard focus and scrolling semantics without changing location.
pub fn focus_fragment(document: &Document, hash: &str) -> bool {
    let Some(target) = hash
        .strip_prefix('#')
        .and_then(|id| document.get_element_by_id(id))
    else {
        if (hash == "#" || hash.eq_ignore_ascii_case("#top"))
            && let Some(window) = document.default_view()
        {
            window.scroll_to_with_x_and_y(0., 0.);
        }
        return false;
    };
    if let Some(node) = target.dyn_ref::<HtmlElement>() {
        if node.tab_index() < 0 && !node.has_attribute("tabindex") {
            let _ = node.set_attribute("tabindex", "-1");
        }
        focus(node);
    }
    target.scroll_into_view();
    true
}

pub fn focus(node: &HtmlElement) {
    let options = FocusOptions::new();
    options.set_prevent_scroll(true);
    let _ = node.focus_with_options(&options);
}

// Only published versions reach the mounted reader and Studio settings.
// Rebuild just the known same-origin URLs, never adopt an arbitrary head.
pub fn sync_site_icon(doc: &Document, next: &Document) -> Result<(), JsValue> {
    let favicon = |doc: &Document| -> Result<Option<String>, JsValue> {
        Ok(doc
            .query_selector("head link[rel=icon]")?
            .and_then(|e| e.get_attribute("href")))
    };
    let href = favicon(next)?;
    if href == favicon(doc)? {
        return Ok(());
    }
    let id = match href.as_deref() {
        Some(href) => Some(
            href.strip_prefix("/site-icon/32.png?v=")
                .filter(|id| {
                    id.len() == 32
                        && id
                            .bytes()
                            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
                })
                .ok_or("icon")?,
        ),
        None => None,
    };
    let head = doc.query_selector("head")?.ok_or("head")?;
    for (rel, size) in [("icon", "32"), ("apple-touch-icon", "180")] {
        if let Some(link) = head.query_selector(&format!("link[rel={rel}]"))? {
            link.remove();
        }
        if let Some(id) = id {
            let link = doc.create_element("link")?;
            link.set_attribute("rel", rel)?;
            link.set_attribute("type", "image/png")?;
            link.set_attribute("sizes", &format!("{size}x{size}"))?;
            link.set_attribute("href", &format!("/site-icon/{size}.png?v={id}"))?;
            head.append_child(&link)?;
        }
    }
    if doc.query_selector("body.reader-site")?.is_some() {
        if let Some(link) = head.query_selector("link[rel=manifest]")? {
            link.remove();
        }
        if let Some(id) = id {
            let link = doc.create_element("link")?;
            link.set_attribute("rel", "manifest")?;
            link.set_attribute("href", &format!("/site-icon/manifest.webmanifest?v={id}"))?;
            head.append_child(&link)?;
        }
    }
    let initial = doc
        .query_selector(".wordmark .site-name")?
        .and_then(|title| title.text_content())
        .and_then(|title| title.chars().next())
        .unwrap_or('I');
    let marks =
        doc.query_selector_all(".wordmark > .brand-mark, .workspace-brand > .brand-mark")?;
    for i in 0..marks.length() {
        let mark = marks.item(i).ok_or("brand")?;
        if let Some(id) = id {
            let image = doc.create_element("img")?;
            image.set_attribute("alt", "")?;
            image.set_attribute("src", &format!("/site-icon/180.png?v={id}"))?;
            mark.set_text_content(None);
            mark.append_child(&image)?;
        } else {
            mark.set_text_content(Some(&initial.to_string()));
        }
    }
    Ok(())
}

// The persistent shell owns appearance. CSS follows live OS changes in
// system mode, and the Worker reads the same preference before first paint.
fn apply_theme(doc: &Document, mode: &str) -> Result<(), JsValue> {
    let Some(root) = doc.document_element() else {
        return Ok(());
    };
    root.set_attribute("data-theme", mode)?;
    let choices = doc.query_selector_all("#theme-panel button")?;
    let mut label = String::from("切换外观");
    for i in 0..choices.length() {
        if let Some(button) = choices
            .item(i)
            .and_then(|node| node.dyn_into::<Element>().ok())
        {
            let selected = button.get_attribute("data-theme-choice").as_deref() == Some(mode);
            button.set_attribute("aria-pressed", if selected { "true" } else { "false" })?;
            if selected {
                label.push_str("：");
                label.push_str(&button.text_content().unwrap_or_default());
            }
        }
    }
    let toggles = doc.query_selector_all(".theme-toggle")?;
    for i in 0..toggles.length() {
        if let Some(button) = toggles
            .item(i)
            .and_then(|node| node.dyn_into::<Element>().ok())
        {
            button.set_attribute("aria-label", &label)?;
            button.set_attribute("title", &label)?;
        }
    }
    root.set_attribute("data-theme-ready", "")
}

fn install_theme(window: &Window) -> Result<(), JsValue> {
    let Some(doc) = window.document() else {
        return Ok(());
    };
    let Some(panel) = doc.get_element_by_id("theme-panel") else {
        return Ok(());
    };
    if panel.matches(":popover-open").is_err() {
        return Ok(());
    }
    let html = doc.dyn_into::<web_sys::HtmlDocument>()?;
    let current = html
        .document_element()
        .and_then(|root| root.get_attribute("data-theme"));
    apply_theme(&html, current.as_deref().unwrap_or("system"))?;
    let owner = html.clone();
    let menu = panel.clone();
    listen(&panel, "click", move |event| {
        let Some(button) = event
            .target()
            .and_then(|t| t.dyn_into::<Element>().ok())
            .and_then(|el| el.closest("button[data-theme-choice]").ok().flatten())
        else {
            return;
        };
        let Some(choice) = button.get_attribute("data-theme-choice") else {
            return;
        };
        let age = match choice.as_str() {
            "light" | "dark" => 31536000,
            "system" => 0,
            _ => return,
        };
        let _ = apply_theme(&owner, &choice);
        let _ = owner.set_cookie(&format!(
            "{}={choice}; Path=/; Secure; SameSite=Lax; Max-Age={age}",
            appearance::COOKIE
        ));
        let _ = menu.unchecked_ref::<HtmlElement>().hide_popover();
    })?;
    // Other tabs and back/forward cache restores may have changed the mode.
    for (target, event) in [
        (window.as_ref() as &EventTarget, "pageshow"),
        (html.as_ref(), "visibilitychange"),
    ] {
        let doc = html.clone();
        listen(target, event, move |_| {
            if !doc.hidden()
                && let Ok(cookies) = doc.cookie()
            {
                let _ = apply_theme(&doc, appearance::preference(&cookies));
            }
        })?;
    }
    Ok(())
}

// One pointer treatment for the reader and Studio docks, with no idle loop.
pub fn install_dock(window: &Window, nav: &Element) -> Result<(), JsValue> {
    let _ = install_theme(window);
    let Some(dock) = nav.dyn_ref::<HtmlElement>() else {
        return Ok(());
    };
    // Native popovers handle Escape and light dismissal. Same-document
    // navigation and switching back to the desktop rail must dismiss too.
    if let Some(actions) = nav.query_selector("#dock-actions")? {
        for (target, event) in [
            (actions.as_ref() as &EventTarget, "click"),
            (window, "popstate"),
            (window, "resize"),
        ] {
            let menu = actions.clone();
            listen(target, event, move |_| {
                if menu.matches(":popover-open").unwrap_or(false) {
                    let _ = menu.unchecked_ref::<HtmlElement>().hide_popover();
                }
            })?;
        }
    }
    // Coalesce fast pointer streams to a single geometry read and paint
    // per frame. There is no frame scheduled unless the pointer moves.
    let position = Rc::new(Cell::new(None::<(i32, i32)>));
    let scheduled = Rc::new(Cell::new(None::<i32>));
    let element = dock.clone();
    let pointer_at = position.clone();
    let queued = scheduled.clone();
    let mut last = None;
    let draw = Closure::<dyn FnMut()>::new(move || {
        queued.set(None);
        let Some((client_x, client_y)) = pointer_at.take() else {
            return;
        };
        let rect = element.get_bounding_client_rect();
        if rect.width() <= 0. || rect.height() <= 0. {
            return;
        }
        let quantize = |position: i32, start: f64, size: f64| {
            (50. * ((f64::from(position) - start) / size).clamp(0., 1.)).round() as u8 * 2
        };
        let x = quantize(client_x, rect.left(), rect.width());
        let y = quantize(client_y, rect.top(), rect.height());
        let style = element.style();
        if last == Some((x, y))
            && !style
                .get_property_value("--glass-pointer-x")
                .unwrap_or_default()
                .is_empty()
        {
            return;
        }
        let _ = style.set_property("--glass-pointer-x", &format!("{x}%"));
        let _ = style.set_property("--glass-pointer-y", &format!("{y}%"));
        last = Some((x, y));
    });
    let pointer_at = position.clone();
    let queued = scheduled.clone();
    let scheduler = window.clone();
    listen(nav, "pointermove", move |event| {
        let Some(pointer) = event.dyn_ref::<PointerEvent>() else {
            return;
        };
        if pointer.pointer_type() == "touch" || !pointer.is_primary() {
            return;
        }
        pointer_at.set(Some((pointer.client_x(), pointer.client_y())));
        if queued.get().is_none()
            && let Ok(id) = scheduler.request_animation_frame(draw.as_ref().unchecked_ref())
        {
            queued.set(Some(id));
        }
    })?;
    let element = dock.clone();
    let scheduler = window.clone();
    listen(nav, "pointerleave", move |_| {
        position.set(None);
        if let Some(id) = scheduled.take() {
            let _ = scheduler.cancel_animation_frame(id);
        }
        let _ = element.style().remove_property("--glass-pointer-x");
        let _ = element.style().remove_property("--glass-pointer-y");
    })?;
    // Touch browsers can defer :active until release. Delegate once across
    // content swaps and let native scrolling cancel the press via pointercancel.
    let pressed = Rc::new(Cell::new(None::<Element>));
    let release = |pressed: &Cell<Option<Element>>| {
        if let Some(control) = pressed.take() {
            let _ = control.remove_attribute("data-press");
        }
    };
    let active = pressed.clone();
    listen(window, "pointerdown", move |e| {
        release(&active);
        if e.dyn_ref::<PointerEvent>()
            .is_some_and(|p| p.pointer_type() != "mouse" && p.is_primary())
            && let Some(target) = e.target().and_then(|n| n.dyn_into::<Element>().ok())
            && let Ok(Some(control)) = target.closest("a[href], button:enabled, summary")
        {
            let _ = control.set_attribute("data-press", "");
            active.set(Some(control));
        }
    })?;
    for event in [
        "pointerup",
        "pointercancel",
        "contextmenu",
        "blur",
        "pagehide",
    ] {
        let active = pressed.clone();
        listen(window, event, move |_| release(&active))?;
    }
    Ok(())
}

// Bound network reads, including response bodies. Never abort or replay writes.
pub async fn read_with_timeout<T>(
    window: &Window,
    controller: AbortController,
    read: impl Future<Output = Result<T, JsValue>>,
) -> Result<T, JsValue> {
    let abort = Closure::<dyn FnMut()>::new(move || controller.abort());
    let timer = window.set_timeout_with_callback_and_timeout_and_arguments_0(
        abort.as_ref().unchecked_ref(),
        10_000,
    )?;
    let result = read.await;
    window.clear_timeout_with_handle(timer);
    result
}

pub struct ReadFeedback {
    window: Window,
    main: Element,
    region: Element,
    tab: Option<Element>,
    timer: i32,
    _paint: Closure<dyn FnMut()>,
}

impl ReadFeedback {
    pub fn begin(
        window: &Window,
        document: &Document,
        results: Option<Element>,
        layout: &'static str,
        tab: Option<Element>,
    ) -> Option<Self> {
        let main = document.get_element_by_id("main")?;
        // An inline read owns its results, not the search field or sibling editor.
        let layout = if results.is_some() { "inline" } else { layout };
        let area = results.unwrap_or_else(|| main.clone());
        let region = area.clone();
        let doc = document.clone();
        let paint = Closure::<dyn FnMut()>::new(move || {
            if region.is_connected()
                && let Ok(cover) = doc.create_element(if region.tag_name() == "UL" {
                    "li"
                } else {
                    "div"
                })
                && let Ok(stack) = doc.create_element("div")
            {
                cover.set_class_name("im-skeleton");
                let _ = cover.set_attribute("aria-hidden", "true");
                for class in ["im-primary", "im-secondary"] {
                    if class == "im-secondary" && matches!(layout, "inline" | "single") {
                        break;
                    }
                    let Ok(group) = doc.create_element("div") else {
                        return;
                    };
                    group.set_class_name(class);
                    for _ in 0..3 {
                        if let Ok(row) = doc.create_element("span") {
                            let _ = group.append_child(&row);
                        }
                    }
                    let _ = stack.append_child(&group);
                }
                if cover.append_child(&stack).is_ok() && region.append_child(&cover).is_ok() {
                    if doc
                        .active_element()
                        .is_some_and(|el| region.contains(Some(&el)))
                        && let Some(main) = doc.get_element_by_id("main")
                    {
                        focus(main.unchecked_ref());
                    }
                    let _ = region.set_attribute("data-im-pending", layout);
                }
            }
        });
        let timer = window
            .set_timeout_with_callback_and_timeout_and_arguments_0(
                paint.as_ref().unchecked_ref(),
                100,
            )
            .ok()?;
        if let Some(link) = &tab {
            let _ = link.set_attribute("aria-busy", "true");
        }
        let _ = main.set_attribute("aria-busy", "true");
        Some(Self {
            window: window.clone(),
            main,
            region: area,
            tab,
            timer,
            _paint: paint,
        })
    }
}

impl Drop for ReadFeedback {
    fn drop(&mut self) {
        self.window.clear_timeout_with_handle(self.timer);
        if let Some(tab) = &self.tab {
            let _ = tab.remove_attribute("aria-busy");
        }
        let _ = self.main.remove_attribute("aria-busy");
        if self.region.has_attribute("data-im-pending") {
            let _ = self.region.remove_attribute("data-im-pending");
            if let Ok(Some(cover)) = self.region.query_selector(":scope > .im-skeleton") {
                cover.remove();
            }
        }
    }
}
