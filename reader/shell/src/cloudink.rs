//! Progressively enhance the server-rendered CloudInk-compatible preview tabs.
use super::{
    browser::{listen, required, target},
    cloudink_view::{Destination, Entry, View},
};
use js_sys::{Function, Promise, Reflect};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
use wasm_bindgen::{JsCast, JsValue, prelude::*};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    AbortController, Document, DomParser, Element, History, HtmlElement, MouseEvent,
    RequestCredentials, RequestInit, RequestMode, RequestRedirect, Response, SupportedType, Window,
};

type Result<T> = std::result::Result<T, JsValue>;
const LOAD_DELAY_MS: i32 = 160;
const TIMEOUT_MS: i32 = 12_000;
const FRAME: &str = "main#main[data-reader-view]";

#[derive(Clone, Copy)]
enum Visit {
    Push { focus: bool },
    History,
}

struct Pending {
    controller: AbortController,
    reveal_timer: i32,
    abort_timer: i32,
}

struct Page {
    title: String,
    main: Element,
}

struct Shell {
    window: Window,
    document: Document,
    history: History,
    nav: Element,
    links: Vec<Element>,
    status: Element,
    current: RefCell<Entry>,
    generation: Cell<u64>,
    pending: RefCell<Option<Pending>>,
}

pub(super) fn start(window: Window, document: Document) -> Result<()> {
    let path = window.location().pathname()?;
    let Some(destination) = Destination::from_path(&path) else {
        return Ok(());
    };
    let frame = required(document.query_selector(FRAME)?)?;
    if frame.get_attribute("data-reader-view").as_deref() != Some(destination.path()) {
        return Ok(());
    }
    let nav = required(document.query_selector(".primary-nav")?)?;
    let status = required(document.get_element_by_id("cloudink-view-status"))?;
    let mut links = Vec::new();
    for view in View::ALL {
        links.push(required(
            nav.query_selector(&format!(":scope > a[href='{}']", view.path()))?,
        )?);
    }
    DomParser::new()?;
    AbortController::new()?;
    let history = window.history()?;
    let stored = current_history(&history, &path);
    let initial = Entry::initial(destination);
    let current = Entry {
        keep_root: stored.as_ref().unwrap_or(&initial).keep_root,
        ..initial.clone()
    };
    // Do not rewrite a direct fragment URL. CloudInk's numbered and plain
    // short bookmarks keep their original document and anchor semantics.
    let clean = window.location().search()?.is_empty() && window.location().hash()?.is_empty();
    if clean && stored.is_none() {
        history.replace_state_with_url(&initial.encode().into(), "", None)?;
    }
    let shell = Rc::new(Shell {
        window,
        document,
        history,
        nav,
        links,
        status,
        current: RefCell::new(current.clone()),
        generation: Cell::new(0),
        pending: RefCell::new(None),
    });
    let s = shell.clone();
    listen(&shell.document, "click", move |event| {
        if let Some(mouse) = event.dyn_ref::<MouseEvent>() {
            s.click(mouse);
        }
    })?;
    let s = shell.clone();
    listen(&shell.window, "popstate", move |_| {
        s.cancel();
        if let Some(path) = s.clean_path()
            && let Some(entry) = current_history(&s.history, &path)
            && entry != *s.current.borrow()
        {
            s.visit(entry, Visit::History);
        }
    })?;
    for name in ["hashchange", "pagehide"] {
        let s = shell.clone();
        listen(&shell.window, name, move |_| {
            s.cancel();
        })?;
    }
    required(shell.document.document_element())?.set_attribute("data-cloudink-shell-ready", "")?;
    if clean && let Some(entry) = stored.filter(|state| *state != current) {
        shell.visit(entry, Visit::History);
    }
    Ok(())
}

fn current_history(history: &History, path: &str) -> Option<Entry> {
    Entry::at_address(&history.state().ok()?.as_string()?, path)
}

impl Shell {
    fn clean_path(&self) -> Option<String> {
        let loc = self.window.location();
        if !loc.search().ok()?.is_empty() || !loc.hash().ok()?.is_empty() {
            return None;
        }
        let path = loc.pathname().ok()?;
        Destination::from_path(&path)?;
        Some(path)
    }

