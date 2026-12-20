//! Editor DOM and draft lifecycle. Keep the textarea mounted while saving,
//! writing, previewing, or restoring state from a server response.
use super::*;

const EDITOR_FIELDS: &[&str] = &[
    "draft-title",
    "draft-date",
    "draft-updated",
    "draft-slug",
    "draft-markdown",
    "draft-summary",
    "draft-authors",
];

impl Shell {
    pub(super) fn dirty(&self) -> bool {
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

    pub(super) fn may_leave(&self) -> bool {
        !self.dirty()
            || self
                .win
                .confirm_with_message(
                    "当前稿件有未保存的修改。确定放弃并切换吗？选「取消」可留在这里保存。",
                )
                .unwrap_or(false)
    }

    pub(super) fn editor_values(&self) -> Vec<(&'static str, String)> {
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

    pub(super) fn article_form(&self) -> Option<HtmlFormElement> {
        self.doc
            .get_element_by_id("studio-edit-form")
            .filter(|form| form.has_attribute("data-autosave"))
            .and_then(|form| form.dyn_into().ok())
    }

    pub(super) fn autosave_status(&self, message: &str) {
        if let Some(element) = self
            .doc
            .get_element_by_id("studio-autosave-status")
            .and_then(|e| e.dyn_into::<HtmlElement>().ok())
        {
            element.set_text_content(Some(message));
            element.set_hidden(message.is_empty());
        }
    }

    pub(super) fn cancel_autosave(&self) {
        if let Some(id) = self.autosave_timer.take() {
            self.win.clear_timeout_with_handle(id);
        }
    }

    pub(super) fn schedule_autosave(&self) {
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

    pub(super) fn save_editor(self: &Rc<Self>, auto: bool) -> bool {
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

    pub(super) fn auto_error(&self, message: &str) {
        self.autosave_blocked.set(true);
        self.queued_navigation.borrow_mut().take();
        self.autosave_status("自动保存未完成；请保留当前输入并手动重试。");
        self.error(message);
    }

    // Preserve the actual writing controls on first save, manual save and
    // autosave. Replacing even a focused-then-restored textarea loses IME state,
    // the native undo stack and the soft keyboard on some mobile browsers.
    pub(super) fn update_editor(&self, incoming: &Element, newer: &[(&str, String)]) -> Result<()> {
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
    pub(super) fn editor_mode(&self, preview: bool) {
        self.set_view(if preview { "preview" } else { "write" });
    }

    pub(super) fn available_view<'a>(&self, view: &'a str) -> &'a str {
        match (
            view,
            self.desktop.as_ref().map(web_sys::MediaQueryList::matches),
        ) {
            ("info", Some(true)) | ("split", Some(false)) => "write",
            _ => view,
        }
    }

    pub(super) fn set_view(&self, view: &str) {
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

    pub(super) fn sync_byline(&self, include_custom: bool) -> Result<()> {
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

    pub(super) fn toggle_byline(&self, button: &Element) -> Result<()> {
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

    pub(super) fn download_draft(&self) -> Result<()> {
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

    pub(super) fn request_markdown(&self) {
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

    pub(super) fn update_word_count(&self, label: &Element, source: &str) {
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

    pub(super) fn repaint(&self) {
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
}
