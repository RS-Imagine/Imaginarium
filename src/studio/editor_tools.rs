//! In-place Markdown edits. DOM selection offsets are UTF-16, not Rust byte offsets.
use super::*;
use web_sys::{EventInit, FocusOptions, HtmlDocument};

fn split_at_units(text: &str, mut units: u32) -> Option<(&str, &str)> {
    for (i, ch) in text.char_indices() {
        if units == 0 {
            return Some(text.split_at(i));
        }
        units = units.checked_sub(ch.len_utf16() as u32)?;
    }
    (units == 0).then_some((text, ""))
}

fn units(text: &str) -> u32 {
    text.encode_utf16().count() as u32
}

fn focus(element: &HtmlElement) -> Result<()> {
    let options = FocusOptions::new();
    options.set_prevent_scroll(true);
    element.focus_with_options(&options)
}

impl Shell {
    pub(super) fn editor_key(&self, key: &KeyboardEvent) {
        if self.composing.get() || key.is_composing() || key.default_prevented() {
            return;
        }
        if key.key() == "Escape"
            && !key.repeat()
            && let Ok(Some(form)) = self.doc.query_selector("#studio-edit-form[data-immersive]")
            && matches!(self.doc.query_selector("dialog[open]"), Ok(None))
        {
            key.prevent_default();
            let _ = self.toggle_immersive(&form);
        } else if (key.ctrl_key() || key.meta_key())
            && !key.alt_key()
            && !key.shift_key()
            && node(key).is_some_and(|target| target.id() == "draft-markdown")
            && self.article_form().is_some()
        {
            let command = match key.key().to_ascii_lowercase().as_str() {
                "b" => "bold",
                "i" => "italic",
                "k" => "link",
                _ => return,
            };
            key.prevent_default();
            if !key.repeat() {
                self.markdown_action(command);
            }
        }
    }

    pub(super) fn markdown_action(&self, command: &str) {
        if self.composing.get() {
            return;
        }
        let Some(form) = self.article_form() else {
            return;
        };
        let result = if command == "immersive" {
            self.toggle_immersive(&form)
        } else {
            self.format_selection(command)
        };
        if result.is_err() {
            self.error("未能完成编辑，请重新选择正文后再试。");
        }
    }

    fn toggle_immersive(&self, form: &Element) -> Result<()> {
        let panes = self
            .doc
            .get_element_by_id("studio-editor-panes")
            .ok_or("panes")?;
        let view = panes.get_attribute("data-live-view").ok_or("view")?;
        let previous = form.get_attribute("data-immersive");
        let (pressed, label, target) = if let Some(previous) = previous {
            form.remove_attribute("data-immersive")?;
            if previous != view {
                self.set_view(&previous);
            }
            ("false", "沉浸写作", "studio-immersive")
        } else {
            form.set_attribute("data-immersive", &view)?;
            if view == "info" {
                self.set_view("write");
            }
            let target = if view == "preview" {
                "studio-live-page"
            } else {
                "draft-markdown"
            };
            ("true", "退出沉浸写作", target)
        };
        let button = self
            .doc
            .get_element_by_id("studio-immersive")
            .ok_or("button")?;
        button.set_attribute("aria-pressed", pressed)?;
        button.set_attribute("aria-label", label)?;
        button.set_attribute("title", label)?;
        focus(
            &self
                .doc
                .get_element_by_id(target)
                .ok_or("focus")?
                .dyn_into()?,
        )
    }

