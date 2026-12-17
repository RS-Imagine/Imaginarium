//! Public search is a transient layer, not a history entry. Keep rendering,
//! indexing and publication rules on the same Dioxus endpoint as GET /search/.
use super::*;
use std::{cell::Cell, collections::VecDeque};
use web_sys::{FocusOptions, HtmlDialogElement, KeyboardEvent};

// Use native required/pattern validation until the shell can display our
// inline status. Search links live outside the swapped reader content.
pub(super) fn prepare_page(doc: &Document) {
    let form = doc.query_selector("form.reader-search").ok().flatten();
    if let Some(form) = &form {
        let _ = form.set_attribute("novalidate", "");
    }
    let (popup, controls) = if form.is_some() {
        ("false", "query")
    } else {
        ("dialog", "reader-search-dialog")
    };
    if let Ok(openers) = doc.query_selector_all("[data-reader-search-open]") {
        for index in 0..openers.length() {
            if let Some(node) = openers.item(index) {
                let opener = node.unchecked_ref::<Element>();
                let _ = opener.set_attribute("aria-haspopup", popup);
                let _ = opener.set_attribute("aria-controls", controls);
            }
        }
    }
}

pub(super) struct Search {
    shell: Rc<Shell>,
    dialog: HtmlDialogElement,
    input: HtmlInputElement,
    status: Element,
    results: Element,
    opener: RefCell<Option<HtmlElement>>,
    composing: Cell<bool>,
    timer: Cell<Option<i32>>,
    pending: RefCell<Option<(String, AbortController)>>,
    current_path: RefCell<String>,
    // Keep search terms out of browser history. Store a bounded set of
    // page-local bookmarks, not old search results or article text.
    bookmarks: RefCell<VecDeque<(u32, String, i32)>>,
}

impl Search {
    pub(super) fn install(shell: &Rc<Shell>) -> Result<Rc<Self>> {
        let doc = &shell.document;
        let get = |id: &str| required(doc.get_element_by_id(id));
        let pane = Rc::new(Self {
            shell: shell.clone(),
            dialog: get("reader-search-dialog")?.dyn_into()?,
            input: get("reader-search-input")?.dyn_into()?,
            status: get("reader-search-status")?,
            results: get("reader-search-results")?,
            opener: RefCell::default(),
            composing: Cell::default(),
            timer: Cell::default(),
            pending: RefCell::default(),
            current_path: RefCell::default(),
            bookmarks: RefCell::default(),
        });
        let form = get("reader-search-form")?;
        let p = pane.clone();
        listen(&form, "submit", move |e| {
            e.prevent_default();
            if !p.composing.get() {
                p.submit();
            }
        })?;
        let p = pane.clone();
        listen(&pane.input, "compositionstart", move |_| {
            p.composing.set(true);
            p.reset();
        })?;
        // Reuse one timer callback. A final input event after compositionend
        // merely reschedules it; no intermediate IME candidate is requested.
        let p = pane.clone();
        let run = Rc::new(Closure::<dyn FnMut()>::new(move || {
            p.timer.set(None);
            p.submit();
        }));
        for name in ["input", "compositionend"] {
            let p = pane.clone();
            let run = run.clone();
            listen(&pane.input, name, move |_| {
                if name == "compositionend" {
                    p.composing.set(false);
                }
                p.reset();
                if !p.composing.get() && !p.input.value().trim().is_empty() {
                    let timer = p
                        .shell
                        .window
                        .set_timeout_with_callback_and_timeout_and_arguments_0(
                            run.as_ref().as_ref().unchecked_ref(),
                            200,
                        );
                    p.timer.set(timer.ok());
                }
            })?;
        }
        let p = pane.clone();
        listen(doc, "keydown", move |e| {
            if let Some(key) = e.dyn_ref::<KeyboardEvent>() {
                p.key(key);
            }
        })?;
        listen(&pane.results, "focusout", move |e| {
            if let Some(link) = target(&e, "[data-search-active]") {
                let _ = link.remove_attribute("data-search-active");
            }
        })?;
        let p = pane.clone();
        listen(&pane.dialog, "close", move |_| {
            if !p.dialog.open() {
                p.finish();
            }
        })?;
        for event in ["pagehide", "popstate"] {
            let p = pane.clone();
            listen(&shell.window, event, move |_| p.close())?;
        }
        Ok(pane)
    }

