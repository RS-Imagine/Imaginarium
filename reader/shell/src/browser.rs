//! Keep the original SSR document, header and navigation. The server's Dioxus
//! components remain the single rendering and public-data boundary.
#[path = "../../../src/content_switch.rs"]
mod content_switch;
use super::model::{PATHS, Views, destination};
use content_switch::{ReadFeedback, install_dock, listen, read_with_timeout};
use std::{cell::RefCell, rc::Rc};
use wasm_bindgen::{JsCast, JsValue, prelude::*};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    AbortController, Document, DomParser, Element, Event, HtmlElement, MouseEvent, PointerEvent,
    RequestCredentials, RequestInit, RequestMode, RequestRedirect, Response, SupportedType, Window,
};

type Result<T> = std::result::Result<T, JsValue>;

struct Shell {
    window: Window,
    document: Document,
    nav: Element,
    links: Vec<Element>,
    status: Element,
    views: RefCell<Views>,
    loading: RefCell<Option<AbortController>>,
    feedback: RefCell<Option<ReadFeedback>>,
}

fn required<T>(value: Option<T>) -> Result<T> {
    value.ok_or(JsValue::UNDEFINED)
}

fn target(event: &Event, selector: &str) -> Option<Element> {
    event
        .target()?
        .dyn_into::<Element>()
        .ok()?
        .closest(selector)
        .ok()?
}

fn jump_to_legacy_short(window: &Window) -> Result<bool> {
    let location = window.location();
    if let Some(href) = super::legacy_note_href(&location.pathname()?, &location.hash()?) {
        location.replace(&href)?;
        return Ok(true);
    }
    Ok(false)
}

#[wasm_bindgen(start)]
pub fn start() -> Result<()> {
    let window = required(web_sys::window())?;
    let document = required(window.document())?;
    if jump_to_legacy_short(&window)? {
        return Ok(());
    }
    let legacy_window = window.clone();
    listen(&window, "hashchange", move |_| {
        let _ = jump_to_legacy_short(&legacy_window);
    })?;
    if window.location().pathname()? != "/" {
        return Ok(());
    }
    let status = required(document.get_element_by_id("view-status"))?;
    let nav = required(document.query_selector(".primary-nav")?)?;
    let mut links = Vec::new();
    for path in PATHS {
        links.push(required(nav.query_selector(&format!("a[href='{path}']"))?)?);
    }
    // Before installing any interception, check for the browser primitives we use.
    DomParser::new()?;
    AbortController::new()?;
    let shell = Rc::new(Shell {
        window,
        document,
        nav,
        links,
        status,
        views: RefCell::new(Views::default()),
        loading: RefCell::new(None),
        feedback: RefCell::new(None),
    });
    if !shell.at_root() {
        return Ok(());
    }
    install_dock(&shell.window, &shell.nav)?;
    let s = shell.clone();
    listen(&shell.window, "pagehide", move |_| {
        let current = s.views.borrow().current;
        s.cancel(current);
    })?;
    // Opt-in pointer lighting for glass surfaces. One delegated
    // listener also handles sections inserted by the same-address navigation.
    // No pending frame or timer when the pointer is idle.
    let active_glass = Rc::new(RefCell::new(None::<HtmlElement>));
    let s = active_glass.clone();
    listen(&shell.document, "pointermove", move |event| {
        let Some(pointer) = event.dyn_ref::<PointerEvent>() else {
            return;
        };
        if pointer.pointer_type() == "touch" || !pointer.is_primary() {
            return;
        }
        let next = target(&event, ".glass-glint-track")
            .and_then(|element| element.dyn_into::<HtmlElement>().ok());
        let mut active = s.borrow_mut();
        if active.as_ref() != next.as_ref() {
            if let Some(previous) = active.take() {
                let _ = previous.style().remove_property("--im-local-glint-x");
            }
            *active = next;
        }
        if let Some(surface) = active.as_ref() {
            let bounds = surface.get_bounding_client_rect();
            if bounds.width() > 0.0 {
                let fraction = (f64::from(pointer.client_x()) - bounds.left()) / bounds.width();
                let percent = (fraction.clamp(0., 1.) * 25.).round() as u8 * 4;
                let style = surface.style();
                let position = format!("{percent}%");
                if style
                    .get_property_value("--im-local-glint-x")
                    .ok()
                    .as_deref()
                    != Some(position.as_str())
                {
                    let _ = style.set_property("--im-local-glint-x", &position);
                }
            }
        }
    })?;
    if let Some(root) = shell.document.document_element() {
        let active = active_glass.clone();
        listen(&root, "pointerleave", move |_| {
            if let Some(surface) = active.borrow_mut().take() {
                let _ = surface.style().remove_property("--im-local-glint-x");
            }
        })?;
    }
    for event in ["blur", "pagehide"] {
        let active = active_glass.clone();
        listen(&shell.window, event, move |_| {
            if let Some(surface) = active.borrow_mut().take() {
                let _ = surface.style().remove_property("--im-local-glint-x");
            }
        })?;
    }
    let s = shell.clone();
    listen(&shell.document, "click", move |event| {
        if let Some(mouse) = event.dyn_ref::<MouseEvent>() {
            s.click(mouse);
        }
    })?;
    shell.nav.set_attribute("data-shell", "ready")
}

