//! Same-document Studio navigation. The Rust Worker still owns rendering and authorization.
#[path = "../content_switch.rs"]
mod content_switch;
use content_switch::{ReadFeedback, install_dock, listen, read_with_timeout};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
use wasm_bindgen::{JsCast, JsValue, prelude::*};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    AbortController, BeforeUnloadEvent, Document, DomParser, Element, Event, FormData,
    HtmlDialogElement, HtmlElement, HtmlFormElement, HtmlInputElement, HtmlTextAreaElement,
    InputEvent, KeyboardEvent, MouseEvent, Request, RequestCache, RequestCredentials, RequestInit,
    RequestMode, Response, SubmitEvent, SupportedType, Url, UrlSearchParams, Window,
};

type Result<T> = std::result::Result<T, JsValue>;

#[derive(Default)]
struct Load {
    posting: bool,
    search: bool,
    draft: bool,
    auto: bool,
}

const EDITOR_FIELDS: &[&str] = &[
    "draft-title",
    "draft-date",
    "draft-updated",
    "draft-markdown",
    "draft-summary",
    "draft-authors",
];

struct Shell {
    win: Window,
    doc: Document,
    origin: String,
    request: RefCell<Option<AbortController>>,
    generation: Cell<u64>,
    feedback: RefCell<Option<ReadFeedback>>,
    posting: Cell<bool>,
    search_timer: Cell<Option<i32>>,
    search_callback: RefCell<Option<Closure<dyn FnMut()>>>,
    search_form: RefCell<Option<HtmlFormElement>>,
    leaving: Cell<bool>,
    active_draft_save: Cell<bool>,
    autosave_blocked: Cell<bool>,
    autosave_timer: Cell<Option<i32>>,
    autosave_callback: RefCell<Option<Closure<dyn FnMut()>>>,
    queued_navigation: RefCell<Option<(Url, bool)>>,
}

fn node(event: &Event) -> Option<Element> {
    event.target()?.dyn_into().ok()
}

#[wasm_bindgen(start)]
fn start() -> Result<()> {
    let win = web_sys::window().ok_or("browser")?;
    let doc = win.document().ok_or("document")?;
    if doc.query_selector(".studio-shell")?.is_none() {
        return Ok(());
    }
    let shell = Rc::new(Shell {
        origin: win.location().origin()?,
        win,
        doc,
        request: RefCell::new(None),
        generation: Cell::new(0),
        feedback: RefCell::new(None),
        posting: Cell::new(false),
        search_timer: Cell::new(None),
        search_callback: RefCell::new(None),
        search_form: RefCell::new(None),
        leaving: Cell::new(false),
        active_draft_save: Cell::new(false),
        autosave_blocked: Cell::new(false),
        autosave_timer: Cell::new(None),
        autosave_callback: RefCell::new(None),
        queued_navigation: RefCell::new(None),
    });
    let weak = Rc::downgrade(&shell);
    *shell.search_callback.borrow_mut() = Some(Closure::<dyn FnMut()>::new(move || {
        let Some(s) = weak.upgrade() else {
            return;
        };
        s.search_timer.set(None);
        let form = s.search_form.borrow_mut().take();
        if let Some(form) = form.filter(|form| form.is_connected())
            && !s.posting.get()
            && let Some(url) = s.target(&form.get_attribute("action").unwrap_or_default())
        {
            let _ = s.send_form(&form, url, None, false);
        }
    }));
    let weak = Rc::downgrade(&shell);
    *shell.autosave_callback.borrow_mut() = Some(Closure::<dyn FnMut()>::new(move || {
        if let Some(s) = weak.upgrade() {
            s.autosave_timer.set(None);
            if !s.autosave_blocked.get() && s.dirty() {
                let _ = s.save_editor(true);
            }
        }
    }));
    let s = shell.clone();
    listen(&shell.doc, "keydown", move |event| {
        let Some(key) = event.dyn_ref::<KeyboardEvent>() else {
            return;
        };
        if key.key().eq_ignore_ascii_case("s")
            && (key.ctrl_key() || key.meta_key())
            && !key.alt_key()
            && s.doc.get_element_by_id("studio-edit-form").is_some()
        {
            event.prevent_default();
            let _ = s.save_editor(false);
        }
    })?;
    let s = shell.clone();
    listen(&shell.doc, "click", move |event| s.click(event))?;
    let s = shell.clone();
    listen(&shell.doc, "submit", move |event| s.submit(event))?;
    for name in ["input", "compositionstart", "compositionend"] {
        let s = shell.clone();
        listen(&shell.doc, name, move |event| s.input(event))?;
    }
    let s = shell.clone();
    listen(&shell.win, "beforeunload", move |event| {
        if !s.leaving.get()
            && (s.dirty() || s.changed_form())
            && let Some(event) = event.dyn_ref::<BeforeUnloadEvent>()
        {
            event.prevent_default();
            event.set_return_value("");
        }
    })?;
    let s = shell.clone();
    listen(&shell.win, "pagehide", move |_| {
        if !s.posting.get() {
            s.cancel_search_timer();
            s.invalidate();
        }
    })?;
    if let Some(nav) = shell.doc.query_selector(".studio-nav")? {
        install_dock(&shell.win, &nav)?;
    }
    shell.mounted();
    if let Some(root) = shell.doc.query_selector(".studio-shell")? {
        root.set_attribute("data-workbench-ready", "true")?;
    }
    Ok(())
}

