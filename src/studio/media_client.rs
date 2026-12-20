//! One modal gallery. The draft and its native textarea never leave the DOM.
//! Late uploads may finish in the private library, never in a different draft.
use super::*;
use crate::studio_identifiers::{filename, media_markdown, private_media};
use web_sys::{
    EventInit, IntersectionObserver, IntersectionObserverEntry, IntersectionObserverInit, js_sys,
};

const PAGE: &str = "/studio/media";
const PICKER_BUTTONS: &str = "#studio-choose-image, #site-icon-gallery, [data-avatar-target]";

fn picker_kind(button: &Element) -> &'static str {
    if button.has_attribute("data-avatar-target") {
        "avatar"
    } else if button.id() == "site-icon-gallery" {
        "icon"
    } else {
        "editor"
    }
}

// Retain decoded nodes only in this tab. Reuse requires a freshly authorized
// gallery card for the exact same R2 version; no private HTTP cache is enabled.
thread_local! {
    static PREVIEWS: RefCell<std::collections::VecDeque<(String,Element)>> = const {RefCell::new(std::collections::VecDeque::new())};
}

fn preview_key(image: &Element) -> Option<(String, String)> {
    let path = image.parent_element()?.get_attribute("href")?;
    private_media(&path)?;
    Some((
        format!("{}:{}", path, image.get_attribute("data-version")?),
        path,
    ))
}

fn reuse_preview(image: &Element) -> bool {
    let Some((key, _)) = preview_key(image) else {
        return false;
    };
    PREVIEWS.with_borrow_mut(|cache| {
        let Some(index) = cache.iter().position(|(k, _)| k == &key) else {
            return false;
        };
        let Some((_, old)) = cache.remove(index) else {
            return false;
        };
        if old.is_connected()
            || old
                .unchecked_ref::<web_sys::HtmlImageElement>()
                .natural_width()
                == 0
            || image.replace_with_with_node_1(&old).is_err()
        {
            return false;
        }
        cache.push_back((key, old));
        true
    })
}

fn reveal_image(image: &Element) {
    if image.is_connected()
        && let Some((key, path)) = preview_key(image)
    {
        if !image.has_attribute("src") {
            let _ = image.set_attribute("src", &path);
        }
        PREVIEWS.with_borrow_mut(|cache| {
            cache.retain(|(k, _)| *k != key);
            if cache.len() >= 24 {
                cache.pop_front();
            }
            cache.push_back((key, image.clone()));
        });
    }
}

impl Shell {
    // Native lazy loading may fetch the entire sheet, including multi-MiB
    // originals. Observe the sheet's own scrollport, not the document behind it.
    pub(super) fn mount_gallery(&self) {
        if let Some(old) = self.gallery.take() {
            old.disconnect();
        }
        let Some(library) = self.doc.get_element_by_id("studio-media-library") else {
            return;
        };
        let Ok(images) = library.query_selector_all(".studio-media-card > a > img") else {
            return;
        };
        if images.length() == 0 {
            return;
        }
        let options = IntersectionObserverInit::new();
        options.set_root(self.doc.get_element_by_id("studio-picker-panel").as_ref());
        options.set_root_margin("220px 0px");
        let update = Closure::<dyn FnMut(js_sys::Array, IntersectionObserver)>::new(
            |entries: js_sys::Array, observer: IntersectionObserver| {
                for entry in entries.iter() {
                    let entry: IntersectionObserverEntry = entry.unchecked_into();
                    if entry.is_intersecting() {
                        let image = entry.target();
                        observer.unobserve(&image);
                        reveal_image(&image);
                    }
                }
            },
        )
        .into_js_value();
        let observer =
            IntersectionObserver::new_with_options(update.unchecked_ref(), &options).ok();
        for i in 0..images.length() {
            if let Some(image) = images.item(i) {
                let element = image.unchecked_ref::<Element>();
                if reuse_preview(element) {
                    continue;
                }
                if let Some(observer) = &observer {
                    observer.observe(image.unchecked_ref());
                } else {
                    reveal_image(image.unchecked_ref());
                }
            }
        }
        self.gallery.replace(observer);
    }