    fn format_selection(&self, command: &str) -> Result<()> {
        let source = self
            .doc
            .get_element_by_id("draft-markdown")
            .ok_or("source")?
            .dyn_into::<HtmlTextAreaElement>()?;
        if source.client_width() == 0 || source.disabled() || source.read_only() {
            return Ok(());
        }
        let mut start = source.selection_start()?.ok_or("start")?;
        let mut end = source.selection_end()?.ok_or("end")?;
        let direction = source.selection_direction()?.unwrap_or_default();
        let value = source.value();
        let (before, tail) = split_at_units(&value, start).ok_or("start")?;
        let (text, after) = split_at_units(tail, end - start).ok_or("end")?;
        let wrap = |left: &str, text: &str, right: &str| {
            (format!("{left}{text}{right}"), units(left), units(text))
        };
        let (edit, offset, length) = match command {
            "bold" | "italic" => {
                let (mark, label) = if command == "bold" {
                    ("**", "粗体")
                } else {
                    ("*", "斜体")
                };
                let layers = before
                    .bytes()
                    .rev()
                    .take_while(|b| *b == b'*')
                    .count()
                    .min(after.bytes().take_while(|b| *b == b'*').count());
                if !text.is_empty() && (layers == mark.len() || layers == 3) {
                    start -= units(mark);
                    end += units(mark);
                    wrap("", text, "")
                } else {
                    wrap(mark, if text.is_empty() { label } else { text }, mark)
                }
            }
            "code" | "code-block" => {
                let block = command == "code-block";
                let text = if text.is_empty() { "代码" } else { text };
                // Neither nested fences nor edge backticks close the inserted span.
                let longest = text
                    .split(|c| c != '`')
                    .map(str::len)
                    .max()
                    .unwrap_or_default();
                let fence = "`".repeat((longest + 1).max(if block { 3 } else { 1 }));
                if block {
                    let left = if before.is_empty() || before.ends_with('\n') {
                        ""
                    } else {
                        "\n"
                    };
                    let right = if after.is_empty() || after.starts_with('\n') {
                        ""
                    } else {
                        "\n"
                    };
                    let newline = if text.ends_with('\n') { "" } else { "\n" };
                    wrap(
                        &format!("{left}{fence}\n"),
                        text,
                        &format!("{newline}{fence}{right}"),
                    )
                } else if text.starts_with('`') || text.ends_with('`') {
                    wrap(&format!("{fence} "), text, &format!(" {fence}"))
                } else {
                    wrap(&fence, text, &fence)
                }
            }
            "link" => {
                if (text.starts_with("https://") || text.starts_with("http://"))
                    && !text.contains(['\n', '<', '>'])
                {
                    wrap("[", "链接文字", &format!("](<{text}>)"))
                } else if text.is_empty() {
                    wrap("[", "链接文字", "](https://)")
                } else {
                    let label = text
                        .replace('\\', "\\\\")
                        .replace('[', "\\[")
                        .replace(']', "\\]");
                    wrap(&format!("[{label}]("), "https://", ")")
                }
            }
            "heading" | "quote" | "list" | "ordered" => {
                // Insert markers at line starts, even for partial-line selections.
                let first = before.rsplit('\n').next().unwrap_or_default();
                start -= units(first);
                let marker = match command {
                    "heading" => "## ",
                    "quote" => "> ",
                    "list" => "- ",
                    _ => "1. ",
                };
                let mut edit = format!("{marker}{first}");
                let offset = units(&edit);
                for (i, line) in text.split_inclusive('\n').enumerate() {
                    if i != 0 {
                        if command == "ordered" {
                            edit.push_str(&format!("{}. ", i + 1));
                        } else {
                            edit.push_str(marker);
                        }
                    }
                    edit.push_str(line);
                }
                let length = units(&edit) - offset;
                (edit, offset, length)
            }
            _ => return Ok(()),
        };
        focus(&source)?;
        source.set_selection_range(start, end)?;
        // Chromium can emit input per newline. Batch those into one repaint
        // and autosave; use a single range edit for very large selections.
        let batch = edit.contains('\n');
        if batch {
            source.set_attribute("data-formatting", "")?;
        }
        let native = edit.lines().nth(64).is_none()
            && self.doc.dyn_ref::<HtmlDocument>().is_some_and(|doc| {
                doc.exec_command_with_show_ui_and_value("insertText", false, &edit)
                    .unwrap_or(false)
            });
        if batch {
            source.remove_attribute("data-formatting")?;
        }
        if !native {
            source.set_range_text_with_start_and_end_and_mode(&edit, start, end, "end")?;
        }
        if batch || !native {
            let init = EventInit::new();
            init.set_bubbles(true);
            source.dispatch_event(&Event::new_with_event_init_dict("input", &init)?)?;
        }
        source.set_selection_range_with_direction(
            start + offset,
            start + offset + length,
            &direction,
        )
    }
}
