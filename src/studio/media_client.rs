//! One modal gallery. The draft and its native textarea never leave the DOM.
//! Late uploads may finish in the private library, never in a different draft.
use super::*;
use crate::studio_identifiers::private_media;
use web_sys::EventInit;

const PAGE: &str = "/studio/media";

impl Shell {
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

    fn gallery_url(&self) -> Option<Url> {
        let url = self.target(PAGE)?;
        let avatar = self.doc.get_element_by_id("author-image").is_some();
        url.search_params()
            .set("pick", if avatar { "avatar" } else { "editor" });
        Some(url)
    }

    pub(super) fn media_click(self: &Rc<Self>, element: &Element) -> bool {
        if let Ok(Some(button)) = element.closest("[data-copy-media]") {
            if let Some(input) = button
                .parent_element()
                .and_then(|p| p.query_selector("input[readonly]").ok().flatten())
                && let Ok(input) = input.dyn_into::<HtmlInputElement>()
            {
                let clipboard = self.win.navigator().clipboard();
                spawn_local(async move {
                    if !clipboard.is_undefined()
                        && !clipboard.is_null()
                        && JsFuture::from(clipboard.write_text(&input.value()))
                            .await
                            .is_ok()
                    {
                        button.set_text_content(Some("已复制"));
                    } else {
                        let _ = input.focus();
                        input.select();
                        button.set_text_content(Some("已选中，请手动复制"));
                    }
                });
            }
            return true;
        }
        let Some(picker) = self.picker() else {
            return false;
        };
        if element
            .closest("#studio-choose-image")
            .ok()
            .flatten()
            .is_some()
        {
            if let Some(url) = self.gallery_url() {
                if !self.posting.get() {
                    self.invalidate();
                }
                if picker.show_modal().is_ok() {
                    if let Some(panel) = self.doc.get_element_by_id("studio-picker-panel") {
                        panel.set_text_content(None);
                    }
                    picker.set_scroll_top(0);
                    self.load_picker(url, None);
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
        if let Some(path) = element.get_attribute("data-insert-media") {
            self.insert_picture(&path);
            return true;
        }
        if let Ok(Some(link)) = element.closest("a[href]")
            && let Some(url) = link
                .get_attribute("href")
                .and_then(|href| self.target(&href))
            && url.pathname() == PAGE
        {
            self.load_picker(url, None);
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
        if form.id() == "studio-media-upload" {
            self.load_picker(url, Some(data.into()));
        } else if form.id() == "studio-media-search" {
            url.search_params()
                .set("q", &data.get("q").as_string().unwrap_or_default());
            self.load_picker(url, None);
        }
    }

    fn load_picker(self: &Rc<Self>, url: Url, body: Option<JsValue>) {
        let Some(dialog) = self.picker() else {
            return;
        };
        let Some(panel) = self.doc.get_element_by_id("studio-picker-panel") else {
            return;
        };
        let seq = self.picker_generation.get().wrapping_add(1);
        self.picker_generation.set(seq);
        let upload = body.is_some();
        self.picker_status(if upload {
            "正在上传原图…"
        } else {
            "正在读取图库…"
        });
        let _ = panel.set_attribute("aria-busy", "true");
        let _ = panel.set_attribute("inert", "");
        let s = self.clone();
        spawn_local(async move {
            let response = s.receive(url, body, upload, true).await;
            if !dialog.is_connected() || !dialog.open() || s.picker_generation.get() != seq {
                return;
            }
            let _ = panel.remove_attribute("aria-busy");
            let _ = panel.remove_attribute("inert");
            let Ok((href, body, status)) = response else {
                s.picker_status("连接中断，当前稿件已保留。重新打开图库可核对上传结果。");
                return;
            };
            if status == 401 || s.target(&href).is_none_or(|url| url.pathname() != PAGE) {
                s.picker_status("登录已失效。请先保留本页的修改，再重新登录。");
                return;
            }
            if upload && status == 200 {
                s.insert_picture(&body);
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
                    panel.replace_children_with_node_1(&library);
                    dialog.set_scroll_top(0);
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

    fn insert_picture(&self, path: &str) {
        let Some(image) = private_media(path) else {
            self.picker_status("图片地址未通过验证，请重试。");
            return;
        };
        let Some(dialog) = self.picker().filter(|dialog| dialog.open()) else {
            return;
        };
        let init = EventInit::new();
        init.set_bubbles(true);
        let Ok(input) = Event::new_with_event_init_dict("input", &init) else {
            return;
        };
        if let Some(avatar) = self
            .doc
            .get_element_by_id("author-image")
            .and_then(|el| el.dyn_into::<HtmlInputElement>().ok())
        {
            if image.format != crate::image_format::ImageFormat::Png {
                self.picker_status("头像只支持 PNG 图片。");
                return;
            }
            avatar.set_value(path);
            dialog.close();
            let _ = avatar.dispatch_event(&input);
            let _ = avatar.focus();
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
        if source
            .set_range_text_with_start_and_end_and_mode(
                &format!("\n![图片描述]({path})\n"),
                end,
                end,
                "end",
            )
            .is_err()
        {
            self.picker_status("无法插入，请从图片页复制引用。");
            return;
        }
        dialog.close();
        self.editor_mode(false);
        let _ = source.dispatch_event(&input);
        let _ = source.focus();
    }
}