    pub(super) fn picker_status(&self, status: &str) {
        if let Some(el) = self.doc.get_element_by_id("studio-picker-status") {
            el.set_text_content(Some(status));
        }
    }

    fn picker(&self) -> Option<HtmlDialogElement> {
        self.doc
            .get_element_by_id("studio-media-picker")?
            .dyn_into()
            .ok()
    }

    // Warm only the first metadata page on intent. An immediate click
    // joins the same request; lazy images stay inside the hidden dialog.
    pub(super) fn install_picker(self: &Rc<Self>) -> Result<()> {
        let s = self.clone();
        listen(&self.doc, "pointerover", move |event| {
            if !s.posting.get()
                && let Some(element) = node(&event)
                && let Ok(Some(button)) = element.closest(PICKER_BUTTONS)
                && s.picker().is_some_and(|dialog| !dialog.open())
                && let Some(url) = s.target(PAGE)
            {
                url.search_params().set("pick", picker_kind(&button));
                s.load_picker(url);
            }
        })?;
        let s = self.clone();
        listen(&self.doc, "visibilitychange", move |_| s.forget_picker())?;
        if let Some(channel) = &self.media_changes {
            let s = self.clone();
            listen(channel, "message", move |_| s.forget_picker())?;
        }
        Ok(())
    }

    pub(super) fn forget_picker(&self) {
        PREVIEWS.with_borrow_mut(|cache| cache.clear());
        self.picker_until.set(0.);
        if let Some(panel) = self.doc.get_element_by_id("studio-picker-panel") {
            let _ = panel.remove_attribute("data-first");
            // Do not destroy the active upload form or local file selection.
            if self.picker().is_some_and(|d| !d.open()) {
                self.picker_generation
                    .set(self.picker_generation.get().wrapping_add(1));
                if let Some(results) = self.doc.get_element_by_id("studio-picker-results") {
                    results.set_text_content(None);
                    if let Some(old) = self.gallery.take() {
                        old.disconnect();
                    }
                }
            }
        }
    }

    fn gallery_url(&self) -> Option<Url> {
        let url = self.target(PAGE)?;
        let pick = self.picker()?.get_attribute("data-pick")?;
        url.search_params().set("pick", &pick);
        Some(url)
    }

    // A successful deletion only removes one card. Replacing the gallery here
    // would discard pending files, scroll position and other in-progress edits.
    pub(super) fn delete_media(self: &Rc<Self>, form: &HtmlFormElement) -> Result<()> {
        let card = form.closest(".studio-media-card")?.ok_or("card")?;
        let notice = card
            .query_selector("[data-delete-notice]")?
            .ok_or("notice")?;
        if self.posting.get() {
            notice.set_text_content(Some("正在处理上一项操作，请稍后重试。"));
            notice.remove_attribute("hidden")?;
            return Ok(());
        }
        let data = UrlSearchParams::new_with_str_sequence_sequence(
            &FormData::new_with_form(form)?.into(),
        )?;
        let path = data.get("path").ok_or("path")?;
        private_media(&path).ok_or("media")?;
        let url = self.target(PAGE).ok_or("url")?;
        let button = form
            .query_selector("[data-media-delete]")?
            .ok_or("button")?;
        let status = self
            .doc
            .get_element_by_id("studio-gallery-status")
            .ok_or("status")?;
        // Writes are serialized. Keep focus on the current button, but
        // disable other deletions visibly without ever unlocking protected files.
        let buttons = self.doc.query_selector_all("[data-media-delete]:enabled")?;
        let lock = move |busy| {
            for i in 0..buttons.length() {
                if let Some(control) = buttons.item(i).and_then(|n| n.dyn_into::<Element>().ok())
                    && !control.has_attribute("aria-disabled")
                {
                    let _ = control.toggle_attribute_with_force("disabled", busy);
                }
            }
        };
        notice.set_attribute("hidden", "")?;
        card.set_attribute("aria-busy", "true")?;
        let pending = PendingButton::start(&button);
        lock(true);
        self.invalidate();
        self.error("");
        self.posting.set(true);
        status.set_text_content(Some("正在删除…"));
        let shell = self.clone();
        spawn_local(async move {
            let response = shell.receive(url, Some(data.into()), true, true).await;
            shell.posting.set(false);
            lock(false);
            drop(pending);
            let _ = card.remove_attribute("aria-busy");
            if !card.is_connected() {
                return;
            }
            let message = match response {
                Ok((href, receipt, 200, _))
                    if shell.target(&href).is_some_and(|u| u.pathname() == PAGE)
                        && receipt == format!("delete {path}") =>
                {
                    if let Ok(Some(link)) = shell.doc.query_selector(".studio-media-reference a")
                        && link.get_attribute("href").as_deref() == Some(&path)
                        && let Some(reference) = link.parent_element()
                    {
                        reference.remove();
                    }
                    let next = card
                        .next_element_sibling()
                        .or_else(|| card.previous_element_sibling());
                    let move_focus = shell
                        .doc
                        .active_element()
                        .is_some_and(|e| card.contains(Some(&e)));
                    card.remove();
                    if move_focus {
                        let focus = next
                            .and_then(|s| s.first_element_child())
                            .unwrap_or_else(|| status.clone());
                        if let Some(control) = focus.dyn_ref::<HtmlElement>() {
                            let _ = control.focus();
                        }
                    }
                    shell.confirm("已永久删除图片。");
                    "已永久删除图片。"
                }
                Ok((_, _, 401 | 403, _)) => "登录或表单已失效，请重新登录。",
                Ok((_, _, 404, _)) => "图片不存在，请刷新图库。",
                Ok((_, _, 422, _)) => "这张图片仍被引用，未删除。请刷新图库查看引用。",
                Ok((_, _, 503, _)) => "暂时无法核实图片引用，未删除。请刷新图库后重试。",
                Ok((_, _, 409, _)) => {
                    "图片正被操作或已更新，未删除。请刷新图库；若持续失败，请检查图片写入保护记录。"
                }
                _ => "未能确认结果，请刷新图库后核对。",
            };
            status.set_text_content(Some(message));
            if card.is_connected() {
                notice.set_text_content(Some(message));
                let _ = notice.remove_attribute("hidden");
            }
        });
        Ok(())
    }

