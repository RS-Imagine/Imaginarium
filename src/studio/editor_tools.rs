//! In-place Markdown edits. DOM selection offsets are UTF-16, not Rust byte offsets.
use super::*;
use crate::markdown_links;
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
            && self.doc.get_element_by_id("studio-edit-form").is_some()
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
        let Some(form) = self.doc.get_element_by_id("studio-edit-form") else {
            return;
        };
        let result = match command {
            "immersive" => self.toggle_immersive(&form),
            "cancel" => self.close_insert(),
            _ => self.format_selection(command),
        };
        if result.is_err() {
            self.error("未能完成编辑，请重新选择正文后再试。");
        }
    }

    fn close_insert(&self) -> Result<()> {
        self.doc
            .query_selector(".studio-md-dialog[open]")?
            .ok_or("dialog")?
            .dyn_into::<HtmlDialogElement>()?
            .close();
        Ok(())
    }

    fn insert_field(&self, name: &str) -> Result<HtmlInputElement> {
        Ok(self
            .doc
            .get_element_by_id(&format!("studio-{name}"))
            .ok_or("field")?
            .dyn_into()?)
    }

    fn show_insert(&self, command: &str, text: &str) -> Result<()> {
        let dialog = self
            .doc
            .get_element_by_id(&format!("studio-{command}-dialog"))
            .ok_or("dialog")?
            .dyn_into::<HtmlDialogElement>()?;
        let alert = dialog.query_selector("[role=alert]")?.ok_or("alert")?;
        alert.set_attribute("hidden", "")?;
        let target = if command == "link" {
            let url = self.insert_field("link-url")?;
            let label = self.insert_field("link-label")?;
            if let Some(address) = destination(text.trim()) {
                url.set_value(&address);
                label.set_value("");
                label
            } else {
                label.set_value(&text.replace('\n', " "));
                url.set_value("");
                if text.is_empty() { label } else { url }
            }
        } else {
            let head = self.insert_field("table-head")?;
            let headers = text.trim().replace(['\t', '\n'], ",");
            head.set_value(&headers);
            let cols = if headers.is_empty() {
                3
            } else {
                headers.split([',', '，']).count().min(16)
            };
            self.insert_field("table-cols")?
                .set_value(&cols.to_string());
            self.insert_field("table-rows")?.set_value("2");
            self.insert_field("table-cols")?
        };
        dialog.show_modal()?;
        focus(&target)
    }

    fn insert_error(&self, message: &str) -> Result<()> {
        let alert = self
            .doc
            .query_selector(".studio-md-dialog[open] [role=alert]")?
            .ok_or("alert")?;
        alert.set_text_content(Some(message));
        alert.remove_attribute("hidden")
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
            "link" | "table" => return self.show_insert(command, text),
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
            "insert-link" => {
                let address = self.insert_field("link-url")?.value();
                let Some(url) = destination(address.trim()) else {
                    return self.insert_error("请检查链接地址或协议，不能使用私有路径。");
                };
                let label = self.insert_field("link-label")?.value();
                let label = if label.trim().is_empty() {
                    &url
                } else {
                    label.trim()
                };
                let escaped = literal(label);
                // Angle delimiters protect unbalanced parentheses, and escaped
                // ampersands preserve query parameters that resemble entities.
                let edit = format!("[{escaped}](<{}>)", url.replace('&', r"\&"));
                self.close_insert()?;
                let len = units(&edit);
                (edit, len, 0)
            }
            "insert-table" => {
                let count = |field: &str, max: usize| -> Result<usize> {
                    self.insert_field(field)?
                        .value()
                        .parse::<usize>()
                        .ok()
                        .filter(|v| (1..=max).contains(v))
                        .ok_or("size".into())
                };
                let cols = count("table-cols", 16)?;
                let rows = count("table-rows", 50)?;
                let headers = self.insert_field("table-head")?.value();
                let names: Vec<_> = headers.split([',', '，']).map(str::trim).collect();
                if names.len() > cols {
                    return self.insert_error("表头数量超过列数，请调整列数或表头。");
                }
                let mut edit = block_gap(before.chars().rev()).to_owned();
                edit.push('|');
                for i in 0..cols {
                    let name = names
                        .get(i)
                        .filter(|s| !s.is_empty())
                        .map_or_else(|| format!("表头 {}", i + 1), |s| literal(s));
                    edit.push_str(&format!(" {name} |"));
                }
                edit.push_str(&format!("\n|{}", " --- |".repeat(cols)));
                let offset = units(&edit) + 3;
                edit.push_str(&format!("\n|{}", "   |".repeat(cols)).repeat(rows));
                edit.push_str(block_gap(after.chars()));
                self.close_insert()?;
                (edit, offset, 0)
            }
            "heading" | "quote" | "list" | "ordered" | "task" => {
                // Insert markers at line starts, even for partial-line selections.
                let first = before.rsplit('\n').next().unwrap_or_default();
                start -= units(first);
                let marker = match command {
                    "heading" => "## ",
                    "quote" => "> ",
                    "list" => "- ",
                    "task" => "- [ ] ",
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

fn block_gap(mut adjacent: impl Iterator<Item = char>) -> &'static str {
    match (adjacent.next(), adjacent.next()) {
        (None, _) | (Some('\n'), Some('\n')) => "",
        (Some('\n'), _) => "\n",
        _ => "\n\n",
    }
}

fn literal(text: &str) -> String {
    let mut escaped = String::new();
    for c in text.chars() {
        if r"\[]!*_~`|<>&".contains(c) {
            escaped.push('\\');
        }
        escaped.push(c);
    }
    escaped
}

fn destination(text: &str) -> Option<String> {
    let url = if markdown_links::email(text) {
        format!("mailto:{text}")
    } else if text.starts_with("www.") {
        format!("https://{text}")
    } else {
        text.to_owned()
    };
    let url = url.replace(' ', "%20").replace('|', "%7C");
    markdown_links::safe(&url).then_some(url)
}