impl Shell {
    fn dirty(&self) -> bool {
        let Some(form) = self.doc.get_element_by_id("studio-edit-form") else {
            return false;
        };
        form.has_attribute("data-uncommitted")
            || ["draft-title", "draft-date", "draft-updated"]
                .iter()
                .any(|id| {
                    self.doc
                        .get_element_by_id(id)
                        .and_then(|x| x.dyn_into::<HtmlInputElement>().ok())
                        .is_some_and(|x| x.value() != x.default_value())
                })
            || ["draft-markdown", "draft-summary", "draft-authors"]
                .iter()
                .any(|id| {
                    self.doc
                        .get_element_by_id(id)
                        .and_then(|x| x.dyn_into::<HtmlTextAreaElement>().ok())
                        .is_some_and(|x| {
                            x.default_value()
                                .is_ok_and(|baseline| x.value() != baseline)
                        })
                })
    }

    fn changed_form(&self) -> bool {
        self.doc
            .query_selector("#main form[data-im-changed]")
            .ok()
            .flatten()
            .is_some()
    }

    fn may_navigate(&self) -> bool {
        self.may_leave()
            && (!self.changed_form()
                || self
                    .win
                    .confirm_with_message("当前表单有未保存的修改。确定放弃并切换吗？")
                    .unwrap_or(false))
    }

    fn may_leave(&self) -> bool {
        !self.dirty()
            || self
                .win
                .confirm_with_message(
                    "当前稿件有未保存的修改。确定放弃并切换吗？选「取消」可留在这里保存。",
                )
                .unwrap_or(false)
    }

    fn editor_values(&self) -> Vec<(&'static str, String)> {
        [
            "draft-title",
            "draft-date",
            "draft-updated",
            "draft-markdown",
            "draft-summary",
            "draft-authors",
        ]
        .into_iter()
        .filter_map(|id| {
            let el = self.doc.get_element_by_id(id)?;
            let value = el
                .dyn_ref::<HtmlInputElement>()
                .map(HtmlInputElement::value)
                .or_else(|| {
                    el.dyn_ref::<HtmlTextAreaElement>()
                        .map(HtmlTextAreaElement::value)
                })?;
            Some((id, value))
        })
        .collect()
    }

    fn restore_edit_values(&self, values: &[(&str, String)]) {
        for (id, value) in values {
            if let Some(el) = self.doc.get_element_by_id(id) {
                if let Some(input) = el.dyn_ref::<HtmlInputElement>() {
                    input.set_value(value);
                }
                if let Some(area) = el.dyn_ref::<HtmlTextAreaElement>() {
                    area.set_value(value);
                }
            }
        }
        self.hints();
        self.repaint();
    }

    fn target(&self, href: &str) -> Option<Url> {
        let url = Url::new_with_base(href, &self.origin).ok()?;
        let path = url.pathname();
        (url.origin() == self.origin
            && url.username().is_empty()
            && url.password().is_empty()
            && (path == "/studio" || path.starts_with("/studio/")))
        .then_some(url)
    }