    pub(super) fn media_click(self: &Rc<Self>, element: &Element) -> bool {
        // A click pins a hover preview. Subsequent clicks, touch, keyboard,
        // Escape and light dismissal follow the native popover behaviour.
        if element.has_attribute("popovertarget")
            && let Some(panel) = element.next_element_sibling()
            && panel.has_attribute("data-usage-preview")
        {
            let _ = panel.remove_attribute("data-usage-preview");
            return panel.matches(":popover-open").unwrap_or(false);
        }
        if let Ok(Some(button)) = element.closest("[data-copy-media]") {
            if button.has_attribute("aria-busy") {
                return true;
            }
            if let Some(input) = button
                .closest(".studio-media-card, .studio-media-reference")
                .ok()
                .flatten()
                .and_then(|p| p.query_selector("input[readonly]").ok().flatten())
                && let Ok(input) = input.dyn_into::<HtmlInputElement>()
            {
                let clipboard = self.win.navigator().clipboard();
                let pending = PendingButton::start(&button);
                spawn_local(async move {
                    let _pending = pending;
                    if !clipboard.is_undefined()
                        && !clipboard.is_null()
                        && JsFuture::from(clipboard.write_text(&input.value()))
                            .await
                            .is_ok()
                    {
                        button.set_text_content(Some("已复制"));
                    } else {
                        let _ = input.set_attribute("data-manual", "");
                        let _ = input.focus();
                        input.select();
                        button.set_text_content(Some("手动复制"));
                    }
                });
            }
            return true;
        }
        let Some(picker) = self.picker() else {
            return false;
        };
        if let Some(target) = element.get_attribute("data-avatar-reset") {
            if !self.posting.get() {
                let _ = self.stage_avatar(&target, "");
            }
            return true;
        }
        if let Ok(Some(button)) = element.closest(PICKER_BUTTONS) {
            if self.posting.get() && button.id() != "studio-choose-image" {
                return true;
            }
            // Settings shares this dialog. Reset the destination on every open,
            // including after Escape, before issuing a search or inserting.
            let _ = picker.remove_attribute("data-avatar-input");
            if let Some(target) = button.get_attribute("data-avatar-target") {
                let _ = picker.set_attribute("data-avatar-input", &target);
            }
            let _ = picker.set_attribute("data-pick", picker_kind(&button));
            if let Some(url) = self.gallery_url() {
                if !self.posting.get() {
                    self.invalidate();
                }
                if picker.show_modal().is_ok() {
                    self.load_picker(url);
                } else {
                    self.error("暂时无法打开图库，请从图片页复制引用。");
                }
            }
            return true;
        }
        if !picker.open() || !picker.contains(Some(element)) {
            return false;
        }
        if element.id() == "studio-picker-close" {
            picker.close();
            return true;
        }
        if element.id() == "studio-insert-ready" {
            if let Some(upload) = self.upload_controls() {
                self.insert_pictures(&upload.uploaded());
            }
            return true;
        }
        if let Some(path) = element.get_attribute("data-insert-media") {
            self.insert_pictures(&[(
                path,
                element.get_attribute("data-image-name").unwrap_or_default(),
            )]);
            return true;
        }
        if let Ok(Some(link)) = element.closest("a[href]")
            && let Some(url) = link
                .get_attribute("href")
                .and_then(|href| self.target(&href))
            && url.pathname() == PAGE
        {
            self.load_picker(url);
            return true;
        }
        false
    }

