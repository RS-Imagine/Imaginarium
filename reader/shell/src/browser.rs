//! Keep the original SSR document, header and navigation. The server's Dioxus
//! components remain the single rendering and public-data boundary.
#[path = "calendar.rs"]
mod calendar;
#[path = "../../../src/content_switch.rs"]
mod content_switch;
#[path = "history.rs"]
mod history;
#[path = "outline.rs"]
mod outline;
#[path = "progress.rs"]
mod progress;
#[path = "search.rs"]
mod search;
#[path = "stream.rs"]
mod stream;
#[path = "views.rs"]
mod views;

use history::Visit;
use search::Search;

use content_switch::{ReadFeedback, focus_fragment, install_dock, listen, read_with_timeout};
use std::{cell::RefCell, rc::Rc};
use wasm_bindgen::{JsCast, JsValue, prelude::*};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    AbortController, Document, DomParser, Element, Event, History, HtmlElement, HtmlInputElement,
    KeyboardEvent, MouseEvent, PointerEvent, RequestCredentials, RequestInit, RequestMode,
    RequestRedirect, Response, SupportedType, Url, Window,
};

type Result<T> = std::result::Result<T, JsValue>;

const TABS: [&str; 5] = ["/", "/articles/", "/shorts/", "/about/", "/archive/"];