    fn click(self: &Rc<Self>, event: Event) {
        let Some(mouse) = event.dyn_ref::<MouseEvent>() else {
            return;
        };
        if event.default_prevented()
            || mouse.button() != 0
            || mouse.ctrl_key()
            || mouse.meta_key()
            || mouse.shift_key()
            || mouse.alt_key()
        {
            return;
        }
        let Some(element) = node(&event) else { return };
        if let Ok(Some(button)) = element.closest("#studio-show-writing, #studio-show-preview") {
            event.prevent_default();
            self.editor_mode(button.id() == "studio-show-preview");
            return;
        }
        if element
            .closest("[data-close-image]")
            .ok()
            .flatten()
            .is_some()
        {
            if let Some(dialog) = self
                .doc
                .get_element_by_id("studio-image-dialog")
                .and_then(|x| x.dyn_into::<HtmlDialogElement>().ok())
            {
                dialog.close();
            }
            return;
        }
        let Ok(Some(link)) = element.closest(".studio-shell a[href]:not([download]):not([target])")
        else {
            return;
        };
        let Some(href) = link.get_attribute("href") else {
            return;
        };
        if href.starts_with('#') {
            return;
        }
        if let Some(url) = self.target(&href) {
            event.prevent_default();
            if url.pathname().starts_with("/studio/media/") {
                self.image(&url);
                return;
            }
            let search = href.contains("#studio-article-query");
            if self.posting.get() {
                if self.active_draft_save.get() && self.article_form().is_some() {
                    *self.queued_navigation.borrow_mut() = Some((url, search));
                    self.autosave_status("正在保存，成功后切换。");
                }
                return;
            }
            let can_flush = !self.autosave_blocked.get()
                && self.dirty()
                && self
                    .article_form()
                    .is_some_and(|form| form.check_validity());
            if can_flush {
                *self.queued_navigation.borrow_mut() = Some((url, search));
                if !self.save_editor(true) {
                    self.queued_navigation.borrow_mut().take();
                    self.error("保存未发出，当前修改已保留。");
                }
                return;
            }
            if self.may_navigate() {
                self.load(
                    url,
                    None,
                    Load {
                        search,
                        ..Load::default()
                    },
                );
            }
        } else if self.posting.get() || !self.may_navigate() {
            event.prevent_default();
        } else {
            self.leaving.set(true);
        }
    }

    fn submit(self: &Rc<Self>, event: Event) {
        let Some(form) = node(&event).and_then(|x| x.dyn_into::<HtmlFormElement>().ok()) else {
            return;
        };
        if event.default_prevented() || form.closest(".studio-shell").ok().flatten().is_none() {
            return;
        }
        if self.posting.get() {
            event.prevent_default();
            return;
        }
        let action = form.get_attribute("action").unwrap_or_default();
        let Some(url) = self.target(&action) else {
            return;
        };
        if action.ends_with("backup.zip") {
            // Browser-native downloads must keep their attachment semantics.
            return;
        }
        event.prevent_default();
        if form.id() != "studio-edit-form" && !self.may_leave() {
            return;
        }
        let submitter = event
            .dyn_ref::<SubmitEvent>()
            .and_then(SubmitEvent::submitter);
        if form.id() == "studio-edit-form" {
            self.autosave_blocked.set(false);
        }
        if let Err(error) = self.send_form(&form, url, submitter, false) {
            self.error("无法读取表单，输入还在这里。请重试。");
            let _ = error;
        }
    }

    fn send_form(
        self: &Rc<Self>,
        form: &HtmlFormElement,
        url: Url,
        submitter: Option<HtmlElement>,
        auto: bool,
    ) -> Result<()> {
        let data = FormData::new_with_form(form)?;
        if let Some(submitter) = submitter
            && let Some(name) = submitter.get_attribute("name").filter(|s| !s.is_empty())
        {
            data.append_with_str(&name, &submitter.get_attribute("value").unwrap_or_default())?;
        } else if let Some(filter) = form.get_attribute("data-current-filter") {
            data.set_with_str("filter", &filter)?;
        }
        let search = form.has_attribute("data-current-filter");
        let posting = form.method().eq_ignore_ascii_case("POST");
        let body = if posting && form.enctype() == "multipart/form-data" {
            Some(JsValue::from(data))
        } else {
            let query = UrlSearchParams::new()?;
            for row in data.entries() {
                let row = row?;
                // Every field of a URL-encoded Studio form is text.
                let pair: web_sys::js_sys::Array = row.dyn_into()?;
                if let (Some(key), Some(value)) = (pair.get(0).as_string(), pair.get(1).as_string())
                {
                    query.append(&key, &value);
                }
            }
            if posting {
                Some(JsValue::from(query))
            } else {
                url.set_search(&query.to_string().as_string().unwrap_or_default());
                None
            }
        };
        self.load(
            url,
            body,
            Load {
                posting,
                search,
                draft: form.id() == "studio-edit-form",
                auto,
            },
        );
        Ok(())
    }

