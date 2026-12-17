//! One publication attempt, scoped to its actual native submitter. The
//! receipt is only consumed by the initiating POST, never on a later visit.
use super::*;

pub(super) const SITE_PUBLISH: &str = "/studio/settings/publish";

enum Target {
    Site,
    Entry { id: String, generation: u64 },
}

pub(super) struct Release {
    button: HtmlElement,
    target: Target,
    revision: u64,
    receipt: String,
    pub(super) quick: bool,
}

fn paint(button: &Element, phase: &str, label: &str) -> Result<()> {
    let busy = phase == "pending";
    button.set_attribute("data-release", phase)?;
    button.set_attribute("aria-busy", if busy { "true" } else { "false" })?;
    if busy || phase == "done" {
        button.set_attribute("aria-disabled", "true")?;
    } else {
        button.remove_attribute("aria-disabled")?;
    }
    if let Some(text) = button.query_selector(".studio-publish-label")? {
        text.set_text_content(Some(label));
    }
    Ok(())
}

impl Release {
    pub(super) fn new(button: &HtmlElement, url: &Url, data: &FormData) -> Result<Self> {
        let path = url.pathname();
        if path == SITE_PUBLISH {
            let number = |key: &str| data.get(key).as_string()?.parse::<u64>().ok();
            let previous = number("public_revision").ok_or("public revision")?;
            let revision = number("revision")
                .filter(|n| *n > previous)
                .ok_or("revision")?;
            return Ok(Self {
                button: button.clone(),
                target: Target::Site,
                revision,
                receipt: format!("settings:{revision}:{previous}"),
                quick: false,
            });
        }
        let mut parts = path.split('/').skip(2);
        let section = parts.next().ok_or("section")?;
        let id = match parts.next() {
            Some("new") => data.get("draft_id").as_string().ok_or("id")?,
            Some(id) => id.to_owned(),
            None => return Err("id".into()),
        };
        if !crate::studio_identifiers::valid_id(&id) {
            return Err("id".into());
        }
        let editor = button.get_attribute("name").as_deref() == Some("publish");
        let generation = if editor {
            button.get_attribute("value")
        } else {
            data.get("generation").as_string()
        }
        .and_then(|s| s.parse::<u64>().ok())
        .and_then(|n| n.checked_add(1))
        .ok_or("generation")?;
        let revision = data
            .get("revision")
            .as_string()
            .map_or(Some(0), |s| s.parse::<u64>().ok())
            .and_then(|n| n.checked_add(u64::from(editor)))
            .ok_or("revision")?;
        Ok(Self {
            button: button.clone(),
            receipt: format!("{section}/{id}:{revision}:{generation}"),
            target: Target::Entry { id, generation },
            revision,
            quick: data.has("quick"),
        })
    }

    pub(super) fn site(&self) -> bool {
        matches!(self.target, Target::Site)
    }

    pub(super) fn start(&self, doc: &Document) {
        // A short's time is immutable at its first release. Leave all
        // other inputs editable, without discarding an in-flight time edit.
        if let Target::Entry { id, .. } = &self.target
            && let Ok(Some(date)) = doc.query_selector(&format!(
                "#studio-edit-form[data-short='{id}'] #draft-date:not([readonly])"
            ))
        {
            let _ = date.set_attribute("data-release-lock", "");
            let _ = date.set_attribute("readonly", "");
        }
        let _ = paint(&self.button, "pending", "发布中");
    }

    pub(super) fn focused(&self, doc: &Document) -> bool {
        doc.active_element().as_ref() == Some(self.button.as_ref())
    }

    pub(super) fn check(
        &self,
        status: u16,
        receipt: Option<&str>,
        incoming: &Element,
        shell: &Shell,
        newer: &[(&str, String)],
    ) -> std::result::Result<(), String> {
        let editor = self.button.get_attribute("name").as_deref() == Some("publish");
        let matches_value = |selector: &str, number: u64| {
            incoming
                .query_selector(selector)
                .ok()
                .flatten()
                .and_then(|el| el.get_attribute("value"))
                .is_some_and(|value| value == number.to_string())
        };
        if status == 200
            && receipt == Some(&self.receipt)
            && self.button.is_connected()
            && match &self.target {
                Target::Site => {
                    matches_value("#site-form [name=revision]", self.revision)
                        && matches!(incoming.query_selector(".studio-publish"), Ok(None))
                }
                Target::Entry { generation, .. } => {
                    !editor
                        || (matches_value("#studio-edit-form [name=revision]", self.revision)
                            && matches_value("#studio-edit-form .studio-publish", *generation))
                }
            }
        {
            return Ok(());
        }
        // Draft save and release use separate conditional writes. Even if
        // release failed, carry forward a confirmed saved revision for retry.
        if editor
            && matches_value("#studio-edit-form [name=revision]", self.revision)
            && let Ok(Some(warning)) =
                incoming.query_selector("#studio-edit-form [data-release-warning]")
            && shell.update_editor(incoming, newer).is_ok()
        {
            return Err(warning.text_content().unwrap_or_default());
        }
        Err("未能确认发布结果。请先核对公开版本，再决定是否重试。".into())
    }