struct Shell {
    views: views::Views,
    stream: RefCell<Option<web_sys::IntersectionObserver>>,
    outline: Option<outline::Outline>,
    window: Window,
    document: Document,
    nav: Element,
    links: Vec<(&'static str, Element)>,
    status: Element,
    history: History,
    current: RefCell<String>,
    loading: RefCell<Option<Pending>>,
    progress: RefCell<Option<progress::Progress>>,
}

struct Pending {
    next: String,
    controller: AbortController,
    _feedback: Option<ReadFeedback>,
    changed: Vec<(Element, &'static str)>,
}

impl Drop for Pending {
    fn drop(&mut self) {
        // Cancel, failure and supersession restore the last confirmed state.
        for (chip, old) in &self.changed {
            let _ = chip.set_attribute("aria-pressed", old);
        }
    }
}

// Derive a second tap from the selection already on screen, not a stale SSR
// href. The href itself remains a complete GET target for native navigation.
fn author_toggle(link: &Element) -> Option<(String, Vec<(Element, bool)>)> {
    let chip = if link.has_attribute("data-im-author") {
        link.clone()
    } else {
        let section = link.closest(".article-catalog").ok()??;
        let href = link.get_attribute("href")?;
        let id = href.trim_end_matches('/').rsplit('/').next()?;
        section
            .query_selector(&format!("a[data-im-author='{id}']"))
            .ok()??
    };
    let path = chip.get_attribute("href")?;
    let mut next = path.split('?').next()?.to_owned();
    let controls = chip
        .parent_element()?
        .query_selector_all("a[data-im-author]")
        .ok()?;
    let mut desired = Vec::new();
    let mut selected = Vec::new();
    for i in 0..controls.length() {
        let button = controls.item(i)?.dyn_into::<Element>().ok()?;
        let pressed =
            (button.get_attribute("aria-pressed").as_deref() == Some("true")) ^ (button == chip);
        if pressed {
            selected.push(button.get_attribute("data-im-author")?);
        }
        desired.push((button, pressed));
    }
    if !selected.is_empty() {
        selected.sort_unstable();
        next.push_str("?author=");
        next.push_str(&selected.join("&author="));
    }
    Some((next, desired))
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

// Use the card's real keyboard link rather than covering selectable text or
// Markdown with a stretched anchor. Only plain clicks on inert space qualify.
fn card_link(event: &MouseEvent, window: &Window) -> Option<Element> {
    let card = target(event, ".feature-panel, .short-preview, .article-list > li")?;
    if target(
        event,
        "a, button, input, textarea, select, label, summary, [contenteditable]",
    )
    .is_some()
        || window
            .get_selection()
            .ok()
            .flatten()
            .is_some_and(|s| !s.is_collapsed())
    {
        return None;
    }
    card.query_selector(".feature-title a, .short-target, .article-link")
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
    let current = address(&window)?;
    let history = window.history()?;
    let status = required(document.get_element_by_id("view-status"))?;
    let nav = required(document.query_selector(".primary-nav")?)?;
    let mut links = Vec::new();
    for path in TABS {
        links.push((
            path,
            required(nav.query_selector(&format!("a[href='{path}']"))?)?,
        ));
    }
    // Before installing any interception, check for the browser primitives we use.
    DomParser::new()?;
    AbortController::new()?;
    let shell = Rc::new(Shell {
        views: views::Views::new(),
        stream: RefCell::default(),
        outline: outline::Outline::install(&window),
        window,
        document,
        nav,
        links,
        status,
        history,
        current: RefCell::new(current),
        loading: RefCell::new(None),
        progress: RefCell::new(None),
    });
    install_dock(&shell.window, &shell.nav)?;
    shell.article_controls();
    shell.mount_stream();
    shell.watch_changes()?;
    let calendar_document = shell.document.clone();
    listen(&shell.window, "resize", move |_| {
        if let Ok(Some(trigger)) = calendar_document.query_selector(".calendar-trigger")
            && trigger.get_bounding_client_rect().width() == 0.
        {
            calendar::close(&calendar_document);
        }
    })?;
    let s = shell.clone();
    listen(&shell.window, "pagehide", move |_| {
        s.views.clear();
        s.cancel();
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
    // Without native modal support the ordinary GET links and form still work.
    let restored = Search::install(&shell).ok();
    let search = restored.clone();
    let s = shell.clone();
    listen(&shell.document, "click", move |event| {
        if let Some(mouse) = event.dyn_ref::<MouseEvent>() {
            s.click(mouse, search.as_ref());
        }
    })?;
    listen(&shell.document, "keydown", move |event| {
        if let Some(key) = event.dyn_ref::<KeyboardEvent>()
            && !key.default_prevented()
            && key.key() == " "
            && !key.alt_key()
            && !key.ctrl_key()
            && !key.meta_key()
            && !key.shift_key()
            && let Some(chip) = target(&event, "a[data-im-author]")
        {
            event.prevent_default();
            if !key.repeat() {
                chip.unchecked_ref::<HtmlElement>().click();
            }
        }
    })?;
    let s = shell.clone();
    listen(&shell.document, "submit", move |event| {
        let _ = s.search(&event);
    })?;
    for event in ["input", "compositionstart"] {
        let s = shell.clone();
        listen(&shell.document, event, move |e| {
            if let Some(field) = target(&e, "form.reader-search #query") {
                s.cancel();
                if field.has_attribute("aria-invalid") {
                    let _ = field.remove_attribute("aria-invalid");
                    if let Some(hint) = s.document.get_element_by_id("search-hint") {
                        hint.set_text_content(None);
                    }
                }
            }
        })?;
    }
    let s = shell.clone();
    if shell.current.borrow().starts_with("/search/") {
        search::prepare_page(&shell.document);
    }
    shell.traverse(restored.as_ref(), true);
    listen(&shell.window, "popstate", move |_| {
        s.traverse(restored.as_ref(), false)
    })?;
    shell.nav.set_attribute("data-shell", "ready")
}

fn address(window: &Window) -> Result<String> {
    let location = window.location();
    Ok(location.pathname()? + &location.search()?)
}

// A detail is exactly one segment, never a list, media URL or filter.
// Legacy aliases can have underscores or mixed case; the server resolves
// them to a lower-case /articles/<slug>/ (or an older publication ID).
fn article_detail(path: &str) -> bool {
    let Some((section, rest)) = path.strip_prefix('/').and_then(|s| s.split_once('/')) else {
        return false;
    };
    match section {
        "articles" => rest.strip_suffix('/').is_some_and(|key| {
            (1..=64).contains(&key.len())
                && key
                    .bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
        }),
        "post" | "posts" => rest
            .strip_suffix('/')
            .or_else(|| rest.strip_suffix("/index.html"))
            .is_some_and(|key| {
                (1..=100).contains(&key.len())
                    && key
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
            }),
        _ => false,
    }
}

// Enhance only public HTML routes. Downloads, media, Studio and
// other origins retain native link behavior, including modifier clicks.
fn reader_path(path: &str) -> bool {
    TABS.contains(&path)
        || path == "/search/"
        || article_detail(path)
        || ((path.starts_with("/articles/")
            || path.starts_with("/shorts/")
            || path.starts_with("/post/author/"))
            && path.ends_with('/')
            && !path.contains("/media/")
            && !path.contains("/author-avatar/"))
}

// Lists and their filters live in the home shell. A lone "page" or "author"
// after the section can be a real detail slug, not a list route.
fn shell_view(route: &str) -> bool {
    let path = route.split_once('?').map_or(route, |(path, _)| path);
    let mut parts = path.trim_matches('/').split('/');
    TABS.contains(&path)
        || matches!(
            (parts.next(), parts.next(), parts.next()),
            (Some("shorts"), Some("calendar"), _)
                | (
                    Some("articles" | "shorts"),
                    Some("page" | "author"),
                    Some(_)
                )
                | (Some("post"), Some("author"), Some(_))
        )
}

impl Shell {
    fn cancel(&self) {
        if let Some(pending) = self.loading.take() {
            pending.controller.abort();
        }
        let _ = self.status.remove_attribute("data-im-reading");
        self.status.set_text_content(None);
    }

    fn article_controls(&self) {
        if let Some(outline) = &self.outline {
            outline.mount(&self.document);
        }
        if let Some(button) = self.document.get_element_by_id("article-copy") {
            let _ = button.remove_attribute("hidden");
        }
        if self.has_source() {
            for selector in [".article-reading .read-back", ".article-footer a"] {
                if let Ok(Some(link)) = self.document.query_selector(selector)
                    && let Some(label) = link.last_child()
                {
                    label.set_text_content(Some("返回上一页"));
                    let _ = link.set_attribute("data-reader-back", "");
                }
            }
        }
        self.progress
            .replace(progress::Progress::attach(&self.window, &self.document));
    }

    fn copy_article(&self) -> Result<()> {
        // Always copy the canonical permalink, not the current shell URL or anchor.
        let canonical = required(self.document.query_selector("head link[rel=canonical]")?)?;
        let path = required(canonical.get_attribute("href"))?;
        let link = self.window.location().origin()? + &path;
        let result = required(self.document.get_element_by_id("article-copy-result"))?;
        let clipboard = self.window.navigator().clipboard();
        if clipboard.is_null() || clipboard.is_undefined() {
            result.set_text_content(Some(&link));
            return Ok(());
        }
        let write = clipboard.write_text(&link);
        spawn_local(async move {
            let copied = JsFuture::from(write).await.is_ok();
            result.set_text_content(Some(if copied { "已复制" } else { &link }));
        });
        Ok(())
    }

    fn click(self: &Rc<Self>, event: &MouseEvent, search: Option<&Rc<Search>>) {
        if event.default_prevented()
            || event.button() != 0
            || event.alt_key()
            || event.ctrl_key()
            || event.meta_key()
            || event.shift_key()
        {
            return;
        }
        if let Some(button) = target(event, ".short-continuation button") {
            if let Ok(Some(marker)) = button.closest(".short-continuation") {
                self.append_notes(marker);
            }
            return;
        }
        if target(event, "#article-copy").is_some() {
            let _ = self.copy_article();
            return;
        }
        if let Some(search) = search
            && search.control(event)
        {
            event.prevent_default();
            return;
        }
        let Some(link) = target(event, "a[href]:not([download]):not([target])")
            .or_else(|| card_link(event, &self.window))
        else {
            return;
        };
        let Some(raw) = link.get_attribute("href") else {
            return;
        };
        if link.has_attribute("data-reader-back")
            && self.has_source()
            && self.history.back().is_ok()
        {
            event.prevent_default();
            self.cancel();
            return;
        }
        if link.has_attribute("data-month-step") && calendar::step(&link).is_ok() {
            event.prevent_default();
            self.cancel();
            return;
        }
        if link.has_attribute("data-calendar-date") {
            calendar::close(&self.document);
        }
        if raw.starts_with('#') {
            self.cancel();
            event.prevent_default();
            let current = self.current.borrow().clone();
            outline::close(&self.document);
            if raw == "#" && link.closest(".reading-actions").ok().flatten().is_some() {
                outline::to_top(&self.window, &self.document);
                let _ = self.replace_address(&current, "");
            } else if let Some(detail) = super::legacy_note_href(&current, &raw) {
                self.navigate(detail, String::new());
            } else if focus_fragment(&self.document, &raw) && raw != "#main" {
                let _ = self.replace_address(&current, &raw);
            }
            return;
        }
        let Ok(origin) = self.window.location().origin() else {
            return;
        };
        // A relative link belongs to the rendered view, not the visible "/".
        let base = format!("{origin}{}", self.current.borrow());
        let Ok(url) = Url::new_with_base(&raw, &base) else {
            return;
        };
        let mut path = url.pathname();
        // Markdown may omit the final slash even though the SSR links include it.
        if !path.ends_with('/') && !path.contains('.') {
            path.push('/');
        }
        if origin != url.origin()
            || !url.username().is_empty()
            || !url.password().is_empty()
            || !reader_path(&path)
        {
            self.cancel();
            return;
        }
        event.prevent_default();
        if path == "/shorts/"
            && link.closest(".primary-nav").ok().flatten().is_some()
            && !self.current.borrow().starts_with("/shorts/")
            && let Some(route) = self.views.last_notes()
        {
            self.navigate(route, String::new());
            return;
        }
        if link.matches(".author-chip").unwrap_or(false)
            && let Some((next, desired)) = author_toggle(&link)
        {
            self.read(next, String::new(), desired, Visit::Follow);
            return;
        }
        if let Some(search) = search
            && search.link(&link, &url)
        {
            return;
        }
        if let Some(detail) = super::legacy_note_href(&path, &url.hash()) {
            self.navigate(detail, String::new());
        } else {
            self.navigate(path + &url.search(), url.hash());
        }
    }

    fn search(self: &Rc<Self>, event: &Event) -> Result<()> {
        if !event.default_prevented()
            && let Some(form) = target(event, "form.reader-search[method=get][action='/search/']")
        {
            let field =
                required(form.query_selector("input[name=q]")?)?.dyn_into::<HtmlInputElement>()?;
            let value = field.value();
            let keyword = value.trim();
            if keyword.is_empty() {
                event.prevent_default();
                self.cancel();
                field.set_attribute("aria-invalid", "true")?;
                required(self.document.get_element_by_id("search-hint"))?
                    .set_text_content(Some("请输入关键词"));
                field.focus()?;
                return Ok(());
            }
            let url = Url::new_with_base("/search/", &self.window.location().href()?)?;
            url.search_params().set("q", keyword);
            event.prevent_default();
            self.navigate(url.pathname() + &url.search(), String::new());
        }
        Ok(())
    }

    // Only the destination determines the address, including a return from
    // a direct link. Keep explicit anchors and detail URLs shareable.
    fn replace_address(&self, next: &str, hash: &str) -> Result<()> {
        let current = address(&self.window)?;
        // Calendar days and homepage previews locate notes within the list.
        let hash = if next.starts_with("/shorts/")
            && (hash.starts_with("#shorts-day-") || hash.starts_with("#note-"))
        {
            ""
        } else {
            hash
        };
        let path = if hash.is_empty() && shell_view(next) {
            "/"
        } else {
            next
        };
        let same_view = next == *self.current.borrow();
        if path != current
            || hash != self.window.location().hash()?
            || !same_view && !self.history.state()?.is_null()
        {
            // Headings don't create entries or erase an article's return point.
            let state = self.replacement(next);
            self.history
                .replace_state_with_url(&state, "", Some(&format!("{path}{hash}")))?;
        }
        Ok(())
    }

    fn navigate(self: &Rc<Self>, next: String, hash: String) {
        self.read(next, hash, Vec::new(), Visit::Follow);
    }

    fn read(
        self: &Rc<Self>,
        next: String,
        hash: String,
        filters: Vec<(Element, bool)>,
        visit: Visit,
    ) {
        if hash.is_empty()
            && self
                .loading
                .borrow()
                .as_ref()
                .is_some_and(|job| job.next == next)
        {
            return;
        }
        self.cancel();
        if !matches!(visit, Visit::Traverse(..))
            && self.views.fresh()
            && *self.current.borrow() == next
            && !next.starts_with("/search/")
        {
            let _ = self.replace_address(&next, &hash);
            if filters.is_empty() {
                self.position(&hash);
            }
            return;
        }
        // Resolve a hit synchronously, before installing skeleton feedback.
        if let Some(view) = self.views.take(&next) {
            if self.current.borrow().starts_with("/shorts/")
                && next.starts_with("/shorts/")
                && matches!(visit, Visit::Follow)
                && hash.is_empty()
            {
                let _ = stream::reset(&view.page);
            }
            let resume = next.starts_with("/shorts/")
                && filters.is_empty()
                && hash.is_empty()
                && !self.current.borrow().starts_with("/shorts/")
                && matches!(visit, Visit::Follow);
            if self
                .commit(&next, &hash, view.page, &visit, Some(view.fetched))
                .is_ok()
            {
                if resume {
                    self.window.scroll_to_with_x_and_y(0., view.y);
                }
                return;
            }
        }
        let Ok(controller) = AbortController::new() else {
            return;
        };

        let _ = self.status.set_attribute("data-im-reading", "");
        self.status.set_text_content(Some("正在读取…"));
        let path = next.split('?').next().unwrap_or_default();
        let archive = matches!(path, "/articles/" | "/archive/")
            || path.starts_with("/articles/page/")
            || path.starts_with("/articles/author/")
            || path.starts_with("/post/author/");
        // Lists with the same site card need feedback only in the main column.
        let results = if !filters.is_empty() {
            self.document.query_selector(".article-catalog .article-list, .shorts-layout .note-feed, .shorts-stream .empty-notes").ok().flatten()
        } else if path == "/search/" {
            self.document.get_element_by_id("reader-search-response")
        } else if archive {
            self.document
                .query_selector(
                    "#main > .reader-columns > section:has(+ .site-context .about-entry)",
                )
                .ok()
                .flatten()
        } else {
            None
        };
        let layout = if !archive && path.starts_with("/articles/") {
            "article"
        } else {
            "reader"
        };
        // Reflect intent now; aria-current changes only after validation.
        let tab = self
            .links
            .iter()
            .find(|(base, _)| {
                *base == path
                    || (*base != "/" && path.starts_with(base))
                    || (*base == "/articles/" && path.starts_with("/post/author/"))
            })
            .map(|(_, link)| link.clone());
        let mut changed = Vec::new();
        for (chip, pressed) in filters {
            let (state, old) = if pressed {
                ("true", "false")
            } else {
                ("false", "true")
            };
            if chip.get_attribute("aria-pressed").as_deref() == Some(old) {
                let _ = chip.set_attribute("aria-pressed", state);
                changed.push((chip, old));
            }
        }
        self.loading.replace(Some(Pending {
            changed,
            next: next.clone(),
            controller: controller.clone(),
            _feedback: ReadFeedback::begin(&self.window, &self.document, results, layout, tab),
        }));
        let shell = self.clone();
        spawn_local(async move {
            let result = shell.load(&next, controller.clone(), false).await;
            if shell
                .loading
                .borrow()
                .as_ref()
                .is_none_or(|job| job.controller != controller)
            {
                return;
            }
            shell.loading.take();
            let _ = shell.status.remove_attribute("data-im-reading");
            shell.status.set_text_content(None);
            if result
                .and_then(|page| shell.commit(&next, &hash, page, &visit, None))
                .is_err()
            {
                if matches!(visit, Visit::Traverse(..)) {
                    // The browser has moved already. Don't leave stale content
                    // under its new URL if an entry has since been withdrawn.
                    let _ = shell.window.location().replace(&format!("{next}{hash}"));
                    return;
                }
                shell.status.set_text_content(Some("暂时无法读取，"));
                if let Ok(link) = shell.document.create_element("a") {
                    link.set_text_content(Some("重试"));
                    let _ = link.set_attribute("href", &(next + &hash));
                    let _ = shell.status.append_child(&link);
                }
            }
        });
    }

    async fn load(&self, next: &str, controller: AbortController, pane: bool) -> Result<Document> {
        let options = RequestInit::new();
        let headers = web_sys::Headers::new()?;
        if pane {
            headers.set("X-Imaginarium-Search", "pane")?;
        } else {
            headers.set("X-Imaginarium-View", "main")?;
        }
        options.set_headers_headers(&headers);
        options.set_cache(web_sys::RequestCache::NoStore);
        options.set_credentials(RequestCredentials::Omit);
        options.set_mode(RequestMode::SameOrigin);
        options.set_redirect(RequestRedirect::Error);
        options.set_signal(Some(&controller.signal()));
        read_with_timeout(&self.window, controller, async {
            let response: Response =
                JsFuture::from(self.window.fetch_with_str_and_init(next, &options))
                    .await?
                    .dyn_into()?;
            if !response.ok()
                || !response
                    .headers()
                    .get("content-type")?
                    .is_some_and(|s| s.starts_with("text/html"))
            {
                return Err(JsValue::UNDEFINED);
            }
            let html = JsFuture::from(response.text()?).await?;
            DomParser::new()?
                .parse_from_string(&required(html.as_string())?, SupportedType::TextHtml)
        })
        .await
    }

    fn position(&self, hash: &str) {
        if let Some(day) = hash.strip_prefix("#shorts-day-") {
            calendar::reveal(&self.document, day);
        }
        if !focus_fragment(&self.document, hash) {
            self.window.scroll_to_with_x_and_y(0., 0.);
        }
    }

    fn commit(
        self: &Rc<Self>,
        next: &str,
        hash: &str,
        page: Document,
        visit: &Visit,
        cached: Option<f64>,
    ) -> Result<()> {
        // Never adopt a redirect, error page, arbitrary head or script.
        required(page.query_selector("body.reader-site > #view-status")?)?;
        let canonical = required(page.query_selector("head link[rel=canonical]")?)?;
        let path = required(canonical.get_attribute("href"))?;
        let main = required(page.query_selector("body.reader-site > main#main.frame")?)?;
        if !reader_path(path.split('?').next().unwrap_or_default())
            || main.query_selector("script,iframe,object,embed")?.is_some()
        {
            return Err(JsValue::UNDEFINED);
        }
        // Only a confirmed article may replace an alias with its validated
        // canonical path. Keep list/filter state and anchored visits intact.
        let requested = next.split('?').next().unwrap_or_default();
        let next = if article_detail(requested) && requested != path {
            if !path.starts_with("/articles/") || !article_detail(&path) {
                return Err(JsValue::UNDEFINED);
            }
            required(main.query_selector("#article-copy")?)?;
            path.as_str()
        } else {
            next
        };
        let old = required(self.document.get_element_by_id("main"))?;
        let author = self
            .document
            .active_element()
            .and_then(|el| el.get_attribute("data-im-author"));
        let move_focus = self
            .document
            .active_element()
            .is_some_and(|a| old.contains(Some(&a)));
        let intro = page.query_selector(".masthead .sidebar-intro")?;
        let masthead = required(self.nav.parent_element())?;
        let head = required(self.document.query_selector("head")?)?;
        const META: &str = "head meta[name=description],head meta[property^='og:'],head meta[name^='twitter:'],head link[rel=canonical]";
        let metadata = page.query_selector_all(META)?;
        if cached.is_none() {
            main.set_attribute("data-im-enter", "")?;
        } else {
            main.remove_attribute("data-im-enter")?;
        }
        if *self.current.borrow() != next {
            let _ = self.remember();
        }
        self.record(next, hash, visit)?;
        // Keep an identical sidebar connected across list/filter/archive swaps,
        // including its focus. Never reuse a changed response or stale site text.
        let main = if let Some(context) =
            old.query_selector(":scope > .reader-columns > section + .site-context")?
            && let Some(fresh) =
                main.query_selector(":scope > .reader-columns > section + .site-context")?
            && context.is_equal_node(Some(&fresh))
            && let (Some(left), Some(right)) = (
                context.previous_element_sibling(),
                fresh.previous_element_sibling(),
            ) {
            if cached.is_none() {
                old.set_attribute("data-im-enter", "primary")?;
            } else {
                old.remove_attribute("data-im-enter")?;
            }
            left.replace_with_with_node_1(&right)?;
            old
        } else {
            old.replace_with_with_node_1(&main)?;
            main
        };
        if next.starts_with("/search/") || self.current.borrow().starts_with("/search/") {
            search::prepare_page(&self.document);
        }
        self.views
            .current
            .set(cached.unwrap_or_else(web_sys::js_sys::Date::now));
        self.current.replace(next.to_owned());
        let prev = masthead.query_selector(".sidebar-intro")?;
        if !prev
            .as_ref()
            .is_some_and(|p| p.is_equal_node(intro.as_ref().map(|el| el.as_ref())))
        {
            if let Some(prev) = prev {
                prev.remove();
            }
            if let Some(intro) = intro {
                masthead.append_child(&intro)?;
            }
        }
        let _ = content_switch::sync_site_icon(&self.document, &page);
        self.document.set_title(&page.title());
        let previous = self.document.query_selector_all(META)?;
        for i in 0..previous.length() {
            required(previous.item(i))?
                .unchecked_ref::<Element>()
                .remove();
        }
        for i in 0..metadata.length() {
            head.append_child(&required(metadata.item(i))?)?;
        }
        if let Some(marker) = self.nav.query_selector(".list-marker")? {
            marker.remove();
        }
        let marker = page.query_selector(".primary-nav .list-marker")?;
        if let Some(sheet) = self.document.get_element_by_id("reader-list-style") {
            sheet.set_attribute("media", if marker.is_some() { "all" } else { "not all" })?;
        }
        for &(tab, ref link) in &self.links {
            if path == tab {
                link.set_attribute("aria-current", "page")?;
                if let Some(marker) = &marker {
                    link.append_child(marker)?;
                }
            } else if (tab != "/" && path.starts_with(tab))
                || (tab == "/articles/" && path.starts_with("/post/author/"))
            {
                link.set_attribute("aria-current", "location")?;
            } else {
                link.remove_attribute("aria-current")?;
            }
        }
        if !matches!(visit, Visit::Traverse(..))
            && let Some(id) = author
            && let Some(chip) = main.query_selector(&format!("a[data-im-author='{id}']"))?
        {
            content_switch::focus(chip.unchecked_ref());
        } else {
            if move_focus {
                let _ = main.unchecked_ref::<HtmlElement>().focus();
            }
            self.restore(visit, hash);
        }
        self.article_controls();
        self.mount_stream();
        Ok(())
    }
}