    fn input(self: &Rc<Self>, event: Event) {
        let Some(element) = node(&event) else { return };
        // Cancel stale reads even before IME text is committed. Never replace
        // the control or run search/autosave partway through composition.
        if !self.posting.get() && self.request.borrow().is_some() {
            self.invalidate();
        }
        if event.type_() == "compositionstart"
            || event
                .dyn_ref::<InputEvent>()
                .is_some_and(InputEvent::is_composing)
        {
            self.cancel_search_timer();
            self.cancel_autosave();
            return;
        }
        if let Ok(Some(form)) = element.closest("#main form[method=post]:not(#studio-edit-form)") {
            let _ = form.set_attribute("data-im-changed", "");
        }
        if element.id() == "draft-markdown" {
            self.repaint();
        }
        self.hints();
        if element
            .closest("#studio-edit-form[data-autosave]")
            .ok()
            .flatten()
            .is_some()
        {
            self.schedule_autosave();
        }
        if element.id() != "studio-article-query" {
            return;
        }
        let Ok(Some(form)) = element.closest("form[data-current-filter]") else {
            return;
        };
        let Ok(form) = form.dyn_into::<HtmlFormElement>() else {
            return;
        };
        // A previous query is superseded as soon as typing resumes.
        self.cancel_search_timer();
        if !self.posting.get() {
            self.invalidate();
            *self.search_form.borrow_mut() = Some(form);
            if let Some(callback) = self.search_callback.borrow().as_ref()
                && let Ok(timer) = self
                    .win
                    .set_timeout_with_callback_and_timeout_and_arguments_0(
                        callback.as_ref().unchecked_ref(),
                        250,
                    )
            {
                self.search_timer.set(Some(timer));
            }
        }
    }

    fn cancel_search_timer(&self) {
        self.search_form.borrow_mut().take();
        if let Some(timer) = self.search_timer.take() {
            self.win.clear_timeout_with_handle(timer);
        }
    }

    fn invalidate(&self) {
        self.feedback.take();
        self.status("");
        self.generation.set(self.generation.get().wrapping_add(1));
        if let Some(request) = self.request.borrow_mut().take() {
            request.abort();
        }
    }

    fn article_form(&self) -> Option<HtmlFormElement> {
        self.doc
            .get_element_by_id("studio-edit-form")
            .filter(|form| form.has_attribute("data-autosave"))
            .and_then(|form| form.dyn_into().ok())
    }

    fn autosave_status(&self, message: &str) {
        if let Some(element) = self
            .doc
            .get_element_by_id("studio-autosave-status")
            .and_then(|e| e.dyn_into::<HtmlElement>().ok())
        {
            element.set_text_content(Some(message));
            element.set_hidden(message.is_empty());
        }
    }

    fn cancel_autosave(&self) {
        if let Some(id) = self.autosave_timer.take() {
            self.win.clear_timeout_with_handle(id);
        }
    }

    fn schedule_autosave(&self) {
        self.cancel_autosave();
        if self.posting.get()
            || self.autosave_blocked.get()
            || !self.dirty()
            || self.article_form().is_none()
        {
            return;
        }
        self.autosave_status("有未保存修改。");
        if let Some(callback) = self.autosave_callback.borrow().as_ref()
            && let Ok(timer) = self
                .win
                .set_timeout_with_callback_and_timeout_and_arguments_0(
                    callback.as_ref().unchecked_ref(),
                    1500,
                )
        {
            self.autosave_timer.set(Some(timer));
        }
    }

    fn save_editor(self: &Rc<Self>, auto: bool) -> bool {
        if self.posting.get() {
            return false;
        }
        let Some(form) = self
            .doc
            .get_element_by_id("studio-edit-form")
            .and_then(|form| form.dyn_into::<HtmlFormElement>().ok())
        else {
            return false;
        };
        if !form.check_validity() {
            if auto {
                self.autosave_status("请补齐必填项后再自动保存。");
            } else {
                form.report_validity();
            }
            return false;
        }
        if !auto {
            self.autosave_blocked.set(false);
        }
        let Some(url) = self.target(&form.get_attribute("action").unwrap_or_default()) else {
            return false;
        };
        self.send_form(&form, url, None, auto).is_ok()
    }

