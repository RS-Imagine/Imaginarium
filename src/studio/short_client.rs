//! One list, one editor. Responsive ordering is CSS-only so a resize never
//! detaches the textarea, changes its undo history or duplicates a form token.
use super::*;

impl Shell {
    pub(super) fn short_list(&self) -> Option<Element> {
        self.doc.get_element_by_id("studio-short-list")
    }

    pub(super) fn short_composer(&self) -> Option<Element> {
        self.doc.get_element_by_id("studio-short-composer")
    }

    pub(super) fn mark_short(&self, pane: &Element) -> Result<Option<Element>> {
        let current = pane.get_attribute("data-current");
        if let Some(el) = self
            .doc
            .query_selector(".studio-short-body[aria-current]")?
        {
            el.remove_attribute("aria-current")?;
        }
        let Some(id) =
            current.filter(|id| !id.is_empty() && id.bytes().all(|c| c.is_ascii_hexdigit()))
        else {
            return Ok(None);
        };
        let selected = self
            .doc
            .query_selector(&format!(".studio-short-body[data-short='{id}']"))?;
        if let Some(el) = &selected {
            el.set_attribute("aria-current", "true")?;
        }
        Ok(selected)
    }

    // Filters and page turns are list-only, even when the selected card no
    // longer matches. Keep the return context of the live form up to date.
    pub(super) fn update_short_list(&self, incoming: &Element, refresh: bool) -> Result<()> {
        let pane = self.short_composer().ok_or("composer")?;
        let list = self.short_list().ok_or("list")?;
        let fresh = incoming
            .query_selector("#studio-short-list")?
            .ok_or("list")?;
        let href = fresh.get_attribute("data-list").ok_or("list")?;
        let query = self.target(&href).ok_or("list")?.search();
        let scroll = list
            .query_selector(".studio-draft-list")?
            .map(|el| el.scroll_top());
        if self.update_filter(incoming)? {
            list.set_attribute("data-list", &href)?;
        } else {
            // First save into an empty collection creates the search controls.
            list.replace_with_with_node_1(&fresh)?;
        }
        for (selector, attr) in [
            ("form[action]", "action"),
            ("a[href^='/studio/shorts']", "href"),
        ] {
            let links = pane.query_selector_all(selector)?;
            for index in 0..links.length() {
                if let Some(link) = links
                    .item(index)
                    .and_then(|el| el.dyn_into::<Element>().ok())
                    && let Some(url) = link.get_attribute(attr).and_then(|s| self.target(&s))
                    && url.pathname().starts_with("/studio/shorts")
                {
                    link.set_attribute(attr, &format!("{}{query}", url.pathname()))?;
                }
            }
        }
        self.mark_short(&pane)?;
        if refresh
            && let Some(scroll) = scroll
            && let Some(results) = self
                .doc
                .query_selector("#studio-short-list .studio-draft-list")?
        {
            results.set_scroll_top(scroll);
        }
        Ok(())
    }

    pub(super) fn refresh_short_list(self: &Rc<Self>) {
        if let Some(url) = self
            .short_list()
            .and_then(|list| list.get_attribute("data-list"))
            .and_then(|href| self.target(&href))
        {
            self.load(
                url,
                None,
                Load {
                    search: true,
                    refresh: true,
                    ..Load::default()
                },
            );
        }
    }

    pub(super) fn switch_short(
        &self,
        incoming: &Element,
        pane: Element,
        path: &str,
        close: bool,
    ) -> Result<()> {
        let return_to = if close { self.mark_short(&pane)? } else { None };
        let id = path.split('/').nth(3).ok_or("note")?;
        if incoming
            .query_selector(".studio-short-editor, .studio-publication-panel")?
            .is_none()
        {
            return Err("note".into());
        }
        pane.set_text_content(None);
        while let Some(child) = incoming.first_child() {
            pane.append_child(&child)?;
        }
        pane.set_attribute("data-current", id)?;
        pane.toggle_attribute_with_force("data-open", !close)?;
        self.mark_short(&pane)?;
        self.mounted();

        if close {
            if let Some(target) = return_to.or(self
                .doc
                .query_selector("#studio-short-list a[href^='/studio/shorts/new']")?)
            {
                target.unchecked_ref::<HtmlElement>().focus()?;
            }
        } else if let Some(target) = pane.query_selector("#draft-markdown, .studio-back-icon")? {
            let options = web_sys::FocusOptions::new();
            options.set_prevent_scroll(true);
            target
                .unchecked_ref::<HtmlElement>()
                .focus_with_options(&options)?;
            let rect = pane.get_bounding_client_rect();
            if rect.top() < 0. || rect.top() > 80. {
                pane.scroll_into_view();
            }
        }
        Ok(())
    }
}