    fn open(&self, from: Option<Element>) -> bool {
        if let Ok(Some(field)) = self
            .shell
            .document
            .query_selector("form.reader-search #query")
        {
            self.shell.cancel();
            let field = field.unchecked_ref::<HtmlInputElement>();
            let _ = field.focus();
            field.select();
            return true;
        }
        if !self.dialog.open() {
            if self.dialog.show_modal().is_err() {
                return false;
            }
            self.shell.cancel();
            self.opener.replace(from.and_then(|e| e.dyn_into().ok()));
        }
        let _ = self.input.focus();
        let _ = self.input.select();
        true
    }

    fn close(&self) {
        if self.dialog.open() {
            self.dialog.close();
            self.finish();
        }
    }

    fn finish(&self) {
        self.composing.set(false);
        self.input.set_value("");
        self.reset();
        if let Some(from) = self.opener.take().filter(|e| e.is_connected()) {
            let options = FocusOptions::new();
            options.set_prevent_scroll(true);
            let _ = from.focus_with_options(&options);
        }
    }

    pub(super) fn control(self: &Rc<Self>, event: &MouseEvent) -> bool {
        if !self.dialog.open() {
            return target(event, "button[data-reader-search-open]")
                .is_some_and(|button| self.open(Some(button)));
        }
        if target(event, "[data-reader-search-close]").is_some() {
            self.close();
        } else if target(event, "[data-reader-search-clear]").is_some() {
            self.clear();
        } else if let Some(path) = target(event, "[data-reader-search-retry]")
            .and_then(|b| b.get_attribute("data-reader-search-retry"))
        {
            self.request(path);
        } else if event.target().as_ref() == Some(self.dialog.as_ref()) {
            let r = self.dialog.get_bounding_client_rect();
            let (x, y) = (f64::from(event.client_x()), f64::from(event.client_y()));
            if x < r.left() || x > r.right() || y < r.top() || y > r.bottom() {
                self.close();
            }
        } else {
            return false;
        }
        true
    }

    // Called only for plain, unmodified same-origin reader activations.
    pub(super) fn link(self: &Rc<Self>, link: &Element, url: &Url) -> bool {
        if !self.dialog.open() {
            return url.pathname() == "/search/"
                && url.search().is_empty()
                && url.hash().is_empty()
                && self.open(Some(link.clone()));
        }
        if url.pathname() == "/search/" {
            if url.search().is_empty() {
                self.clear();
            } else {
                self.request(url.pathname() + &url.search());
            }
            return true;
        }
        if link.has_attribute("data-reader-search-result") && article_detail(&url.pathname()) {
            let token = {
                let mut saved = self.bookmarks.borrow_mut();
                let id = saved.back().map_or(1, |(id, _, _)| id + 1);
                let y = self
                    .results
                    .closest(".search-scroll")
                    .ok()
                    .flatten()
                    .map_or(0, |el| el.scroll_top());
                if saved.len() == 8 {
                    saved.pop_front();
                }
                saved.push_back((id, self.current_path.borrow().clone(), y));
                id
            };
            self.close();
            self.shell.read(
                url.pathname() + &url.search(),
                url.hash(),
                Vec::new(),
                Visit::SearchResult(token),
            );
            return true;
        }
        self.close();
        false
    }

    pub(super) fn restore(self: &Rc<Self>, token: u32) {
        let Some((_, path, y)) = self
            .bookmarks
            .borrow()
            .iter()
            .find(|(id, _, _)| *id == token)
            .cloned()
        else {
            return;
        };
        let opener = self
            .shell
            .document
            .query_selector("[data-reader-search-open]")
            .ok()
            .flatten();
        if let Ok(url) = Url::new_with_base(
            &path,
            &self.shell.window.location().href().unwrap_or_default(),
        ) && let Some(q) = url.search_params().get("q")
            && self.open(opener)
        {
            self.input.set_value(&q);
            self.fetch_page(path, y);
        }
    }

    fn key(&self, key: &KeyboardEvent) {
        if key.default_prevented()
            || key.is_composing()
            || self.composing.get()
            || key.alt_key()
            || key.shift_key()
        {
            return;
        }
        if key.ctrl_key() || key.meta_key() {
            if key.key().eq_ignore_ascii_case("k")
                && self.open(self.shell.document.active_element())
            {
                key.prevent_default();
            }
            return;
        }
        if !self.dialog.open() {
            return;
        }
        // Escape in a native search field can otherwise clear the text first.
        if key.key() == "Escape" {
            key.prevent_default();
            self.close();
            return;
        }
        if self.results.has_attribute("inert")
            || !matches!(key.key().as_str(), "ArrowUp" | "ArrowDown")
        {
            return;
        }
        let Ok(links) = self
            .results
            .query_selector_all("a[data-reader-search-result]")
        else {
            return;
        };
        if links.length() == 0 {
            return;
        }
        let Some(current) = self.shell.document.active_element() else {
            return;
        };
        let n = links.length();
        let selected = (0..n).find(|&i| links.item(i).as_ref() == Some(current.as_ref()));
        if selected.is_none() && !self.input.is_same_node(Some(&current)) {
            return;
        }
        key.prevent_default();
        let next = if key.key() == "ArrowDown" {
            selected.map_or(0, |i| i + 1)
        } else {
            selected.unwrap_or(n).wrapping_sub(1)
        };
        if let Some(el) = links
            .item(next)
            .and_then(|e| e.dyn_into::<HtmlElement>().ok())
        {
            let _ = el.set_attribute("data-search-active", "");
            let _ = el.focus();
        } else {
            let _ = self.input.focus();
        }
    }