    fn auto_error(&self, message: &str) {
        self.autosave_blocked.set(true);
        self.queued_navigation.borrow_mut().take();
        self.autosave_status("自动保存未完成；请保留当前输入并手动重试。");
        self.error(message);
    }

    fn load(self: &Rc<Self>, url: Url, body: Option<JsValue>, mode: Load) {
        self.cancel_search_timer();
        self.cancel_autosave();
        self.invalidate();
        self.error("");
        self.status(if mode.posting {
            "正在提交。"
        } else {
            "正在加载。"
        });
        self.posting.set(mode.posting);
        self.active_draft_save.set(mode.draft);
        if mode.draft {
            self.autosave_status("正在保存。");
        }
        let s = self.clone();
        let version = self.generation.get();
        // Only a clean, explicit section GET can fall back to a regular link.
        // Never replay submissions, replace a search field, or mask an editor.
        let section = !mode.posting
            && !mode.search
            && self.doc.get_element_by_id("studio-edit-form").is_none()
            && !self.changed_form()
            && matches!(
                url.pathname().as_str(),
                "/studio/"
                    | "/studio/articles"
                    | "/studio/shorts"
                    | "/studio/authors"
                    | "/studio/media"
                    | "/studio/settings"
            );
        let fallback = section.then(|| url.href());
        if section {
            self.feedback
                .replace(ReadFeedback::begin(&self.win, &self.doc));
        }
        let before = self.editor_values();
        spawn_local(async move {
            let result = s.receive(url, body, mode.posting).await;
            if version != s.generation.get() {
                return;
            }
            s.request.borrow_mut().take();
            s.feedback.take();
            s.posting.set(false);
            s.active_draft_save.set(false);
            let newer: Vec<_> = s
                .editor_values()
                .into_iter()
                .filter(|(id, value)| {
                    before
                        .iter()
                        .find(|(old, _)| id == old)
                        .is_some_and(|(_, old)| value != old)
                })
                .collect();
            if !mode.posting && !newer.is_empty() {
                s.error("加载期间稿件有新输入，已保留在当前编辑器。");
                s.schedule_autosave();
                return;
            }
            let reply_code = result.as_ref().map(|(_, _, status)| *status).unwrap_or(0);
            let outcome = match result {
                Ok(response) if mode.auto => s.apply_auto_response(response, &newer),
                Ok(response) => s
                    .mount_response(response, mode.search, !mode.posting && !mode.search)
                    .map(|()| {
                        if !newer.is_empty() {
                            s.restore_edit_values(&newer);
                        }
                    }),
                Err(_) => Err("网络请求未完成，当前输入已保留。请核对最近版本后重试。".into()),
            };
            match outcome {
                Ok(()) if mode.draft && reply_code >= 400 => {
                    s.autosave_blocked.set(true);
                    s.queued_navigation.borrow_mut().take();
                    s.autosave_status("没有保存，请检查提示。");
                }
                Ok(()) => {
                    s.status("工作台已更新。");
                    if mode.draft {
                        s.autosave_blocked.set(false);
                        s.autosave_status(if mode.auto {
                            "已自动保存。"
                        } else {
                            "已保存。"
                        });
                        let pending = s.queued_navigation.borrow_mut().take();
                        if let Some((url, search)) = pending {
                            if !s.dirty() {
                                s.load(
                                    url,
                                    None,
                                    Load {
                                        search,
                                        ..Load::default()
                                    },
                                );
                            } else {
                                *s.queued_navigation.borrow_mut() = Some((url, search));
                                if !s.save_editor(true) {
                                    s.auto_error("新输入尚未保存，没有切换页面。");
                                }
                            }
                        } else if s.dirty() {
                            s.schedule_autosave();
                        }
                    } else if !mode.posting {
                        s.autosave_blocked.set(false);
                    }
                }
                Err(message) if mode.draft => s.auto_error(&message),
                Err(message) => {
                    s.error(&message);
                    if let Some(href) = fallback.filter(|_| !s.changed_form() && !s.dirty()) {
                        let _ = s.win.location().assign(&href);
                    }
                }
            }
        });
    }