    pub(super) fn picker_submit(self: &Rc<Self>, form: &HtmlFormElement) {
        let Some(url) = self.gallery_url() else {
            return;
        };
        let Ok(data) = FormData::new_with_form(form) else {
            self.picker_status("无法读取图片表单，请重试。");
            return;
        };
        if form.id() == "studio-media-search" {
            url.search_params()
                .set("q", &data.get("q").as_string().unwrap_or_default());
            self.load_picker(url);
        }
    }

    fn load_picker(self: &Rc<Self>, url: Url) {
        let Some(dialog) = self.picker() else {
            return;
        };
        let Some(panel) = self.doc.get_element_by_id("studio-picker-panel") else {
            return;
        };
        let Some(results) = self.doc.get_element_by_id("studio-picker-results") else {
            return;
        };
        let params = url.search_params();
        let pick = params.get("pick").unwrap_or_default();
        let first = !params.has("cursor") && !params.has("q");
        let started = web_sys::js_sys::Date::now();
        if first {
            panel.set_scroll_top(0);
            // Only reuse untouched DOM (including decoded images) belonging
            // to this dialog and this pick mode. Never cache search or writes.
            if panel.get_attribute("data-first").as_deref() == Some(&pick)
                && (panel.has_attribute("aria-busy")
                    || (0.0..=30_000.).contains(&(self.picker_until.get() - started)))
            {
                return;
            }
            results.set_text_content(None);
            let _ = panel.set_attribute("data-first", &pick);
        } else {
            let _ = panel.remove_attribute("data-first");
        }
        self.picker_until.set(0.);
        let seq = self.picker_generation.get().wrapping_add(1);
        self.picker_generation.set(seq);
        self.picker_status("正在读取图库…");
        let pending = if params.has("q") && !params.has("cursor") {
            panel
                .query_selector("#studio-media-search button[type=submit]")
                .ok()
                .flatten()
                .map(|button| PendingButton::start(&button))
        } else {
            None
        };
        let _ = panel.set_attribute("aria-busy", "true");
        let _ = panel.set_attribute("inert", "");
        let s = self.clone();
        spawn_local(async move {
            let response = s.receive(url, None, false, true).await;
            drop(pending);
            if !dialog.is_connected() || s.picker_generation.get() != seq {
                return;
            }
            let _ = panel.remove_attribute("aria-busy");
            let _ = panel.remove_attribute("inert");
            let Ok((href, body, status, ..)) = response else {
                s.picker_status("连接中断，当前稿件已保留。重新打开图库可核对上传结果。");
                return;
            };
            if status == 401 || s.target(&href).is_none_or(|url| url.pathname() != PAGE) {
                s.picker_status("登录已失效。请先保留本页的修改，再重新登录。");
                return;
            }
            let parsed = DomParser::new()
                .and_then(|parser| parser.parse_from_string(&body, SupportedType::TextHtml));
            if let Ok(doc) = parsed {
                if status == 200
                    && let Ok(Some(library)) = doc.query_selector("#studio-media-library")
                    && matches!(
                        library.query_selector("script,iframe,object,embed"),
                        Ok(None)
                    )
                {
                    if first
                        && let Some(seconds) = library
                            .get_attribute("data-picker-seconds")
                            .and_then(|value| value.parse::<u32>().ok())
                    {
                        s.picker_until
                            .set(started + f64::from(seconds.min(30)) * 1000.);
                    }
                    results.replace_children_with_node_1(&library);
                    s.mount_gallery();
                    s.setup_upload();
                    panel.set_scroll_top(0);
                    s.picker_status("");
                    return;
                }
                if let Ok(Some(message)) = doc.query_selector("[role=alert]") {
                    s.picker_status(&message.text_content().unwrap_or_default());
                    return;
                }
            }
            s.picker_status("图库暂不可用，请重试。");
        });
    }

