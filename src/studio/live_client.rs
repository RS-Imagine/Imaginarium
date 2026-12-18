//! Same-document Studio navigation. The Rust Worker still owns rendering and authorization.
#[path = "../content_switch.rs"]
mod content_switch;
#[path = "editor_tools.rs"]
mod editor_tools;
#[path = "media_client.rs"]
mod media_client;
#[path = "publish_client.rs"]
mod publish_client;
#[path = "short_client.rs"]
mod short_client;
#[path = "split_scroll.rs"]
mod split_scroll;
use crate::content::STUDIO_URL;
use content_switch::{ReadFeedback, focus_fragment, install_dock, listen, read_with_timeout};
use publish_client::Release;
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
};
use wasm_bindgen::{JsCast, JsValue, prelude::*};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    AbortController, BeforeUnloadEvent, Document, DomParser, Element, Event, FormData,
    HtmlDialogElement, HtmlElement, HtmlFormElement, HtmlInputElement, HtmlTextAreaElement,
    InputEvent, KeyboardEvent, MouseEvent, Request, RequestCache, RequestCredentials, RequestInit,
    RequestMode, Response, SubmitEvent, SupportedType, Url, UrlSearchParams, Window,
};

use web_sys::js_sys::{Function, Promise};

type Result<T> = std::result::Result<T, JsValue>;

#[derive(Default)]
enum MarkdownModule {
    #[default]
    Needed,
    Loading,
    Ready(Function),
    Unavailable,
}

#[derive(Default)]
struct Load {
    posting: bool,
    search: bool,
    refresh: bool,
    close_short: bool,
    article_preview: bool,
    withdraw: bool,
    deleting: bool,
    draft: bool,
    auto: bool,
    logout: bool,
    release: Option<Release>,
    submitter: Option<HtmlElement>,
    confirmation: Option<&'static str>,
}

// Keep the native label, focus and button dimensions. The request owns its
// visual state, including when an obsolete read is aborted or a POST fails.
struct PendingButton(Element);

impl PendingButton {
    fn start(button: &Element) -> Self {
        let _ = button.set_attribute("aria-busy", "true");
        let _ = button.set_attribute("aria-disabled", "true");
        Self(button.clone())
    }
}

impl Drop for PendingButton {
    fn drop(&mut self) {
        let _ = self.0.remove_attribute("aria-busy");
        let _ = self.0.remove_attribute("aria-disabled");
    }
}

const EDITOR_FIELDS: &[&str] = &[
    "draft-title",
    "draft-date",
    "draft-updated",
    "draft-slug",
    "draft-markdown",
    "draft-summary",
    "draft-authors",
];

struct Shell {
    myself: Weak<Shell>,
    load_markdown: Function,
    markdown: RefCell<MarkdownModule>,
    win: Window,
    doc: Document,
    origin: String,
    request: RefCell<Option<AbortController>>,
    generation: Cell<u64>,
    picker_generation: Cell<u64>,
    picker_until: Cell<f64>,
    media_changes: Option<web_sys::BroadcastChannel>,
    gallery: RefCell<Option<web_sys::IntersectionObserver>>,
    feedback: RefCell<Option<ReadFeedback>>,
    posting: Cell<bool>,
    edited_while_posting: Cell<bool>,
    composing: Cell<bool>,
    short_list_read: Cell<bool>,
    word_timer: Cell<Option<i32>>,
    word_callback: RefCell<Option<Closure<dyn FnMut()>>>,
    search_timer: Cell<Option<i32>>,
    search_callback: RefCell<Option<Closure<dyn FnMut()>>>,
    search_form: RefCell<Option<HtmlFormElement>>,
    leaving: Cell<bool>,
    active_draft_save: Cell<bool>,
    autosave_blocked: Cell<bool>,
    autosave_timer: Cell<Option<i32>>,
    autosave_callback: RefCell<Option<Closure<dyn FnMut()>>>,
    queued_navigation: RefCell<Option<(Url, bool)>>,
    split: RefCell<Option<split_scroll::SplitScroll>>,
    preview_observer: RefCell<Option<web_sys::ResizeObserver>>,
    desktop: Option<web_sys::MediaQueryList>,
}

fn node(event: &Event) -> Option<Element> {
    event.target()?.dyn_into().ok()
}