    fn clear(&self) {
        self.input.set_value("");
        self.reset();
        let _ = self.input.focus();
    }

    fn reset(&self) {
        let _ = self.input.remove_attribute("aria-invalid");
        if let Some(id) = self.timer.take() {
            self.shell.window.clear_timeout_with_handle(id);
        }
        if let Some((_, controller)) = self.pending.take() {
            controller.abort();
        }
        if self.input.value().trim().is_empty() {
            let _ = self.dialog.remove_attribute("data-has-query");
            self.status.set_text_content(None);
            self.clear_results();
        } else {
            // Preserve the tray and summary height while typing. Announce a
            // single busy transition; never activate the previous query's hits.
            let _ = self.dialog.set_attribute("data-has-query", "");
            if !self.results.has_attribute("aria-busy") {
                self.status.set_text_content(Some("正在搜索…"));
                let _ = self.results.set_attribute("aria-busy", "true");
                let _ = self.results.set_attribute("inert", "");
            }
        }
    }

    fn clear_results(&self) {
        self.results.set_text_content(None);
        let _ = self.results.remove_attribute("aria-busy");
        let _ = self.results.remove_attribute("inert");
    }

    fn submit(self: &Rc<Self>) {
        let value = self.input.value();
        let keyword = value.trim();
        if keyword.is_empty() {
            self.clear();
            let _ = self.input.set_attribute("aria-invalid", "true");
            self.status.set_text_content(Some("请输入关键词"));
        } else if let Ok(params) = web_sys::UrlSearchParams::new() {
            params.set("q", keyword);
            self.request(format!("/search/?{}", params.to_string()));
        }
    }

    fn request(self: &Rc<Self>, path: String) {
        self.fetch_page(path, 0);
    }

    fn fetch_page(self: &Rc<Self>, path: String, offset: i32) {
        if !self.dialog.open() || !path.starts_with("/search/?") {
            return;
        }
        // Enter may follow the debounced request. Join only a still-pending
        // identical URL: a settled result or error is always searchable again.
        if self
            .pending
            .borrow()
            .as_ref()
            .is_some_and(|(url, _)| *url == path)
        {
            let _ = self.input.focus();
            return;
        }
        self.reset();
        let _ = self.input.focus();
        let Ok(controller) = AbortController::new() else {
            return;
        };
        self.pending
            .replace(Some((path.clone(), controller.clone())));
        let p = self.clone();
        spawn_local(async move {
            let page = p.shell.load(&path, controller.clone(), true).await;
            if !p.dialog.open()
                || p.pending
                    .borrow()
                    .as_ref()
                    .is_none_or(|(_, active)| active != &controller)
            {
                return;
            }
            p.pending.take();
            p.clear_results();
            if page.and_then(|doc| p.render(doc, offset)).is_ok() {
                p.current_path.replace(path);
            } else {
                p.status.set_text_content(Some("暂时无法搜索，请重试。"));
                if let Ok(button) = p.shell.document.create_element("button") {
                    let _ = button.set_attribute("type", "button");
                    let _ = button.set_attribute("data-reader-search-retry", &path);
                    button.set_text_content(Some("重试"));
                    let _ = p.results.append_child(&button);
                }
            }
        });
    }

    fn render(&self, page: Document, offset: i32) -> Result<()> {
        let body = required(page.get_element_by_id("reader-search-response"))?;
        if body.query_selector("script,iframe,object,embed")?.is_some() {
            return Err(JsValue::UNDEFINED);
        }
        let summary = required(body.query_selector("[data-reader-search-summary]")?)?;
        self.status
            .set_text_content(summary.text_content().as_deref());
        summary.remove();
        body.remove_attribute("id")?;
        self.results.append_child(&body)?;
        if let Some(scroll) = self.results.closest(".search-scroll")? {
            scroll.set_scroll_top(offset);
        }
        Ok(())
    }
}