    // Gallery and local file are mutually exclusive. Keep the native file
    // chooser operable, but omit its empty File from the gallery submission.
    pub(super) fn stage_icon(&self, gallery: Option<(&str, &str)>) -> Result<()> {
        let input: HtmlInputElement = self
            .doc
            .get_element_by_id("site-icon-upload")
            .ok_or("file")?
            .dyn_into()?;
        let source: HtmlInputElement = self
            .doc
            .get_element_by_id("site-icon-source")
            .ok_or("source")?
            .dyn_into()?;
        let status = self
            .doc
            .get_element_by_id("site-icon-status")
            .ok_or("status")?;
        input.set_custom_validity("");
        input.set_required(gallery.is_none());
        if let Some((path, name)) = gallery {
            input.set_value("");
            input.remove_attribute("name")?;
            source.set_value(path);
            status.set_text_content(Some(&format!("已选图库图片：{name}")));
            let form = input.form().ok_or("form")?;
            form.set_attribute("data-im-changed", "")?;
            self.invalidate();
        } else {
            source.set_value("");
            input.set_name("icon");
            let file = input.files().and_then(|files| files.item(0));
            let label = file.map(|file| {
                if file.size() > crate::image_format::MAX_ICON as f64 {
                    input.set_custom_validity("网站图标不能超过 50 KiB。");
                    format!("{} 超过 50 KiB，请重新选择。", file.name())
                } else {
                    format!("已选本地图片：{}", file.name())
                }
            });
            status.set_text_content(label.as_deref());
        }
        Ok(())
    }

    // Only stage the private preview. Updating a published avatar requires
    // the owner to submit the specific row, even after a successful upload.
    fn stage_avatar(&self, target: &str, path: &str) -> Result<()> {
        let input: HtmlInputElement = self
            .doc
            .get_element_by_id(target)
            .ok_or("avatar")?
            .dyn_into()?;
        let row = input.closest(".studio-author-row")?.ok_or("author")?;
        let image = row.query_selector("img")?.ok_or("preview")?;
        if path.is_empty() {
            image.remove_attribute("src")?;
        } else {
            image.set_attribute("src", path)?;
        }
        input.set_value(path);
        let changed = input.default_value() != path;
        row.toggle_attribute_with_force("data-im-changed", changed)?;
        let submit = row.query_selector("button[type=submit]")?.ok_or("save")?;
        if changed {
            self.invalidate();
            let _ = submit.dyn_into::<HtmlElement>()?.focus();
        }
        Ok(())
    }