impl Shell {
    fn at_root(&self) -> bool {
        let loc = self.window.location();
        matches!((loc.href(),loc.origin()), (Ok(url),Ok(origin)) if url.strip_prefix(&origin) == Some("/"))
    }

    fn cancel(&self, next: usize) -> Option<u64> {
        let id = self.views.borrow_mut().request(next);
        if let Some(controller) = self.loading.take() {
            controller.abort();
        }
        self.feedback.take();
        let _ = self.status.remove_attribute("data-im-reading");
        self.status.set_text_content(None);
        id
    }

    fn click(self: &Rc<Self>, event: &MouseEvent) {
        if event.default_prevented()
            || event.button() != 0
            || event.alt_key()
            || event.ctrl_key()
            || event.meta_key()
            || event.shift_key()
            || !self.at_root()
        {
            return;
        }
        let Some(link) = target(event, "a[href]:not([download]):not([target])") else {
            return;
        };
        let Some(next) = link.get_attribute("href").as_deref().and_then(destination) else {
            // A normal deep link wins over an in-flight section change.
            let current = self.views.borrow().current;
            self.cancel(current);
            return;
        };
        let Ok(controller) = AbortController::new() else {
            return;
        };
        event.prevent_default();
        let Some(id) = self.cancel(next) else {
            self.window.scroll_to_with_x_and_y(0., 0.);
            return;
        };
        self.feedback
            .replace(ReadFeedback::begin(&self.window, &self.document));
        let _ = self.status.set_attribute("data-im-reading", "");
        self.status.set_text_content(Some("正在读取…"));
        self.loading.replace(Some(controller.clone()));
        let shell = self.clone();
        spawn_local(async move {
            let result = shell.load(next, controller).await;
            let Some(current) = shell.views.borrow_mut().take(id) else {
                return;
            };
            shell.loading.take();
            shell.feedback.take();
            let _ = shell.status.remove_attribute("data-im-reading");
            shell.status.set_text_content(None);
            if shell.at_root() && result.and_then(|page| shell.commit(current, page)).is_err() {
                // A malformed response or a failed fetch must not strand a tab.
                shell.status.set_text_content(Some("正在重新打开…"));
                let _ = shell.window.location().assign(PATHS[current]);
            }
        });
    }

    async fn load(&self, next: usize, controller: AbortController) -> Result<Document> {
        let options = RequestInit::new();
        options.set_credentials(RequestCredentials::Omit);
        options.set_mode(RequestMode::SameOrigin);
        options.set_redirect(RequestRedirect::Error);
        options.set_signal(Some(&controller.signal()));
        read_with_timeout(&self.window, controller, async {
            let response: Response =
                JsFuture::from(self.window.fetch_with_str_and_init(PATHS[next], &options))
                    .await?
                    .dyn_into()?;
            if !response.ok() {
                return Err(JsValue::UNDEFINED);
            }
            let html = JsFuture::from(response.text()?).await?;
            DomParser::new()?
                .parse_from_string(&required(html.as_string())?, SupportedType::TextHtml)
        })
        .await
    }

    fn commit(&self, next: usize, page: Document) -> Result<()> {
        // Never adopt a redirect, error document, head or script into the live shell.
        let path = PATHS[next];
        required(
            page.query_selector(&format!(".primary-nav a[aria-current=page][href='{path}']"))?,
        )?;
        let main = required(page.query_selector("main#main.frame")?)?;
        if main.query_selector("script,iframe,object,embed")?.is_some() {
            return Err(JsValue::UNDEFINED);
        }
        let old = required(self.document.get_element_by_id("main"))?;
        let move_focus = self
            .document
            .active_element()
            .is_some_and(|a| old.contains(Some(&a)));
        let intro = page.query_selector(".masthead .sidebar-intro")?;
        let masthead = required(self.nav.parent_element())?;
        main.set_attribute("data-im-enter", "")?;
        old.replace_with_with_node_1(&main)?;
        if let Some(prev) = masthead.query_selector(".sidebar-intro")? {
            prev.remove();
        }
        if let Some(intro) = intro {
            masthead.append_child(&intro)?;
        }
        self.document.set_title(&page.title());
        let previous = self.views.borrow().current;
        self.links[previous].remove_attribute("aria-current")?;
        self.links[next].set_attribute("aria-current", "page")?;
        self.views.borrow_mut().current = next;
        if move_focus {
            let _ = main.unchecked_ref::<HtmlElement>().focus();
        }
        self.window.scroll_to_with_x_and_y(0., 0.);
        Ok(())
    }
}