    fn apply_auto_response(
        &self,
        response: (String, String, u16),
        newer: &[(&str, String)],
    ) -> std::result::Result<(), String> {
        let (href, html, status) = &response;
        let unavailable = || "保存响应不能确认，当前输入已保留。".to_owned();
        if *status == 401
            || self
                .target(href)
                .is_some_and(|u| u.pathname() == "/studio/login")
        {
            return Err("登录已失效；未保存输入仍在编辑器。请先复制稿件再登录。".into());
        }
        let incoming = DomParser::new()
            .map_err(|_| unavailable())?
            .parse_from_string(html, SupportedType::TextHtml)
            .map_err(|_| unavailable())?;
        if *status >= 400 {
            return Err(incoming
                .query_selector(".studio-edit-error")
                .ok()
                .flatten()
                .and_then(|el| el.text_content())
                .unwrap_or_else(|| {
                    if *status == 409 {
                        "这篇稿件已在其他标签页更新，未覆盖新版本；你的输入仍保留。".into()
                    } else {
                        unavailable()
                    }
                }));
        }
        let rev = incoming
            .query_selector("#studio-edit-form input[name=revision]")
            .map_err(|_| unavailable())?
            .and_then(|el| el.dyn_into::<HtmlInputElement>().ok())
            .ok_or_else(unavailable)?;
        let current_form = self
            .doc
            .get_element_by_id("studio-edit-form")
            .ok_or_else(unavailable)?;
        let old_revision = current_form
            .query_selector("input[name=revision]")
            .map_err(|_| unavailable())?
            .and_then(|el| el.dyn_into::<HtmlInputElement>().ok());
        let focus = self.editor_focus();
        if let Some(current) = old_revision {
            // Advance the CAS token and baselines without replacing the active editor.
            current.set_value(&rev.value());
            let _ = current_form.remove_attribute("data-uncommitted");
            for &id in EDITOR_FIELDS {
                let Some(original) = incoming.get_element_by_id(id) else {
                    continue;
                };
                let Some(field) = self.doc.get_element_by_id(id) else {
                    continue;
                };
                let more = newer
                    .iter()
                    .find_map(|(key, value)| (*key == id).then_some(value.as_str()));
                if let (Some(field), Some(original)) = (
                    field.dyn_ref::<HtmlInputElement>(),
                    original.dyn_ref::<HtmlInputElement>(),
                ) {
                    let baseline = original.default_value();
                    field.set_default_value(&baseline);
                    let desired = more.unwrap_or(&baseline);
                    if field.value() != desired {
                        field.set_value(desired);
                    }
                }
                if let (Some(field), Some(original)) = (
                    field.dyn_ref::<HtmlTextAreaElement>(),
                    original.dyn_ref::<HtmlTextAreaElement>(),
                ) && let Ok(baseline) = original.default_value()
                {
                    let _ = field.set_default_value(&baseline);
                    let desired = more.unwrap_or(&baseline);
                    if field.value() != desired {
                        field.set_value(desired);
                    }
                }
            }
            if let (Ok(Some(current)), Ok(Some(fresh))) = (
                self.doc.query_selector(".studio-save-state"),
                incoming.query_selector(".studio-save-state"),
            ) {
                if let Some(parent) = current.parent_node() {
                    let _ = parent.replace_child(&fresh, &current);
                }
            }
        } else {
            // First save must swap the create form for one with the stable article ID.
            self.mount_response(response, false, false)?;
            self.restore_edit_values(newer);
        }
        if let Some((id, start, end)) = focus {
            self.restore_focus(&id, start, end);
        }
        self.hints();
        self.repaint();
        Ok(())
    }

    fn editor_focus(&self) -> Option<(String, Option<u32>, Option<u32>)> {
        let el = self.doc.active_element()?;
        if !EDITOR_FIELDS.contains(&el.id().as_str()) {
            return None;
        }
        if let Some(input) = el.dyn_ref::<HtmlInputElement>() {
            return Some((
                el.id(),
                input.selection_start().ok().flatten(),
                input.selection_end().ok().flatten(),
            ));
        }
        let textarea = el.dyn_ref::<HtmlTextAreaElement>()?;
        Some((
            el.id(),
            textarea.selection_start().ok().flatten(),
            textarea.selection_end().ok().flatten(),
        ))
    }