    fn insert_pictures(&self, pictures: &[(String, String)]) {
        if pictures.is_empty()
            || pictures
                .iter()
                .any(|(path, _)| private_media(path).is_none())
        {
            self.picker_status("图片地址未通过验证，请重试。");
            return;
        }
        let Some(dialog) = self.picker().filter(|dialog| dialog.open()) else {
            return;
        };
        if dialog.get_attribute("data-pick").as_deref() == Some("icon") {
            let (path, name) = &pictures[0];
            if pictures.len() == 1
                && !self.posting.get()
                && self.stage_icon(Some((path, name))).is_ok()
            {
                dialog.close();
                if let Ok(Some(button)) = self
                    .doc
                    .query_selector("#site-icon-form button[type=submit]")
                    && let Ok(button) = button.dyn_into::<HtmlElement>()
                {
                    let _ = button.focus();
                }
            } else {
                self.picker_status("暂时无法选择网站图标，请重新打开图库。");
            }
            return;
        }
        let init = EventInit::new();
        init.set_bubbles(true);
        let Ok(input) = Event::new_with_event_init_dict("input", &init) else {
            return;
        };
        if let Some(target) = dialog.get_attribute("data-avatar-input") {
            let path = &pictures[0].0;
            if pictures.len() != 1
                || private_media(path)
                    .is_none_or(|image| image.format != crate::image_format::ImageFormat::Png)
            {
                self.picker_status("头像只支持 PNG 图片。");
                return;
            }
            dialog.close();
            if self.stage_avatar(&target, path).is_err() {
                self.error("无法预览头像，请重新选择。");
            }
            return;
        }
        let Some(source) = self
            .doc
            .get_element_by_id("draft-markdown")
            .and_then(|el| el.dyn_into::<HtmlTextAreaElement>().ok())
        else {
            return;
        };
        // selectionEnd counts UTF-16 code units. Insert without overwriting a
        // user's selection, and leave the caret just after the new Markdown.
        let end = source
            .selection_end()
            .ok()
            .flatten()
            .unwrap_or(source.text_length());
        let markdown = pictures
            .iter()
            .map(|(path, name)| media_markdown(path, name))
            .collect::<Vec<_>>()
            .join("\n");
        if source
            .set_range_text_with_start_and_end_and_mode(&format!("\n{markdown}\n"), end, end, "end")
            .is_err()
        {
            self.picker_status("无法插入，请从图片页复制引用。");
            return;
        }
        dialog.close();
        if source.client_width() == 0 {
            self.editor_mode(false);
        }
        let _ = source.dispatch_event(&input);
        let _ = source.focus();
    }
}

// The selected files live on the native input. Results belong to that same
// form, so a retry cannot include completed files or leak into another draft.
struct Upload {
    form: HtmlFormElement,
    dialog: Option<HtmlDialogElement>,
    input: HtmlInputElement,
    submit: Element,
    status: Element,
    rows: Element,
    insert: Option<Element>,
}

enum Outcome {
    Saved(String),
    Rejected(String),
    Unconfirmed,
}

impl Upload {
    fn active(&self) -> bool {
        self.form.is_connected() && self.dialog.as_ref().is_none_or(HtmlDialogElement::open)
    }

    fn lock(&self, busy: bool) {
        self.input.set_disabled(busy);
        let _ = self
            .form
            .toggle_attribute_with_force("data-uploading", busy);
        if let Some(insert) = &self.insert {
            let _ = insert.set_attribute("hidden", "");
        }
        // Leave the close button and live progress usable during the transfer.
        let mut next = self.form.next_element_sibling();
        while let Some(rest) = next {
            next = rest.next_element_sibling();
            let _ = rest.toggle_attribute_with_force("inert", busy);
        }
    }

    fn ready(&self, label: &str, enabled: bool) {
        self.submit.set_text_content(Some(label));
        let _ = self
            .submit
            .toggle_attribute_with_force("disabled", !enabled);
    }

    fn selected(&self, doc: &Document) -> Result<()> {
        let files = self.input.files().ok_or("files")?;
        let n = files.length();
        let avatar = !self.input.multiple();
        self.rows.set_text_content(None);
        if let Some(insert) = &self.insert {
            insert.set_attribute("hidden", "")?;
        }
        self.ready(
            if avatar {
                "上传并选用"
            } else if self.dialog.is_some() {
                "上传并插入"
            } else {
                "上传图片"
            },
            n > 0,
        );
        if n == 0 {
            self.status.set_text_content(Some(if avatar {
                "请选择一张 PNG 头像。"
            } else {
                "可多选图片。"
            }));
            return Ok(());
        }
        self.status.set_text_content(Some(&format!("已选 {n} 张")));
        for i in 0..n {
            let name = files.item(i).ok_or("file")?.name();
            let row = doc.create_element("li")?;
            let title = doc.create_element("span")?;
            title.set_text_content(Some(&name));
            title.set_attribute("title", &name)?;
            row.append_child(&title)?;
            let state = doc.create_element("small")?;
            state.set_text_content(Some("待上传"));
            row.append_child(&state)?;
            self.rows.append_child(&row)?;
        }
        Ok(())
    }