    fn click(self: &Rc<Self>, event: &MouseEvent) {
        if event.default_prevented()
            || event.button() != 0
            || event.alt_key()
            || event.ctrl_key()
            || event.meta_key()
            || event.shift_key()
            || self.clean_path().is_none()
        {
            return;
        }
        let Some(link) = target(event, "a[href]:not([download]):not([target])") else {
            return;
        };
        let primary = self.nav.contains(Some(&link)) || link.matches(
            ".workspace-header > .workspace-brand[href='/'], .masthead > .wordmark[href='/']",
        ).unwrap_or(false);
        let href = link.get_attribute("href");
        let Some(destination) = href.as_deref().and_then(Destination::from_path) else {
            self.cancel();
            return;
        };
        let within_frame = self
            .document
            .get_element_by_id("main")
            .is_some_and(|main| main.contains(Some(&link)));
        let permitted =
            match &destination {
                Destination::Tab(tab) => {
                    primary
                        || (*tab == View::Posts
                            && within_frame
                            && matches!(self.current.borrow().destination, Destination::Article(_))
                            && link.matches("a.return-link").unwrap_or(false))
                }
                Destination::Article(_) => within_frame
                    && link
                        .matches(
                            "a.article-link, .feature-title > a, a.feature-read, a.archive-entry",
                        )
                        .unwrap_or(false),
            };
        if !permitted {
            self.cancel();
            return;
        }
        event.prevent_default();
        let entry = Entry {
            destination,
            keep_root: self.current.borrow().keep_root,
        };
        if entry == *self.current.borrow() && self.clean_path().as_deref() == Some(entry.address())
        {
            self.cancel();
            self.window.scroll_to_with_x_and_y(0., 0.);
            return;
        }
        self.visit(
            entry,
            Visit::Push {
                focus: event.detail() == 0,
            },
        );
    }

    fn feedback(&self, message: &str, busy: bool) {
        self.status.set_text_content(Some(message));
        if let Some(main) = self.document.get_element_by_id("main") {
            if busy {
                let _ = main.set_attribute("aria-busy", "true");
            } else {
                let _ = main.remove_attribute("aria-busy");
            }
        }
    }

    fn cancel(&self) -> u64 {
        let token = self.generation.get().wrapping_add(1);
        self.generation.set(token);
        self.clear_pending(true);
        self.feedback("", false);
        token
    }

    fn clear_pending(&self, abort: bool) {
        if let Some(pending) = self.pending.borrow_mut().take() {
            self.window.clear_timeout_with_handle(pending.reveal_timer);
            self.window.clear_timeout_with_handle(pending.abort_timer);
            if abort {
                pending.controller.abort();
            }
        }
    }

    fn visit(self: &Rc<Self>, entry: Entry, visit: Visit) {
        let token = self.cancel();
        let Ok(controller) = AbortController::new() else {
            self.feedback("读取失败，请重试。", false);
            return;
        };
        let s = self.clone();
        let reveal = Closure::<dyn FnMut()>::new(move || {
            if s.generation.get() == token {
                s.feedback("正在读取…", true);
            }
        });
        let signal = controller.clone();
        let abort = Closure::<dyn FnMut()>::new(move || signal.abort());
        let Ok(reveal_timer) = self
            .window
            .set_timeout_with_callback_and_timeout_and_arguments_0(
                reveal.as_ref().unchecked_ref(),
                LOAD_DELAY_MS,
            )
        else {
            self.feedback("读取失败，请重试。", false);
            return;
        };
        let Ok(abort_timer) = self
            .window
            .set_timeout_with_callback_and_timeout_and_arguments_0(
                abort.as_ref().unchecked_ref(),
                TIMEOUT_MS,
            )
        else {
            self.window.clear_timeout_with_handle(reveal_timer);
            self.feedback("读取失败，请重试。", false);
            return;
        };
        self.pending.replace(Some(Pending {
            controller: controller.clone(),
            reveal_timer,
            abort_timer,
        }));
        let shell = self.clone();
        spawn_local(async move {
            let result = shell.load(&entry.destination, controller).await;
            // Keep both timer closures alive until their handles are cleared.
            if shell.generation.get() == token {
                shell.clear_pending(false);
                shell.feedback("", false);
                if let Ok(page) = result {
                    shell.present(token, entry, visit, page).await;
                } else {
                    shell.feedback("读取失败，请重试。", false);
                }
            }
            drop((reveal, abort));
        });
    }