    fn restore_focus(&self, id: &str, start: Option<u32>, end: Option<u32>) {
        let Some(el) = self.doc.get_element_by_id(id) else {
            return;
        };
        if let Some(html) = el.dyn_ref::<HtmlElement>() {
            let _ = html.focus();
        }
        if let (Some(start), Some(end)) = (start, end) {
            if let Some(input) = el.dyn_ref::<HtmlInputElement>() {
                let _ = input.set_selection_range(start, end);
            }
            if let Some(area) = el.dyn_ref::<HtmlTextAreaElement>() {
                let _ = area.set_selection_range(start, end);
            }
        }
    }

    async fn receive(
        &self,
        url: Url,
        body: Option<JsValue>,
        posting: bool,
    ) -> Result<(String, String, u16)> {
        let controller = AbortController::new()?;
        let options = RequestInit::new();
        options.set_mode(RequestMode::SameOrigin);
        options.set_credentials(RequestCredentials::SameOrigin);
        options.set_cache(RequestCache::NoStore);
        options.set_method(if posting { "POST" } else { "GET" });
        options.set_signal(Some(&controller.signal()));
        if let Some(body) = body {
            options.set_body(&body);
        }
        url.set_hash("");
        let request = Request::new_with_str_and_init(&url.href(), &options)?;
        *self.request.borrow_mut() = Some(controller.clone());
        let receive = async {
            let response: Response = JsFuture::from(self.win.fetch_with_request(&request))
                .await?
                .dyn_into()?;
            let href = response.url();
            let status = response.status();
            let html = JsFuture::from(response.text()?)
                .await?
                .as_string()
                .ok_or("body")?;
            Ok((href, html, status))
        };
        if posting {
            receive.await
        } else {
            read_with_timeout(&self.win, controller, receive).await
        }
    }

    fn mount_response(
        &self,
        (href, html, status): (String, String, u16),
        search: bool,
        navigate: bool,
    ) -> std::result::Result<(), String> {
        let old_editor = self.doc.get_element_by_id("studio-edit-form").is_some();
        if (status == 401
            || self
                .target(&href)
                .is_some_and(|u| u.pathname() == "/studio/login"))
            && old_editor
        {
            return Err(
                "登录已失效。为保护输入，本页没有跳转；请先复制未保存内容，再重新登录。".into(),
            );
        }
        if self
            .target(&href)
            .is_some_and(|u| u.pathname() == "/studio/login")
        {
            self.leaving.set(true);
            let _ = self.win.location().assign("/studio/login");
            return Ok(());
        }
        let error = || "无法加载工作台，当前内容已保留。".to_owned();
        if self.target(&href).is_none() {
            return Err(error());
        }
        let parsed = DomParser::new()
            .map_err(|_| error())?
            .parse_from_string(&html, SupportedType::TextHtml)
            .map_err(|_| error())?;
        let incoming = parsed
            .query_selector(".studio-shell main.studio-main#main")
            .map_err(|_| error())?;
        let Some(incoming) = incoming else {
            return Err(parsed
                .query_selector("h1, [role=alert]")
                .ok()
                .flatten()
                .and_then(|x| x.text_content())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(error));
        };
        if incoming
            .query_selector("script,iframe,object,embed")
            .map_err(|_| error())?
            .is_some()
        {
            return Err(error());
        }
        if navigate {
            let _ = incoming.set_attribute("data-im-enter", "");
        }
        let current = self.doc.get_element_by_id("main").ok_or_else(error)?;
        current
            .parent_node()
            .ok_or_else(error)?
            .replace_child(&incoming, &current)
            .map_err(|_| error())?;
        // Keep the shell and browser URL stable. Only update the active rail state and main region.
        if let Ok(menu) = self.doc.query_selector_all(".studio-nav a[href]") {
            for i in 0..menu.length() {
                let Some(link) = menu.item(i).and_then(|n| n.dyn_into::<Element>().ok()) else {
                    continue;
                };
                let active = link.get_attribute("href").is_some_and(|path| {
                    self.target(&href).is_some_and(|current| {
                        let actual = current.pathname();
                        actual == path || actual.starts_with(&format!("{path}/"))
                    })
                });
                if active {
                    let _ = link.set_attribute("aria-current", "location");
                } else {
                    let _ = link.remove_attribute("aria-current");
                }
            }
        }
        if let Ok(menus) = self.doc.query_selector_all(".studio-quick-menu[open]") {
            for i in 0..menus.length() {
                if let Some(menu) = menus.item(i).and_then(|el| el.dyn_into::<Element>().ok()) {
                    let _ = menu.remove_attribute("open");
                }
            }
        }
        self.mounted();
        self.doc.set_title(&parsed.title());
        if navigate {
            self.win.scroll_to_with_x_and_y(0., 0.);
        }
        if search {
            if let Some(input) = self
                .doc
                .get_element_by_id("studio-article-query")
                .and_then(|x| x.dyn_into::<HtmlInputElement>().ok())
            {
                let _ = input.focus();
            }
        } else if let Ok(main) = incoming.dyn_into::<HtmlElement>() {
            let _ = main.focus();
        }
        Ok(())
    }