    fn uploaded(&self) -> Vec<(String, String)> {
        let mut pictures = Vec::new();
        let mut row = self.rows.first_element_child();
        while let Some(item) = row {
            if let Some(path) = item.get_attribute("data-path")
                && let Some(name) = item.first_element_child().and_then(|t| t.text_content())
            {
                pictures.push((path, filename(&name)));
            }
            row = item.next_element_sibling();
        }
        pictures
    }

    async fn run(&self, shell: &Shell, url: Url) -> Result<()> {
        let files = self.input.files().ok_or("files")?;
        let rows = self.rows.query_selector_all("li")?;
        let n = files.length();
        if n == 0 || n != rows.length() {
            return Err("selection".into());
        }
        // The disabled file input is deliberately excluded. Set just one
        // original File per POST; never concatenate or decode the batch.
        let data = FormData::new_with_form(&self.form)?;
        if self.dialog.is_none() {
            data.set_with_str("pick", "gallery")?;
        }
        for i in 0..n {
            let row: Element = rows.item(i).ok_or("row")?.dyn_into()?;
            if row.has_attribute("data-path") || row.has_attribute("data-review") {
                continue;
            }
            let file = files.item(i).ok_or("file")?;
            let state = row.last_element_child().ok_or("state")?;
            state.set_text_content(Some("上传中…"));
            self.status.set_text_content(Some(&format!(
                "正在上传 {}/{n} · {}",
                i + 1,
                file.name()
            )));
            let mut stop = false;
            let result = {
                data.set_with_blob("image", &file)?;
                match shell
                    .receive(url.clone(), Some(data.clone().into()), true, true)
                    .await
                {
                    _ if !self.active() => return Ok(()),
                    Ok((href, body, 200, ..))
                        if shell.target(&href).is_some_and(|u| u.pathname() == PAGE) =>
                    {
                        shell
                            .accept_image(&body, self.dialog.is_some())
                            .map_or(Outcome::Unconfirmed, Outcome::Saved)
                    }
                    Ok((_, body, status @ 400..=499, ..)) => {
                        stop = matches!(status, 401 | 403);
                        Outcome::Rejected(
                            DomParser::new()?
                                .parse_from_string(&body, SupportedType::TextHtml)?
                                .query_selector("[role=alert]")?
                                .and_then(|e| e.text_content())
                                .unwrap_or_else(|| format!("请求失败（{status}）")),
                        )
                    }
                    _ => Outcome::Unconfirmed,
                }
            };
            match result {
                Outcome::Saved(path) => {
                    row.set_attribute("data-path", &path)?;
                    state.set_text_content(Some("已上传"));
                }
                Outcome::Unconfirmed => {
                    // A lost response is not proof that R2 did not commit.
                    row.set_attribute("data-review", "")?;
                    state.set_text_content(Some("结果未知，请先在图库核对"));
                    break;
                }
                Outcome::Rejected(reason) => {
                    let hint = if reason.starts_with("无法识别图片") {
                        state.set_attribute("title", &reason)?;
                        "格式或尺寸不符"
                    } else {
                        &reason
                    };
                    state.set_text_content(Some(&format!("失败：{hint}")));
                }
            }
            if stop {
                break;
            }
        }
        let pictures = self.uploaded();
        let done = pictures.len() as u32;
        let review = self.rows.query_selector_all("[data-review]")?.length();
        let retry = n - done - review;
        self.lock(false);
        self.form.remove_attribute("data-im-changed")?;
        if done == n {
            self.status
                .set_text_content(Some(&format!("已上传 {n} 张")));
            self.input.set_value("");
            self.ready("上传图片", false);
            if self.dialog.is_some() {
                shell.insert_pictures(&pictures);
            }
        } else {
            let mut summary = format!("已上传 {done} 张，未完成 {retry} 张");
            if review > 0 {
                summary.push_str(&format!("，另有 {review} 张请在图库核对，不会重传"));
            }
            self.status.set_text_content(Some(&summary));
            self.ready(
                if retry > 0 {
                    "重试未完成项"
                } else {
                    "请核对图库"
                },
                retry > 0,
            );
            if done > 0
                && let Some(insert) = &self.insert
            {
                insert.set_text_content(Some(&format!("插入成功的 {done} 张")));
                insert.remove_attribute("hidden")?;
            }
        }
        Ok(())
    }
}