    // A pending release can finish while the operator is already typing
    // the next edit. Replace the action strip, not their controls or focus.
    pub(super) fn sync_settings(&self, doc: &Document, incoming: &Element) -> Result<()> {
        let current = doc.get_element_by_id("site-form").ok_or("site")?;
        let next = incoming.query_selector("#site-form")?.ok_or("site")?;
        if current.has_attribute("data-im-changed") {
            next.set_attribute("data-im-changed", "")?;
        }
        let next_slot = settings_slot(&next)?;
        settings_slot(&current)?.replace_with_with_node_1(&next_slot)?;
        if let Some(notice) = doc.query_selector(".studio-settings .studio-setting-notice")? {
            notice.remove();
        }
        Ok(())
    }

    // Preserve the local writing surface during a card action. Its matching
    // editor now needs the new generation, not a replacement textarea.
    pub(super) fn sync_quick(&self, doc: &Document) -> Result<()> {
        let Target::Entry { id, generation } = &self.target else {
            return Err("entry".into());
        };
        let Some(form) = doc
            .get_element_by_id("studio-edit-form")
            .filter(|el| el.get_attribute("data-short").as_ref() == Some(id))
        else {
            return Ok(());
        };
        if let Some(control) = form.query_selector(".studio-publish")? {
            control.set_attribute("value", &generation.to_string())?;
            control.set_attribute("data-label", "发布新版")?;
            paint(&control, "", "发布新版")?;
        }
        if let Some(date) = form.query_selector("#draft-date")? {
            date.set_attribute("readonly", "")?;
        }
        if let Some(delete) = form.query_selector(".studio-delete-draft")? {
            delete.remove();
        }
        if let Some(hint) = form.query_selector("#draft-date-hint")? {
            hint.set_text_content(Some("首次发布后时间固定，撤回后也会保留。"));
        }
        Ok(())
    }

    pub(super) fn finish(
        &self,
        shell: &Shell,
        success: bool,
        focused: bool,
        draft: bool,
    ) -> Result<()> {
        let doc = &shell.doc;
        if let Some(date) = doc.query_selector("[data-release-lock]")? {
            date.remove_attribute("data-release-lock")?;
            if !success && self.button.is_connected() {
                date.remove_attribute("readonly")?;
            }
        }
        let button = if self.button.is_connected() {
            self.button.clone()
        } else if draft {
            doc.query_selector("#studio-edit-form .studio-publish")?
                .ok_or("editor publish")?
                .dyn_into::<HtmlElement>()?
        } else {
            // A published card/panel no longer has a submit form. Retain
            // the initiating control as a non-submitting, focused receipt.
            let slot = match &self.target {
                Target::Site => Some(settings_slot(
                    &doc.get_element_by_id("site-form").ok_or("site")?,
                )?),
                Target::Entry { id, .. } if self.quick => doc
                    .query_selector(&format!("#studio-short-list [data-short='{id}']"))?
                    .and_then(|body| body.parent_element())
                    .and_then(|card| card.query_selector(".studio-actions").ok().flatten())
                    .or(doc.query_selector("#studio-short-list .studio-list-heading")?),
                Target::Entry { .. } => doc
                    .query_selector(".studio-publication-panel")?
                    .and_then(|panel| panel.previous_element_sibling())
                    .and_then(|head| {
                        head.query_selector(".studio-editor-commands")
                            .ok()
                            .flatten()
                    }),
            }
            .ok_or("release slot")?;
            self.button.set_attribute("type", "button")?;
            slot.append_child(&self.button)?;
            self.button.clone()
        };
        if success && draft && shell.dirty() {
            paint(&button, "", "发布新版")?;
            if let Some(form) = doc.get_element_by_id("studio-edit-form") {
                unpublished_changes(&form);
            }
            let message = format!("版本 {} 已发布。新输入尚未发布。", self.revision);
            if let Some(label) = doc.get_element_by_id("studio-save-confirmation") {
                label.set_text_content(Some(&message));
            }
            shell.status(&message);
        } else if success {
            paint(&button, "done", "已发布")?;
            if self.site() && shell.edited_while_posting.get() {
                shell.status("已发布保存的版本，新输入尚未保存。");
            } else {
                shell.status(&format!("版本 {} 已发布。", self.revision));
            }
        } else {
            paint(&button, "error", "重试发布")?;
        }
        if focused && !self.focused(doc) {
            let options = web_sys::FocusOptions::new();
            options.set_prevent_scroll(true);
            button.focus_with_options(&options)?;
        }
        Ok(())
    }
}

fn settings_slot(form: &Element) -> Result<Element> {
    form.closest(".studio-setting-actions")?
        .ok_or_else(|| "settings actions".into())
}

fn unpublished_changes(parent: &Element) {
    if let Ok(Some(status)) = parent.query_selector(".studio-article-release strong") {
        status.set_text_content(Some("已发布 · 有未发布修改"));
    }
}

pub(super) fn reset(form: &Element) {
    if let Ok(Some(button)) = form.query_selector(".studio-publish[data-release=done]")
        && let Some(label) = button.get_attribute("data-label")
    {
        let _ = paint(&button, "", &label);
        unpublished_changes(form);
        if let Ok(Some(message)) = form.query_selector("#studio-save-confirmation") {
            message.set_text_content(Some("上次保存"));
        }
    }
}