    fn mounted(&self) {
        if self.doc.get_element_by_id("studio-edit-form").is_some() {
            self.editor_mode(false);
            for id in ["studio-live-page", "studio-live-switch"] {
                if let Some(e) = self
                    .doc
                    .get_element_by_id(id)
                    .and_then(|x| x.dyn_into::<HtmlElement>().ok())
                {
                    e.set_hidden(false);
                }
            }
        }
        self.hints();
    }

    fn editor_mode(&self, preview: bool) {
        if let Some(panes) = self.doc.get_element_by_id("studio-editor-panes") {
            let _ =
                panes.set_attribute("data-live-view", if preview { "preview" } else { "write" });
        }
        for (id, selected) in [
            ("studio-show-writing", !preview),
            ("studio-show-preview", preview),
        ] {
            if let Some(button) = self.doc.get_element_by_id(id) {
                let _ =
                    button.set_attribute("aria-pressed", if selected { "true" } else { "false" });
            }
        }
        self.repaint();
    }

    fn repaint(&self) {
        let Some(source) = self
            .doc
            .get_element_by_id("draft-markdown")
            .and_then(|x| x.dyn_into::<HtmlTextAreaElement>().ok())
        else {
            return;
        };
        let Some(output) = self.doc.get_element_by_id("studio-live-output") else {
            return;
        };
        let Some(hint) = self
            .doc
            .get_element_by_id("studio-live-hint")
            .and_then(|x| x.dyn_into::<HtmlElement>().ok())
        else {
            return;
        };
        let markdown = source.value();
        let message = if markdown.len() > 128 * 1024 {
            Some("正文超过 128 KiB。")
        } else if markdown.trim().is_empty() {
            Some("输入 Markdown 后在这里预览。")
        } else {
            None
        };
        hint.set_hidden(message.is_none());
        if let Some(message) = message {
            hint.set_text_content(Some(message));
            output.set_text_content(None);
        } else {
            let media = self
                .doc
                .get_element_by_id("studio-editor-panes")
                .is_some_and(|p| p.has_attribute("data-private-media"));
            let html = crate::markdown::render_live(&markdown, media).html;
            output.set_inner_html(&html);
        }
    }

    fn hints(&self) {
        let dirty = self.dirty();
        if let Some(desc) = self.doc.get_element_by_id("studio-live-description") {
            desc.set_text_content(Some(if dirty {
                "当前稿件有未保存的修改"
            } else {
                "仅预览当前正文"
            }));
        }
        if let Ok(hints) = self.doc.query_selector_all("[data-draft-switch-hint]") {
            for i in 0..hints.length() {
                if let Some(e) = hints.item(i).and_then(|n| n.dyn_into::<HtmlElement>().ok()) {
                    e.set_hidden(!dirty);
                }
            }
        }
    }

    fn image(&self, url: &Url) {
        if let Some(img) = self.doc.get_element_by_id("studio-image-dialog-content") {
            let _ = img.set_attribute("src", &url.href());
        }
        if let Some(dialog) = self
            .doc
            .get_element_by_id("studio-image-dialog")
            .and_then(|x| x.dyn_into::<HtmlDialogElement>().ok())
        {
            let _ = dialog.show_modal();
        }
    }

    fn error(&self, message: &str) {
        if let Some(e) = self
            .doc
            .get_element_by_id("studio-workspace-error")
            .and_then(|x| x.dyn_into::<HtmlElement>().ok())
        {
            e.set_text_content(Some(message));
            e.set_hidden(message.is_empty());
        }
    }

    fn status(&self, message: &str) {
        if let Some(e) = self.doc.get_element_by_id("studio-workspace-status") {
            e.set_text_content(Some(message));
        }
    }
}