#[wasm_bindgen]
pub fn start_studio(load_markdown: Function) -> Result<()> {
    let win = web_sys::window().ok_or("browser")?;
    let doc = win.document().ok_or("document")?;
    if doc.query_selector(".studio-shell")?.is_none() {
        return Ok(());
    }
    let origin = win.location().origin()?;
    let desktop = win.match_media("(min-width: 62rem)").ok().flatten();
    let shell = Rc::new_cyclic(|myself| Shell {
        myself: myself.clone(),
        load_markdown,
        markdown: RefCell::default(),
        origin,
        desktop,
        win,
        doc,
        request: RefCell::new(None),
        generation: Cell::new(0),
        picker_generation: Cell::new(0),
        picker_until: Cell::new(0.),
        media_changes: web_sys::BroadcastChannel::new("imaginarium-studio-media").ok(),
        gallery: RefCell::new(None),
        feedback: RefCell::new(None),
        posting: Cell::new(false),
        edited_while_posting: Cell::new(false),
        composing: Cell::new(false),
        short_list_read: Cell::new(false),
        word_timer: Cell::new(None),
        word_callback: RefCell::new(None),
        search_timer: Cell::new(None),
        search_callback: RefCell::new(None),
        search_form: RefCell::new(None),
        leaving: Cell::new(false),
        active_draft_save: Cell::new(false),
        autosave_blocked: Cell::new(false),
        autosave_timer: Cell::new(None),
        autosave_callback: RefCell::new(None),
        queued_navigation: RefCell::new(None),
        split: RefCell::new(None),
        preview_observer: RefCell::new(None),
    });
    let weak = Rc::downgrade(&shell);
    *shell.word_callback.borrow_mut() = Some(Closure::<dyn FnMut()>::new(move || {
        let Some(s) = weak.upgrade() else { return };
        s.word_timer.set(None);
        if !s.composing.get()
            && let Some(count) = s.doc.get_element_by_id("studio-article-count")
            && let Some(source) = s
                .doc
                .get_element_by_id("draft-markdown")
                .and_then(|x| x.dyn_into::<HtmlTextAreaElement>().ok())
        {
            s.update_word_count(&count, &source.value());
        }
    }));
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
        s.editor_key(key);
        if key.key().eq_ignore_ascii_case("s")
            && (key.ctrl_key() || key.meta_key())
            && !key.alt_key()
            && !key.is_composing()
            && s.doc
                .get_element_by_id("studio-edit-form")
                .is_some_and(|form| form.client_width() > 0)
        {
            event.prevent_default();
            let _ = s.save_editor(false);
        }
    })?;
    // WebKit may leave a focused field under the sticky toolbar even with
    // scroll-margin. Only realign on focus, never while the reader scrolls.
    let s = shell.clone();
    listen(&shell.doc, "focusin", move |event| {
        if let Some(field) = node(&event)
            && matches!(field.id().as_str(), "draft-title" | "draft-summary")
            && let Ok(Some(bar)) = s
                .doc
                .query_selector(".studio-article-editor .studio-editor-heading")
            && field.get_bounding_client_rect().top() < bar.get_bounding_client_rect().bottom() + 6.
        {
            field.scroll_into_view();
        }
    })?;
    let s = shell.clone();
    listen(&shell.doc, "click", move |event| s.click(event))?;
    let s = shell.clone();
    listen(&shell.doc, "submit", move |event| s.submit(event))?;
    let s = shell.clone();
    listen(&shell.doc, "change", move |event| {
        if node(&event).is_some_and(|el| el.id() == "draft-authors") {
            let _ = s.sync_byline(true);
        }
    })?;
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
        s.forget_picker();
        if !s.posting.get() {
            s.cancel_search_timer();
            s.invalidate();
        }
    })?;
    if let Some(nav) = shell.doc.query_selector(".studio-nav")? {
        install_dock(&shell.win, &nav)?;
    }
    for name in ["pointerover", "pointerout"] {
        listen(&shell.doc, name, media_client::usage_hover)?;
    }
    shell.install_picker()?;
    // Switching across the article breakpoint must not leave a hidden
    // pressed tab or inactive split-pane scroll listeners behind.
    if let Some(desktop) = &shell.desktop {
        let s = shell.clone();
        let _ = listen(desktop, "change", move |_| {
            if let Some(panes) = s.doc.get_element_by_id("studio-editor-panes")
                && let Some(view) = panes.get_attribute("data-live-view")
                && s.available_view(&view) != view
            {
                s.set_view("write");
            }
        });
    }
    // The short editor is a CSS container: it can show both panes even
    // in write mode. Refresh on reveal, not on every window resize.
    let weak = Rc::downgrade(&shell);
    let reveal = Closure::<dyn FnMut()>::new(move || {
        if let Some(s) = weak.upgrade()
            && let Some(page) = s.doc.get_element_by_id("studio-live-page")
            && page.has_attribute("data-stale")
            && page.client_width() > 0
        {
            s.repaint();
        }
    })
    .into_js_value();
    shell
        .preview_observer
        .replace(web_sys::ResizeObserver::new(reveal.unchecked_ref()).ok());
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
            || ["draft-title", "draft-date", "draft-updated", "draft-slug"]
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

    fn may_navigate(&self, submitting: Option<&HtmlFormElement>) -> bool {
        if submitting.is_none_or(|form| form.id() != "studio-edit-form") && !self.may_leave() {
            return false;
        }
        let other_changes = self
            .doc
            .query_selector_all("#main form[data-im-changed]")
            .is_ok_and(|forms| {
                (0..forms.length()).any(|i| {
                    submitting.is_none_or(|form| !form.is_same_node(forms.item(i).as_ref()))
                })
            });
        !other_changes
            || self
                .win
                .confirm_with_message("当前表单有未保存的修改。确定放弃并切换吗？")
                .unwrap_or(false)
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
        EDITOR_FIELDS
            .iter()
            .copied()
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

    fn target(&self, href: &str) -> Option<Url> {
        let url = Url::new_with_base(href, &self.origin).ok()?;
        let path = url.pathname();
        (url.origin() == self.origin
            && url.username().is_empty()
            && url.password().is_empty()
            && (path == STUDIO_URL || path.starts_with("/studio/")))
        .then_some(url)
    }

    fn select_article(&self, link: &Element, id: &str) -> Result<()> {
        let panel = self.doc.get_element_by_id(id).ok_or("article")?;
        if let Some(active) = self
            .doc
            .query_selector("[data-select-article][aria-current]")?
        {
            active.remove_attribute("aria-current")?;
        }
        if let Some(previous) = self
            .doc
            .query_selector(".studio-article-selection:not([hidden])")?
        {
            previous.set_attribute("hidden", "")?;
        }
        link.set_attribute("aria-current", "true")?;
        panel.remove_attribute("hidden")?;
        let bounds = panel.get_bounding_client_rect();
        if bounds.top() > self.win.inner_height()?.as_f64().unwrap_or_default() - 100.
            || bounds.bottom() < 0.
        {
            focus_fragment(&self.doc, &format!("#{id}"));
        }
        Ok(())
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
        if element.has_attribute("data-date-field")
            && let Some(calendar) = element.dyn_ref::<HtmlInputElement>()
        {
            if calendar.show_picker().is_ok() {
                event.prevent_default();
            }
            return;
        }
        if let Ok(Some(button)) = element.closest("button[data-markdown]")
            && let Some(command) = button.get_attribute("data-markdown")
        {
            event.prevent_default();
            self.markdown_action(&command);
            return;
        }
        if self.media_click(&element) {
            event.prevent_default();
            return;
        }
        if let Ok(Some(button)) = element.closest("#studio-live-switch button") {
            event.prevent_default();
            self.set_view(match button.id().as_str() {
                "studio-show-preview" => "preview",
                "studio-show-info" => "info",
                "studio-show-split" => "split",
                _ => "write",
            });
            return;
        }
        if let Ok(Some(button)) =
            element.closest("#studio-byline-options button[data-byline-choice]")
        {
            event.prevent_default();
            let _ = self.toggle_byline(&button);
            return;
        }
        if element.id() == "studio-download-draft" {
            event.prevent_default();
            if self.download_draft().is_err() {
                self.error("无法下载原稿，请先复制正文。");
            }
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
        let Ok(Some(link)) = element.closest(
            ".studio-shell a[href]:not([download]):not([target]), a.skip-link[href='#main']",
        ) else {
            return;
        };
        let editor = link.get_attribute("data-article-editor");
        let Some(href) = editor.clone().or_else(|| link.get_attribute("href")) else {
            return;
        };
        if let Some(id) = link.get_attribute("data-select-article")
            && self.select_article(&link, &id).is_ok()
        {
            event.prevent_default();
            return;
        }
        if href.starts_with('#') {
            event.prevent_default();
            if !self.posting.get() {
                self.cancel_search_timer();
                self.invalidate();
            }
            focus_fragment(&self.doc, &href);
            return;
        }
        if let Some(url) = self.target(&href) {
            event.prevent_default();
            if url.pathname().starts_with("/studio/media/") {
                self.image(&url);
                return;
            }
            let search = matches!(
                url.hash().as_str(),
                "#studio-article-query" | "#studio-short-query"
            ) || link
                .closest("#studio-short-list .studio-pager")
                .ok()
                .flatten()
                .is_some();
            if link.has_attribute("aria-busy") {
                return;
            }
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
            if (search && self.short_list().is_some()) || self.may_navigate(None) {
                let close_short = link
                    .closest("#studio-short-composer :is(.studio-short-cancel, .studio-back-icon)")
                    .ok()
                    .flatten()
                    .is_some();
                if close_short {
                    url.set_pathname("/studio/shorts/new");
                }
                self.load(
                    url,
                    None,
                    Load {
                        search,
                        close_short,
                        article_preview: editor.is_some(),
                        ..Load::default()
                    },
                );
            }
        } else if self.posting.get() || !self.may_navigate(None) {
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
        if form.class_name() == "studio-media-delete" {
            event.prevent_default();
            if self.delete_media(&form).is_err() {
                self.error("无法读取图片信息，请刷新图库。");
            }
            return;
        }
        if form.id() == "studio-media-upload" {
            event.prevent_default();
            self.upload_batch();
            return;
        }
        if form
            .closest("#studio-media-picker")
            .ok()
            .flatten()
            .is_some()
        {
            event.prevent_default();
            self.picker_submit(&form);
            return;
        }
        let submitter = event
            .dyn_ref::<SubmitEvent>()
            .and_then(SubmitEvent::submitter);
        if self.posting.get()
            || submitter.as_ref().is_some_and(|button| {
                button.get_attribute("aria-disabled").as_deref() == Some("true")
            })
        {
            event.prevent_default();
            if self.active_draft_save.get()
                && submitter
                    .is_some_and(|button| button.matches(".studio-publish").unwrap_or(false))
            {
                self.error("正在保存草稿，请在保存完成后再点发布。");
            }
            return;
        }
        // Validate after opening the disclosure so native feedback can focus
        // the invalid field. Without Wasm the server returns the expanded form.
        if form.id() == "site-form"
            && let Ok(Some(field)) = self.doc.query_selector("[form=site-form]:invalid")
            && let Ok(Some(group)) = field.closest("details")
        {
            event.prevent_default();
            let _ = group.set_attribute("open", "");
            form.report_validity();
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
        if action == publish_client::SITE_PUBLISH && self.changed_form() {
            self.error("当前有未保存的修改，请先保存后再发布。");
            return;
        }
        let filtering = form.has_attribute("data-current-filter") && self.short_list().is_some();
        let quick = form.closest(".studio-short-card").ok().flatten().is_some();
        if quick
            && self.dirty()
            && let Ok(Some(_)) = form.closest(".studio-short-card:has([aria-current])")
        {
            self.error("正在编辑这条短记。请在编辑器里发布，或先保存修改。");
            return;
        }
        if self.composing.get() || (!filtering && !quick && !self.may_navigate(Some(&form))) {
            return;
        }
        if form.id() == "studio-edit-form" {
            if submitter
                .as_ref()
                .and_then(|e| e.get_attribute("name"))
                .as_deref()
                == Some("publish")
                && let Some(field) = self
                    .doc
                    .get_element_by_id("draft-slug")
                    .and_then(|e| e.dyn_into::<HtmlInputElement>().ok())
                && field.value().trim().is_empty()
            {
                self.set_view("info");
                let _ = field.focus();
                self.error("请在「文章信息」中填写文章地址，再发布。");
                return;
            }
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
        let release = submitter
            .as_ref()
            .filter(|button| button.matches(".studio-publish").unwrap_or(false))
            .map(|button| Release::new(button, &url, &data))
            .transpose()?;
        if let Some(submitter) = &submitter
            && let Some(name) = submitter.get_attribute("name").filter(|s| !s.is_empty())
        {
            data.append_with_str(&name, &submitter.get_attribute("value").unwrap_or_default())?;
        } else if let Some(filter) = form.get_attribute("data-current-filter") {
            data.set_with_str("filter", &filter)?;
        }
        let withdraw = form.id() == "studio-edit-form" && data.has("withdraw");
        let deleting = form.id() == "studio-edit-form" && data.has("delete");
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
        let path = url.pathname();
        let logout = posting && path == "/studio/logout";
        let draft = form.id() == "studio-edit-form" && !deleting;
        // Ctrl/Cmd+S has no native submitter. Never animate a manual action
        // for background autosaves or take over the publication receipt UI.
        let submitter = if auto || release.is_some() {
            None
        } else if draft && submitter.is_none() {
            form.query_selector("button[type=submit]:not([name])")?
                .and_then(|button| button.dyn_into().ok())
        } else {
            submitter
        };
        let confirmation = match path.as_str() {
            _ if !posting || release.is_some() || auto => None,
            "/studio/media" => Some("#studio-rename-confirmation"),
            "/studio/settings" => Some("[data-saved-group=''][role=status]"),
            "/studio/settings/icon" | "/studio/settings/icon/reset" => {
                Some("[data-saved-group=appearance][role=status]")
            }
            "/studio/authors" => Some("[data-saved-group=byline][role=status]"),
            _ if draft && !withdraw => Some("#studio-save-confirmation"),
            _ if path.ends_with("/legacy-link") => Some("#studio-alias-confirmation"),
            _ if path.ends_with("/publication") => Some("#studio-withdraw-confirmation"),
            _ => None,
        };
        self.load(
            url,
            body,
            Load {
                posting,
                search,
                draft,
                submitter,
                confirmation,
                withdraw,
                deleting,
                auto,
                logout,
                release,
                ..Load::default()
            },
        );
        Ok(())
    }

    fn input(self: &Rc<Self>, event: Event) {
        let Some(element) = node(&event) else { return };
        if let Some(id) = element.get_attribute("data-date-field")
            && let Some(calendar) = element.dyn_ref::<HtmlInputElement>()
            && let Some(field) = self.doc.get_element_by_id(&id)
            && let Some(text) = field.dyn_ref::<HtmlInputElement>()
        {
            text.set_value(&calendar.value().replace('-', "/"));
        } else if matches!(element.id().as_str(), "draft-date" | "draft-updated") {
            self.sync_calendars();
        }
        if element.has_attribute("data-formatting") {
            return;
        }
        if element.id() == "studio-image" {
            self.setup_upload();
        } else if element.id() == "site-icon-upload" {
            let _ = self.stage_icon(None);
        }
        if element
            .closest("#studio-media-picker")
            .ok()
            .flatten()
            .is_some()
        {
            self.forget_picker();
            return;
        }
        // Cancel stale reads even before IME text is committed. Never replace
        // the control or run search/autosave partway through composition.
        let in_composer = element.closest("#studio-short-composer").ok().flatten();
        if let Ok(Some(form)) = element.closest("#studio-edit-form") {
            publish_client::reset(&form);
        }
        if let Some(pane) = &in_composer {
            let _ = pane.set_attribute("data-open", "");
        }
        if !self.posting.get()
            && self.request.borrow().is_some()
            && !(in_composer.is_some() && self.short_list_read.get())
        {
            self.invalidate();
        }
        if self.posting.get() {
            self.edited_while_posting.set(true);
        }
        self.composing.set(
            event.type_() == "compositionstart"
                || event
                    .dyn_ref::<InputEvent>()
                    .is_some_and(InputEvent::is_composing),
        );
        if self.composing.get() {
            self.cancel_search_timer();
            self.cancel_autosave();
            return;
        }
        // The publication slug and settings across multiple disclosures
        // share a form by ID, including select and textarea controls.
        let form = element
            .get_attribute("form")
            .and_then(|id| self.doc.get_element_by_id(&id))
            .or_else(|| element.closest("form").ok().flatten());
        if let Some(form) = form
            && form
                .matches("#main form[method=post]:not(#studio-edit-form)")
                .unwrap_or(false)
        {
            let _ = form.set_attribute("data-im-changed", "");
        }
        if element.id() == "draft-markdown" {
            self.repaint();
        } else if element.id() == "draft-authors" {
            let _ = self.sync_byline(false);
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
        if !matches!(
            element.id().as_str(),
            "studio-article-query" | "studio-short-query"
        ) {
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

    fn finish_feedback(&self) {
        self.feedback.take();
        if let Some(main) = self.doc.get_element_by_id("main") {
            let _ = main.remove_attribute("aria-busy");
        }
    }

    fn invalidate(&self) {
        self.finish_feedback();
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
            || self.composing.get()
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
        if self.posting.get() || self.composing.get() {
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
                let reason = self
                    .doc
                    .get_element_by_id("draft-markdown")
                    .and_then(|e| e.dyn_into::<HtmlTextAreaElement>().ok())
                    .and_then(|body| body.validation_message().ok())
                    .filter(|s| !s.is_empty());
                self.autosave_status(reason.as_deref().unwrap_or("请补齐必填项后再自动保存。"));
            } else {
                if form.has_attribute("data-immersive") {
                    self.markdown_action("immersive");
                }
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
        self.status(if let Some(release) = &mode.release {
            release.start(&self.doc);
            "正在发布。"
        } else if mode.posting {
            "正在提交。"
        } else {
            "正在加载。"
        });
        self.posting.set(mode.posting);
        self.edited_while_posting.set(false);
        self.active_draft_save
            .set(mode.draft && !mode.withdraw && mode.release.is_none());
        if mode.withdraw {
            self.autosave_status("正在取消发布。");
        } else if mode.draft && mode.release.is_none() {
            self.autosave_status("正在保存。");
        }
        let s = self.clone();
        let version = self.generation.get();
        let list_only = mode.search && self.short_list().is_some();
        self.short_list_read.set(list_only);
        // Use delayed feedback for all clean reads, including editor, preview
        // and pagination. Never obscure an active search box or unsaved input.
        if !mode.posting && !mode.refresh && (list_only || (!self.dirty() && !self.changed_form()))
        {
            let results = if mode.search {
                self.doc
                    .query_selector(
                        ".studio-list-surface > :is(.studio-draft-list, div.studio-empty)",
                    )
                    .ok()
                    .flatten()
            } else if url.pathname().starts_with("/studio/shorts/") {
                self.short_composer().map(|pane| {
                    if pane.client_width() == 0
                        && let Some(card) = self
                            .doc
                            .active_element()
                            .and_then(|el| el.closest(".studio-short-card").ok().flatten())
                    {
                        return card;
                    }
                    pane
                })
            } else {
                None
            };
            if !mode.search || results.is_some() {
                let path = url.pathname();
                let layout = match path.as_str() {
                    STUDIO_URL | "/studio/" | "/studio/articles" => "drafts",
                    "/studio/shorts" => "shorts",
                    "/studio/articles/new" => "editor",
                    path if path.ends_with("/edit") && path.starts_with("/studio/articles/") => {
                        "editor"
                    }
                    _ => "single",
                };
                let tab = matches!(
                    path.as_str(),
                    STUDIO_URL
                        | "/studio/articles"
                        | "/studio/shorts"
                        | "/studio/media"
                        | "/studio/settings"
                )
                .then(|| {
                    self.doc
                        .query_selector(&format!(".studio-nav a[href='{path}']"))
                        .ok()
                        .flatten()
                })
                .flatten()
                .filter(|_| results.is_none());
                self.feedback.replace(ReadFeedback::begin(
                    &self.win, &self.doc, results, layout, tab,
                ));
            }
        }
        if !mode.auto
            && mode.release.is_none()
            && self.feedback.borrow().is_none()
            && let Some(main) = self.doc.get_element_by_id("main")
        {
            let _ = main.set_attribute("aria-busy", "true");
        }
        let pending = mode
            .submitter
            .as_ref()
            .map(|button| PendingButton::start(button));
        let before = self.editor_values();
        spawn_local(async move {
            let url_path = url.pathname();
            let result = s.receive(url, body, mode.posting, false).await;
            drop(pending);
            if version != s.generation.get() {
                return;
            }
            s.request.borrow_mut().take();
            s.finish_feedback();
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
            if !mode.posting && !list_only && !newer.is_empty() {
                s.error("加载期间稿件有新输入，已保留在当前编辑器。");
                s.schedule_autosave();
                return;
            }
            // A slow settings / upload response must not erase subsequent edits.
            let focused = mode
                .release
                .as_ref()
                .is_some_and(|release| release.focused(&s.doc));
            let outcome = if mode.posting
                && !mode.draft
                && !mode.logout
                && s.edited_while_posting.get()
                && !mode.release.as_ref().is_some_and(Release::site)
            {
                Err("提交期间有新输入，已保留在当前页面。请核对提交结果。".into())
            } else {
                match result {
                    Ok(response) => s.mount_response(response, &mode, &newer),
                    Err(_) => Err("网络请求未完成，当前输入已保留。请核对最近版本后重试。".into()),
                }
            };
            if !mode.refresh {
                s.status("");
            }
            if outcome.is_ok()
                && mode.posting
                && (mode.draft || url_path.ends_with("/publication"))
                && !mode.release.as_ref().is_some_and(|release| release.quick)
            {
                s.refresh_short_list();
            }
            if let Some(release) = &mode.release {
                let _ = release.finish(&s, outcome.is_ok(), focused, mode.draft);
            }
            match outcome {
                Ok(()) => {
                    if let Some(notice) = mode.confirmation
                        && !s.leaving.get()
                        && (!mode.draft || !s.dirty())
                        && let Ok(Some(content)) = s.doc.query_selector(notice)
                        && let Some(text) = content.text_content()
                    {
                        s.confirm(&text);
                    } else if mode.deleting {
                        s.confirm("草稿已删除。");
                    } else if mode.release.is_none() && !mode.refresh {
                        s.status("工作台已更新。");
                    }
                    if mode.withdraw {
                        let message = if s.dirty() {
                            "已取消发布，仍有未保存修改。"
                        } else {
                            "已取消发布。"
                        };
                        s.autosave_status(message);
                        s.confirm(message);
                        return;
                    }
                    if mode.draft {
                        s.autosave_blocked.set(false);
                        s.autosave_status(if mode.auto { "已自动保存。" } else { "" });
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
                Err(message) if mode.withdraw => {
                    s.autosave_status("撤回未确认。");
                    s.error(&message);
                }
                Err(message) if mode.draft && mode.release.is_some() => {
                    s.autosave_blocked.set(true);
                    s.queued_navigation.borrow_mut().take();
                    s.autosave_status("");
                    s.error(&message);
                }
                Err(message) if mode.draft => s.auto_error(&message),
                Err(message) => s.error(&message),
            }
        });
    }

    // Preserve the actual writing controls on first save, manual save and
    // autosave. Replacing even a focused-then-restored textarea loses IME state,
    // the native undo stack and the soft keyboard on some mobile browsers.
    fn update_editor(&self, incoming: &Element, newer: &[(&str, String)]) -> Result<()> {
        let old = self
            .doc
            .get_element_by_id("studio-edit-form")
            .ok_or("editor")?;
        let form = incoming
            .query_selector("#studio-edit-form")?
            .ok_or("editor")?;
        let action = form.get_attribute("action").ok_or("action")?;
        let token = old
            .query_selector("input[name=revision], input[name=draft_id]")?
            .ok_or("token")?;
        let revision = form
            .query_selector("input[name=revision]")?
            .ok_or("revision")?;
        let path = self
            .target(&old.get_attribute("action").ok_or("action")?)
            .ok_or("path")?
            .pathname();
        let expected = match path.strip_suffix("/new") {
            Some(base) => format!("{base}/{}/edit", token.get_attribute("value").ok_or("id")?),
            None => path,
        };
        if self
            .target(&action)
            .is_none_or(|url| url.pathname() != expected)
        {
            return Err("wrong draft".into());
        }
        if form.has_attribute("data-withdrawn") {
            // The returned page acknowledges a gate change, not a saved
            // draft. Never replace input, baseline or version in this branch.
            for selector in [".studio-editor-heading", ".studio-article-release"] {
                old.query_selector(selector)?
                    .ok_or("editor")?
                    .replace_with_with_node_1(
                        &form.query_selector(selector)?.ok_or("editor")?.into(),
                    )?;
            }
            if let Some(label) = old.query_selector("#studio-save-confirmation")? {
                label.set_text_content(Some("上次保存"));
            }
            return Ok(());
        }
        old.set_attribute("action", &action)?;
        old.replace_child(&revision, &token)?;
        old.remove_attribute("data-uncommitted")?;
        if let Some(error) = old.query_selector(".studio-edit-error")? {
            error.remove();
        }
        for selector in [
            ".studio-editor-heading",
            ".studio-save-state",
            "#draft-date-hint",
            ".studio-picker-nav",
            ".studio-article-release",
        ] {
            if let (Some(current), Some(fresh)) = (
                old.query_selector(selector)?,
                form.query_selector(selector)?,
            ) {
                current.replace_with_with_node_1(&fresh)?;
            }
        }
        for &id in EDITOR_FIELDS {
            let Some(original) = incoming.query_selector(&format!("#{id}"))? else {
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
                field.set_read_only(original.read_only());
                let desired = if original.read_only() {
                    &baseline
                } else {
                    more.unwrap_or(&baseline)
                };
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
        let _ = self.sync_byline(true);
        self.sync_calendars();
        self.hints();
        self.repaint();
        Ok(())
    }

    // Keep the search control and its ancestors connected. Update their
    // siblings (including empty state, status, context and pagination) from
    // one validated server response, without a focus / blur cycle.
    fn update_filter(&self, incoming: &Element) -> Result<bool> {
        let Some(input) = self
            .doc
            .query_selector("#studio-article-query, #studio-short-query")?
        else {
            return Ok(false);
        };
        let Some(fresh) = incoming.query_selector(&format!("#{}", input.id()))? else {
            return Ok(false);
        };
        let value = fresh.dyn_ref::<HtmlInputElement>().ok_or("input")?.value();
        let control = input.dyn_ref::<HtmlInputElement>().ok_or("input")?;
        if control.value().trim() != value {
            control.set_value(&value);
        }
        control.set_default_value(&value);
        let (mut current, mut next) = (input, fresh);
        while !matches!(current.id().as_str(), "main" | "studio-short-list") {
            if let Some(filter) = next.get_attribute("data-current-filter") {
                current.set_attribute("data-current-filter", &filter)?;
            }
            while let Some(sibling) = current.previous_element_sibling() {
                sibling.remove();
            }
            while let Some(sibling) = current.next_element_sibling() {
                sibling.remove();
            }
            while let Some(sibling) = next.next_element_sibling() {
                current
                    .parent_element()
                    .ok_or("parent")?
                    .append_child(&sibling)?;
            }
            while let Some(sibling) = next.previous_element_sibling() {
                current
                    .parent_element()
                    .ok_or("parent")?
                    .prepend_with_node_1(&sibling)?;
            }
            current = current.parent_element().ok_or("parent")?;
            next = next.parent_element().ok_or("parent")?;
        }
        Ok(true)
    }

    async fn receive(
        &self,
        url: Url,
        body: Option<JsValue>,
        posting: bool,
        picker: bool,
    ) -> Result<(String, String, u16, Option<String>)> {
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
        request.headers().set("X-Imaginarium-View", "main")?;
        if !posting && !picker && self.short_list_read.get() {
            request.headers().set("X-Imaginarium-Results", "shorts")?;
        }
        // A picker must not abort or take over an in-flight draft save.
        if !picker {
            *self.request.borrow_mut() = Some(controller.clone());
        }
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
            let receipt = response.headers().get("X-Imaginarium-Published")?;
            Ok((href, html, status, receipt))
        };
        let result = if posting {
            receive.await
        } else {
            read_with_timeout(&self.win, controller, receive).await
        };
        if posting && let Ok(signal) = web_sys::BroadcastChannel::new("imaginarium-public") {
            let _ = signal.post_message(&JsValue::NULL);
            signal.close();
        }
        // Even a dropped response may have committed. Share only a signal,
        // never image URLs, content, session identifiers or form tokens.
        if posting && matches!(url.pathname().as_str(), "/studio/media" | "/studio/logout") {
            self.forget_picker();
            if let Some(channel) = &self.media_changes {
                let _ = channel.post_message(&JsValue::NULL);
            }
        }
        if let Ok((href, _, status, _)) = &result
            && (matches!(*status, 401 | 403)
                || self
                    .target(href)
                    .is_some_and(|u| u.pathname() == "/studio/login"))
        {
            self.forget_picker();
        }
        result
    }

    fn mount_response(
        &self,
        (href, html, status, receipt): (String, String, u16, Option<String>),
        mode: &Load,
        newer: &[(&str, String)],
    ) -> std::result::Result<(), String> {
        let error = || "无法加载工作台，当前内容已保留。".to_owned();
        let url = self.target(&href).ok_or_else(error)?;
        let login = url.pathname() == "/studio/login";
        if (status == 401 || login)
            && (!mode.logout || self.edited_while_posting.get())
            && (mode.release.is_some()
                || self.doc.get_element_by_id("studio-edit-form").is_some()
                || self.changed_form())
        {
            return Err(
                "登录已失效。为保护输入，本页没有跳转；请先复制未保存内容，再重新登录。".into(),
            );
        }
        if login {
            self.leaving.set(true);
            let _ = self.win.location().replace("/studio/login");
            return Ok(());
        }
        let parsed = DomParser::new()
            .map_err(|_| error())?
            .parse_from_string(&html, SupportedType::TextHtml)
            .map_err(|_| error())?;
        let incoming = parsed
            .query_selector(".studio-shell main.studio-main#main")
            .map_err(|_| error())?;
        if status >= 400 || incoming.is_none() {
            return Err(parsed
                .query_selector("[role=alert]:not([hidden])")
                .ok()
                .flatten()
                .or_else(|| parsed.query_selector("h1").ok().flatten())
                .and_then(|x| x.text_content())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(error));
        }
        let incoming = incoming.ok_or_else(error)?;
        if mode.deleting
            && (status != 200
                || !matches!(
                    incoming.query_selector(".studio-list-masthead"),
                    Ok(Some(_))
                ))
        {
            return Err("未收到删除确认，请刷新列表核对。".into());
        }
        if incoming
            .query_selector("script,iframe,object,embed")
            .map_err(|_| error())?
            .is_some()
        {
            return Err(error());
        }
        // A successful fetch alone doesn't prove the write succeeded. Keep
        // the current form if a redirect omitted its server confirmation.
        if let Some(notice) = mode.confirmation
            && (status != 200
                || incoming
                    .query_selector(notice)
                    .map_err(|_| error())?
                    .is_none())
        {
            return Err("未收到操作确认，已保留输入。请先核对结果再重试。".into());
        }
        if mode.withdraw
            && !matches!(
                incoming.query_selector("#studio-edit-form[data-withdrawn]"),
                Ok(Some(_))
            )
        {
            return Err("取消发布未确认，请先核对公开版本。".into());
        }
        if let Some(release) = &mode.release {
            release.check(status, receipt.as_deref(), &incoming, self, newer)?;
            if release.site() {
                if url.pathname() != publish_client::SITE_PUBLISH {
                    return Err(error());
                }
                let _ = content_switch::sync_site_icon(&self.doc, &parsed);
                if self.edited_while_posting.get() {
                    return release
                        .sync_settings(&self.doc, &incoming)
                        .map_err(|_| error());
                }
            }
            if release.quick {
                self.update_short_list(&incoming, true)
                    .map_err(|_| error())?;
                return release.sync_quick(&self.doc).map_err(|_| error());
            }
        }
        if mode.draft {
            self.update_editor(&incoming, newer)
                .map_err(|_| "保存响应不能确认，当前输入已保留。".to_owned())?;
            if self.short_composer().is_none() {
                self.sync_title(&incoming);
            }
            if let Some(pane) = self.short_composer() {
                if let Some(id) = self
                    .doc
                    .get_element_by_id("studio-edit-form")
                    .and_then(|form| form.get_attribute("data-short"))
                {
                    let _ = pane.set_attribute("data-current", &id);
                    let _ = self.mark_short(&pane);
                }
            }
            return Ok(());
        }
        if let Some(pane) = self.short_composer() {
            if mode.search {
                return self
                    .update_short_list(&incoming, mode.refresh)
                    .map_err(|_| error());
            }
            if url.pathname().starts_with("/studio/shorts/") {
                return self
                    .switch_short(&incoming, pane, &url.pathname(), mode.close_short)
                    .map_err(|_| error());
            }
        }
        if mode.search && self.update_filter(&incoming).map_err(|_| error())? {
            return Ok(());
        }
        let navigate = mode.deleting || (!mode.search && !mode.posting);
        if navigate {
            let _ = incoming.set_attribute("data-im-enter", "");
        }
        let current = self.doc.get_element_by_id("main").ok_or_else(error)?;
        if mode.posting
            && let Ok(groups) = current.query_selector_all(".studio-settings details[open]")
        {
            for i in 0..groups.length() {
                if let Some(group) = groups.item(i).and_then(|n| n.dyn_into::<Element>().ok())
                    && let Some(next) = parsed.get_element_by_id(&group.id())
                {
                    let _ = next.set_attribute("open", "");
                }
            }
        }
        current
            .parent_node()
            .ok_or_else(error)?
            .replace_child(&incoming, &current)
            .map_err(|_| error())?;
        if matches!(
            url.pathname().as_str(),
            "/studio/settings" | "/studio/authors"
        ) {
            let _ = content_switch::sync_site_icon(&self.doc, &parsed);
        }
        // Use the server's section, not the URL: /studio/authors lives in Settings.
        let selected = parsed
            .query_selector(".studio-nav a[aria-current]")
            .ok()
            .flatten()
            .and_then(|link| link.get_attribute("href"));
        if let Ok(menu) = self.doc.query_selector_all(".studio-nav a[href]") {
            for i in 0..menu.length() {
                let Some(link) = menu.item(i).and_then(|n| n.dyn_into::<Element>().ok()) else {
                    continue;
                };
                if link.get_attribute("href") == selected {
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
        if mode.article_preview {
            self.editor_mode(true);
        }
        // A directly opened editor would otherwise reload a deleted draft.
        if mode.deleting
            && let Ok(path) = self.win.location().pathname()
            && path.ends_with("/edit")
            && let Ok(history) = self.win.history()
        {
            let _ = history.replace_state_with_url(&JsValue::NULL, "", Some(&href));
        }
        self.sync_title(&incoming);
        if navigate {
            self.win.scroll_to_with_x_and_y(0., 0.);
        }
        if navigate && let Ok(main) = incoming.dyn_into::<HtmlElement>() {
            content_switch::focus(&main);
        }
        Ok(())
    }

    fn sync_title(&self, incoming: &Element) {
        // A swap retains the shell and URL. Only a settings response supplies
        // a new saved site name. Other partial responses omit the branding read.
        if let Some(title) = self.doc.get_element_by_id("site-title")
            && let Some(input) = title.dyn_ref::<HtmlInputElement>()
        {
            let name = input.default_value();
            let label = format!("{name} Studio");
            for link in [".wordmark", ".workspace-brand"] {
                if let Ok(Some(link)) = self.doc.query_selector(link) {
                    let _ = link.set_attribute("aria-label", &label);
                    if let Ok(Some(text)) = link.query_selector(".site-name") {
                        text.set_text_content(Some(&label));
                    }
                    if let Ok(Some(mark)) = link.query_selector(".brand-mark:not(:has(img))") {
                        mark.set_text_content(Some(&name.chars().take(1).collect::<String>()));
                    }
                }
            }
        }
        if let Ok(Some(text)) = self.doc.query_selector(".wordmark .site-name")
            && let Some(label) = text.text_content()
        {
            let page = incoming
                .get_attribute("data-page-title")
                .unwrap_or_default();
            if page.is_empty() || self.win.location().pathname().as_deref() == Ok(STUDIO_URL) {
                self.doc.set_title(&label);
            } else {
                self.doc.set_title(&format!("{page} · {label}"));
            }
        }
    }

    fn mounted(&self) {
        self.split.borrow_mut().take();
        self.mount_gallery();
        if let Some(observer) = self.preview_observer.borrow().as_ref() {
            observer.disconnect();
            if self.doc.get_element_by_id("studio-short-count").is_some()
                && let Some(page) = self.doc.get_element_by_id("studio-live-page")
            {
                observer.observe(&page);
            }
        }
        self.setup_upload();
        if let Some(trigger) = self.doc.get_element_by_id("studio-choose-image") {
            let _ = trigger.remove_attribute("hidden");
        }
        if self.doc.get_element_by_id("studio-edit-form").is_some() {
            self.editor_mode(false);
            self.sync_calendars();
            let _ = self.sync_byline(true);
            for id in [
                "studio-live-page",
                "studio-live-switch",
                "studio-byline-options",
                "studio-download-draft",
            ] {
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

    // The named text field is the sole form value. Native date inputs
    // provide the calendar without imposing the browser locale on the hint.
    fn sync_calendars(&self) {
        for id in ["draft-date", "draft-updated"] {
            if let Some(field) = self.doc.get_element_by_id(id)
                && let Some(text) = field.dyn_ref::<HtmlInputElement>()
                && let Ok(Some(picker)) = self
                    .doc
                    .query_selector(&format!("[data-date-field='{id}']"))
                && let Some(calendar) = picker.dyn_ref::<HtmlInputElement>()
            {
                calendar.set_value(&text.value().replace('/', "-"));
            }
        }
    }

    fn editor_mode(&self, preview: bool) {
        self.set_view(if preview { "preview" } else { "write" });
    }

    fn available_view<'a>(&self, view: &'a str) -> &'a str {
        match (
            view,
            self.desktop.as_ref().map(web_sys::MediaQueryList::matches),
        ) {
            ("info", Some(true)) | ("split", Some(false)) => "write",
            _ => view,
        }
    }

    fn set_view(&self, view: &str) {
        if view == "info"
            && let Some(details) = self.doc.get_element_by_id("studio-document-info")
        {
            let _ = details.set_attribute("open", "");
        }
        let view = self.available_view(view);
        *self.split.borrow_mut() = if view == "split" {
            split_scroll::SplitScroll::attach(&self.doc)
        } else {
            None
        };
        if let Some(panes) = self.doc.get_element_by_id("studio-editor-panes") {
            let _ = panes.set_attribute("data-live-view", view);
        }
        for (id, selected) in [
            ("studio-show-writing", view == "write"),
            ("studio-show-preview", view == "preview"),
            ("studio-show-info", view == "info"),
            ("studio-show-split", view == "split"),
        ] {
            if let Some(button) = self.doc.get_element_by_id(id) {
                let _ =
                    button.set_attribute("aria-pressed", if selected { "true" } else { "false" });
            }
        }
        self.repaint();
    }

    // The original form field remains the only source of ordered names, including
    // unsaved edits made while autosave was in flight and pre-roster bylines.
    fn byline(&self) -> Result<(HtmlTextAreaElement, Vec<String>)> {
        let authors = self
            .doc
            .get_element_by_id("draft-authors")
            .ok_or("byline")?
            .dyn_into::<HtmlTextAreaElement>()?;
        let mut names = Vec::new();
        for name in authors.value().lines().map(str::trim) {
            if !name.is_empty() && !names.iter().any(|known| known == name) {
                names.push(name.to_owned());
            }
        }
        Ok((authors, names))
    }

    fn sync_byline(&self, include_custom: bool) -> Result<()> {
        let Some(row) = self
            .doc
            .query_selector("#studio-byline-options .studio-byline-row")?
        else {
            return Ok(());
        };
        let (_, names) = self.byline()?;
        let label = if names.is_empty() {
            "选择作者".to_owned()
        } else {
            names.join("、")
        };
        let current = self
            .doc
            .get_element_by_id("studio-byline-current")
            .ok_or("byline")?;
        current.set_text_content(Some(&label));
        current.set_attribute("title", &label)?;
        // Never rebuild the button under the pointer or keyboard focus.
        let buttons = row.query_selector_all("button[data-byline-choice]")?;
        let mut missing = names.iter().map(String::as_str).collect::<Vec<_>>();
        for index in 0..buttons.length() {
            let button = buttons.item(index).ok_or("choice")?.dyn_into::<Element>()?;
            let name = button.get_attribute("data-byline-choice").ok_or("author")?;
            let selected = missing.contains(&name.as_str());
            button.set_attribute("aria-pressed", if selected { "true" } else { "false" })?;
            if selected {
                missing.retain(|s| *s != name);
            }
        }
        // Only add one-off names on mount, save or a committed manual edit,
        // never one chip for each keystroke. They stay local to this editor.
        if include_custom {
            for name in missing {
                let chip = self.doc.create_element("button")?;
                chip.set_class_name("studio-button");
                chip.set_attribute("type", "button")?;
                chip.set_attribute("data-byline-choice", name)?;
                chip.set_attribute("aria-pressed", "true")?;
                chip.set_text_content(Some(name));
                row.append_child(&chip)?;
            }
        }
        Ok(())
    }

    fn toggle_byline(&self, button: &Element) -> Result<()> {
        let name = button.get_attribute("data-byline-choice").ok_or("author")?;
        let (authors, mut names) = self.byline()?;
        if let Some(index) = names.iter().position(|s| s == &name) {
            names.remove(index);
        } else {
            names.push(name);
        }
        authors.set_value(&names.join("\n"));
        let init = web_sys::EventInit::new();
        init.set_bubbles(true);
        authors.dispatch_event(&Event::new_with_event_init_dict("input", &init)?)?;
        Ok(())
    }

    fn download_draft(&self) -> Result<()> {
        let source = self
            .doc
            .get_element_by_id("draft-markdown")
            .ok_or("source")?
            .dyn_into::<HtmlTextAreaElement>()?;
        let link = self.doc.create_element("a")?.dyn_into::<HtmlElement>()?;
        link.set_attribute("download", "article.md")?;
        let body = web_sys::js_sys::encode_uri_component(&source.value());
        link.set_attribute("href", &format!("data:text/markdown;charset=utf-8,{body}"))?;
        link.click();
        Ok(())
    }

    fn request_markdown(&self) {
        let mut state = self.markdown.borrow_mut();
        if !matches!(*state, MarkdownModule::Needed) {
            return;
        }
        *state = MarkdownModule::Loading;
        let result = self.load_markdown.call0(&JsValue::UNDEFINED);
        let weak = self.myself.clone();
        spawn_local(async move {
            let loaded = match result.and_then(JsCast::dyn_into::<Promise>) {
                Ok(promise) => JsFuture::from(promise)
                    .await
                    .and_then(JsCast::dyn_into::<Function>),
                Err(error) => Err(error),
            };
            if let Some(shell) = weak.upgrade() {
                *shell.markdown.borrow_mut() = match loaded {
                    Ok(analyze) => MarkdownModule::Ready(analyze),
                    Err(_) => MarkdownModule::Unavailable,
                };
                // Resolve the current form again: the user may have typed,
                // switched drafts or left the editor during the request.
                shell.repaint();
            }
        });
    }

    fn analyze_markdown(&self, source: &str, count: bool, private_media: bool) -> Option<String> {
        let state = self.markdown.borrow();
        let MarkdownModule::Ready(analyze) = &*state else {
            return None;
        };
        analyze
            .call3(
                &JsValue::UNDEFINED,
                &JsValue::from_str(source),
                &JsValue::from_bool(count),
                &JsValue::from_bool(private_media),
            )
            .ok()?
            .as_string()
    }

    fn update_word_count(&self, label: &Element, source: &str) {
        if let Some(count) = self.analyze_markdown(source, true, false) {
            label.set_text_content(Some(&count));
        } else {
            self.request_markdown();
            // Keep the accurate SSR count while the untouched editor starts.
            let changed = self
                .doc
                .get_element_by_id("draft-markdown")
                .and_then(|field| field.dyn_into::<HtmlTextAreaElement>().ok())
                .and_then(|field| field.default_value().ok())
                .is_none_or(|initial| initial != source);
            if changed {
                label.set_text_content(Some("字数 —"));
            }
        }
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
        let short = self.doc.get_element_by_id("studio-short-count");
        if let Some(count) = &short {
            let length = markdown.chars().filter(|c| !c.is_whitespace()).count();
            count.set_text_content(Some(&format!("{length} 字")));
        }
        let error = crate::markdown_limits::check_source(&markdown).err();
        if let Some(timer) = self.word_timer.take() {
            self.win.clear_timeout_with_handle(timer);
        }
        if let Some(count) = self.doc.get_element_by_id("studio-article-count") {
            // Never parse a large document on every keystroke. The callback
            // resolves the current editor, not a retained copy of a draft.
            if error.is_some() {
                count.set_text_content(Some("字数 —"));
            } else if markdown.len() > 16 * 1024
                && let Some(callback) = self.word_callback.borrow().as_ref()
                && let Ok(timer) = self
                    .win
                    .set_timeout_with_callback_and_timeout_and_arguments_0(
                        callback.as_ref().unchecked_ref(),
                        180,
                    )
            {
                self.word_timer.set(Some(timer));
            } else {
                self.update_word_count(&count, &markdown);
            }
        }
        source.set_custom_validity(error.unwrap_or_default());
        // Validation and counts stay live; rendering, fonts and private
        // media belong only to a visible preview. Never detach the textarea.
        let Some(page) = self.doc.get_element_by_id("studio-live-page") else {
            return;
        };
        let Some(panes) = self.doc.get_element_by_id("studio-editor-panes") else {
            return;
        };
        if !matches!(
            panes.get_attribute("data-live-view").as_deref(),
            Some("preview" | "split")
        ) && (short.is_none()
            || (self.preview_observer.borrow().is_some() && page.client_width() == 0))
        {
            if !page.has_attribute("data-stale") {
                let _ = page.set_attribute("data-stale", "");
                output.set_text_content(None);
            }
            return;
        }
        let _ = page.remove_attribute("data-stale");
        let saved = self.doc.get_element_by_id("studio-live-saved");
        if let Some(link) = &saved {
            let _ = link.set_attribute("hidden", "");
        }
        let message = error.or_else(|| {
            markdown
                .trim()
                .is_empty()
                .then_some("输入 Markdown 后在这里预览。")
        });
        hint.set_hidden(message.is_none());
        if let Some(message) = message {
            hint.set_text_content(Some(message));
            output.set_text_content(None);
        } else {
            if let Ok(Some(template)) = page.query_selector("template")
                && let Some(link) = template
                    .unchecked_ref::<web_sys::HtmlTemplateElement>()
                    .content()
                    .first_element_child()
            {
                let _ = template.replace_with_with_node_1(&link);
            }
            let media = panes.has_attribute("data-private-media");
            if let Some(html) = self.analyze_markdown(&markdown, false, media) {
                output.set_inner_html(&html);
            } else {
                self.request_markdown();
                let unavailable = matches!(
                    *self.markdown.borrow(),
                    MarkdownModule::Ready(_) | MarkdownModule::Unavailable
                );
                if unavailable
                    && let Some(link) = &saved
                    && self
                        .doc
                        .query_selector("#studio-edit-form input[name=revision]")
                        .ok()
                        .flatten()
                        .is_some()
                {
                    let _ = link.remove_attribute("hidden");
                }
                hint.set_hidden(false);
                hint.set_text_content(Some(if unavailable {
                    "实时预览暂不可用，仍可继续编辑和保存。"
                } else {
                    "正在载入预览…"
                }));
                output.set_text_content(None);
            }
        }
        if let Some(split) = self.split.borrow().as_ref() {
            split.repaint(&output);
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

    fn confirm(&self, message: &str) {
        // The submitter may have been replaced by a fresh server-rendered
        // card. Show its receipt near the viewport, not just above the fold.
        if let Some(status) = self.doc.get_element_by_id("studio-workspace-status")
            && let Ok(notice) = self.doc.create_element("span")
        {
            notice.set_text_content(Some(message));
            status.replace_children_with_node_1(&notice);
            // Only dismiss this receipt, never a subsequent request's status.
            let dismiss = Closure::once_into_js(move || notice.remove());
            let _ = self
                .win
                .set_timeout_with_callback_and_timeout_and_arguments_0(
                    dismiss.unchecked_ref(),
                    3200,
                );
        }
    }

    fn status(&self, message: &str) {
        if let Some(e) = self.doc.get_element_by_id("studio-workspace-status") {
            e.set_text_content(Some(message));
        }
    }
}