    async fn load(&self, destination: &Destination, controller: AbortController) -> Result<Page> {
        let options = RequestInit::new();
        options.set_credentials(RequestCredentials::Omit);
        options.set_mode(RequestMode::SameOrigin);
        options.set_redirect(RequestRedirect::Error);
        options.set_signal(Some(&controller.signal()));
        let response: Response = JsFuture::from(
            self.window
                .fetch_with_str_and_init(destination.path(), &options),
        )
        .await?
        .dyn_into()?;
        let origin = self.window.location().origin()?;
        if response.status() != 200
            || response.redirected()
            || response.url().strip_prefix(&origin) != Some(destination.path())
            || !response
                .headers()
                .get("content-type")?
                .is_some_and(|value| {
                    value
                        .split(';')
                        .next()
                        .is_some_and(|mime| mime.eq_ignore_ascii_case("text/html"))
                })
        {
            return Err(JsValue::UNDEFINED);
        }
        let text = JsFuture::from(response.text()?).await?;
        let page = DomParser::new()?
            .parse_from_string(&required(text.as_string())?, SupportedType::TextHtml)?;
        required(page.query_selector("body[data-cloudink-shell]")?)?;
        required(page.query_selector(&format!(
            ".primary-nav > a[aria-current][href='{}']",
            destination.nav().0.path()
        ))?)?;
        let main = required(page.query_selector(FRAME)?)?;
        if main.get_attribute("data-reader-view").as_deref() != Some(destination.path())
            || main
                .query_selector("script,iframe,object,embed,base,style")?
                .is_some()
        {
            return Err(JsValue::UNDEFINED);
        }
        Ok(Page {
            title: page.title(),
            main,
        })
    }

    async fn present(self: &Rc<Self>, token: u64, entry: Entry, visit: Visit, page: Page) {
        let method = Reflect::get(self.document.as_ref(), &"startViewTransition".into())
            .ok()
            .and_then(|value| value.dyn_into::<Function>().ok());
        let reduced = self
            .window
            .match_media("(prefers-reduced-motion: reduce)")
            .ok()
            .flatten()
            .is_some_and(|query| query.matches());
        let Some(method) = method.filter(|_| !reduced) else {
            self.apply(token, entry, visit, page);
            return;
        };
        let page = Rc::new(RefCell::new(Some(page)));
        let prepared = page.clone();
        let s = self.clone();
        let pending_entry = entry.clone();
        let update = Closure::once(move || {
            if let Some(page) = prepared.borrow_mut().take() {
                s.apply(token, pending_entry.clone(), visit, page);
            }
        });
        if let Ok(transition) = method.call1(self.document.as_ref(), update.as_ref()) {
            if let Ok(ready) = Reflect::get(&transition, &"ready".into())
                && let Ok(ready) = ready.dyn_into::<Promise>()
            {
                spawn_local(async move {
                    let _ = JsFuture::from(ready).await;
                });
            }
            if let Ok(done) = Reflect::get(&transition, &"updateCallbackDone".into())
                && let Ok(done) = done.dyn_into::<Promise>()
            {
                let _ = JsFuture::from(done).await;
            }
        }
        if let Some(page) = page.borrow_mut().take() {
            self.apply(token, entry, visit, page);
        }
    }

    fn apply(&self, token: u64, entry: Entry, visit: Visit, page: Page) {
        if self.generation.get() != token {
            return;
        }
        if self.commit(entry, visit, page).is_err() {
            self.feedback("读取失败，请重试。", false);
        }
    }

    fn commit(&self, entry: Entry, visit: Visit, page: Page) -> Result<()> {
        let path = required(self.clean_path())?;
        let old = required(self.document.get_element_by_id("main"))?;
        let focus = matches!(visit, Visit::Push { focus: true })
            || self
                .document
                .active_element()
                .is_some_and(|active| old.contains(Some(&active)));
        match visit {
            Visit::Push { .. } => {
                self.history.push_state_with_url(
                    &entry.encode().into(),
                    "",
                    Some(entry.address()),
                )?;
            }
            Visit::History if current_history(&self.history, &path).as_ref() != Some(&entry) => {
                return Err(JsValue::UNDEFINED);
            }
            Visit::History => {}
        }
        old.replace_with_with_node_1(&page.main)?;
        self.document.set_title(&page.title);
        let (active, state) = entry.destination.nav();
        for (link, view) in self.links.iter().zip(View::ALL) {
            if view == active {
                link.set_attribute("aria-current", state)?;
            } else {
                link.remove_attribute("aria-current")?;
            }
        }
        self.current.replace(entry);
        if focus && let Some(main) = page.main.dyn_ref::<HtmlElement>() {
            let _ = main.focus();
        }
        self.window.scroll_to_with_x_and_y(0., 0.);
        Ok(())
    }
}