impl Shell {
    fn upload_controls(&self) -> Option<Upload> {
        let form: HtmlFormElement = self
            .doc
            .get_element_by_id("studio-media-upload")?
            .dyn_into()
            .ok()?;
        Some(Upload {
            dialog: self.picker().filter(|d| d.contains(Some(&form))),
            input: self
                .doc
                .get_element_by_id("studio-image")?
                .dyn_into()
                .ok()?,
            submit: form.query_selector("button[type=submit]").ok()??,
            status: self.doc.get_element_by_id("studio-upload-status")?,
            rows: self.doc.get_element_by_id("studio-upload-files")?,
            insert: self.doc.get_element_by_id("studio-insert-ready"),
            form,
        })
    }

    pub(super) fn setup_upload(&self) {
        if let Some(upload) = self.upload_controls() {
            upload
                .input
                .set_multiple(upload.input.accept() != "image/png");
            let _ = upload.selected(&self.doc);
        }
    }

    pub(super) fn upload_batch(self: &Rc<Self>) {
        let Some(upload) = self.upload_controls() else {
            return;
        };
        let gallery = upload.dialog.is_none();
        if upload.submit.has_attribute("disabled") || (gallery && self.posting.get()) {
            return;
        }
        let Some(url) = (if gallery {
            self.target(PAGE)
        } else {
            self.gallery_url()
        }) else {
            return;
        };
        if gallery {
            self.invalidate();
            self.error("");
            self.posting.set(true);
        }
        let pending = PendingButton::start(&upload.submit);
        let _ = upload.submit.set_attribute("disabled", "");
        upload.lock(true);
        let s = self.clone();
        spawn_local(async move {
            let result = upload.run(&s, url).await;
            drop(pending);
            if result.is_err() && upload.active() {
                upload.lock(false);
                upload.ready("请核对图库", false);
                upload
                    .status
                    .set_text_content(Some("上传中断，请先在图库核对，再重新选择。"));
            }
            if gallery {
                s.posting.set(false);
            }
        });
    }

    fn accept_image(&self, body: &str, picking: bool) -> Option<String> {
        if picking {
            return private_media(body).map(|_| body.to_owned());
        }
        let doc = DomParser::new()
            .ok()?
            .parse_from_string(body, SupportedType::TextHtml)
            .ok()?;
        let card = doc.query_selector("li.studio-media-card").ok()??;
        if card
            .query_selector("script,iframe,object,embed")
            .ok()?
            .is_some()
        {
            return None;
        }
        let path = card
            .query_selector("a[href]")
            .ok()??
            .get_attribute("href")?;
        private_media(&path)?;
        self.doc
            .query_selector(".studio-media-grid")
            .ok()??
            .prepend_with_node_1(&card)
            .ok()?;
        if let Some(empty) = self.doc.get_element_by_id("studio-media-empty") {
            empty.remove();
        }
        Some(path)
    }
}

// One delegated listener pair also covers cards inserted by a Studio swap.
pub(super) fn usage_hover(event: Event) {
    let Some(pointer) = event.dyn_ref::<web_sys::PointerEvent>() else {
        return;
    };
    if pointer.pointer_type() != "mouse" {
        return;
    }
    let Some(element) = node(&event) else { return };
    let Ok(Some(usage)) = element.closest(".studio-media-usage") else {
        return;
    };
    let Some(panel) = usage
        .last_element_child()
        .and_then(|el| el.dyn_into::<HtmlElement>().ok())
    else {
        return;
    };
    if event.type_() == "pointerover" {
        if element.has_attribute("popovertarget")
            && matches!(panel.matches(":popover-open"), Ok(false))
            && panel.show_popover().is_ok()
        {
            let _ = panel.set_attribute("data-usage-preview", "");
        }
    } else if panel.has_attribute("data-usage-preview")
        && !pointer
            .related_target()
            .is_some_and(|t| usage.contains(t.dyn_ref::<web_sys::Node>()))
    {
        let _ = panel.remove_attribute("data-usage-preview");
        let _ = panel.hide_popover();
    }
}
