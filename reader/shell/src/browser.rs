//! Keep the original SSR document, header and navigation. The server's Dioxus
//! components remain the single rendering and public-data boundary.
use super::model::{PATHS, Views, destination};
use std::{cell::RefCell, rc::Rc};
use wasm_bindgen::{JsCast, JsValue, prelude::*};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    AbortController, Document, DomParser, Element, Event, EventTarget, HtmlElement, MouseEvent,
    PointerEvent, RequestCredentials, RequestInit, RequestMode, RequestRedirect, Response,
    SupportedType, Window,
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

// A listener has document lifetime. JS owns the closure after registration.
fn listen(target: &EventTarget, name: &str, f: impl FnMut(Event) + 'static) -> Result<()> {
    let callback = Closure::wrap(Box::new(f) as Box<dyn FnMut(Event)>);
    target.add_event_listener_with_callback(name, callback.as_ref().unchecked_ref())?;
    callback.forget();
    Ok(())
}

#[wasm_bindgen(start)]
pub fn start() -> Result<()> {
    let window = required(web_sys::window())?;
    let document = required(window.document())?;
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
    });
    if !shell.at_root() {
        return Ok(());
    }
    let s = shell.clone();
    listen(&shell.nav, "pointerdown", move |e| {
        if e.dyn_ref::<PointerEvent>()
            .is_some_and(|p| p.pointer_type() != "mouse" && p.is_primary())
            && let Some(link) = target(&e, "a")
        {
            s.release();
            let _ = link.set_attribute("data-press", "");
        }
    })?;
    for event in ["pointerup", "pointercancel", "blur"] {
        let s = shell.clone();
        listen(&shell.window, event, move |_| s.release())?;
    }
    let s = shell.clone();
    listen(&shell.window, "pagehide", move |_| {
        s.release();
        let current = s.views.borrow().current;
        s.cancel(current);
    })?;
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

    fn release(&self) {
        for link in &self.links {
            let _ = link.remove_attribute("data-press");
        }
    }

    fn message(&self, text: &str, busy: bool) {
        self.status.set_text_content(Some(text));
        if let Some(main) = self.document.get_element_by_id("main") {
            if busy {
                let _ = main.set_attribute("aria-busy", "true");
            } else {
                let _ = main.remove_attribute("aria-busy");
            }
        }
    }

    fn cancel(&self, next: usize) -> Option<u64> {
        let id = self.views.borrow_mut().request(next);
        if let Some(controller) = self.loading.take() {
            controller.abort();
        }
        self.message("", false);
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
        self.message("正在读取…", true);
        self.loading.replace(Some(controller.clone()));
        let shell = self.clone();
        spawn_local(async move {
            let result = shell.load(next, controller).await;
            let Some(current) = shell.views.borrow_mut().take(id) else {
                return;
            };
            shell.loading.take();
            if !shell.at_root() {
                shell.message("", false);
                return;
            }
            if result.and_then(|page| shell.commit(current, page)).is_err() {
                shell.message("读取失败，请重试", false);
            } else {
                shell.message("", false);
            }
        });
    }

    async fn load(&self, next: usize, controller: AbortController) -> Result<Document> {
        let options = RequestInit::new();
        options.set_credentials(RequestCredentials::Omit);
        options.set_mode(RequestMode::SameOrigin);
        options.set_redirect(RequestRedirect::Error);
        options.set_signal(Some(&controller.signal()));
        let abort = Closure::<dyn FnMut()>::new(move || controller.abort());
        let timer = self
            .window
            .set_timeout_with_callback_and_timeout_and_arguments_0(
                abort.as_ref().unchecked_ref(),
                10000,
            )?;
        let result = async {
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
        }
        .await;
        self.window.clear_timeout_with_handle(timer);
        result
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
