// Keep server pagination available until the browser can observe the footer.
use super::*;
use web_sys::{
    IntersectionObserver, IntersectionObserverEntry, IntersectionObserverInit, js_sys::Array,
};

impl Shell {
    pub(super) fn mount_stream(self: &Rc<Self>) {
        if let Some(observer) = self.stream.take() {
            observer.disconnect();
        }
        let Ok(Some(marker)) = self.document.query_selector(".short-continuation") else {
            return;
        };
        let weak = Rc::downgrade(self);
        let callback = Closure::<dyn FnMut(Array)>::new(move |entries: Array| {
            for entry in entries.iter() {
                let e: IntersectionObserverEntry = entry.unchecked_into();
                if e.is_intersecting()
                    && let Some(shell) = weak.upgrade()
                {
                    shell.append_notes(e.target());
                }
            }
        })
        .into_js_value();
        let options = IntersectionObserverInit::new();
        options.set_root_margin("400px 0px");
        let Ok(observer) =
            IntersectionObserver::new_with_options(callback.unchecked_ref(), &options)
        else {
            return;
        };
        if let Ok(Some(nav)) = marker.query_selector("nav") {
            nav.remove();
        }
        let Ok(Some(status)) = marker.query_selector("[role=status]") else {
            return;
        };
        let _ = status.remove_attribute("hidden");
        status.set_text_content(None);
        let _ = marker.remove_attribute("aria-busy");
        if marker.has_attribute("data-next") {
            observer.observe(&marker);
            self.stream.replace(Some(observer));
        } else {
            status.set_text_content(Some("就这些了。"));
        }
    }

    pub(super) fn append_notes(self: &Rc<Self>, marker: Element) {
        let Some(next) = marker.get_attribute("data-next") else {
            return;
        };
        if !marker.is_connected()
            || marker.has_attribute("aria-busy")
            || !next.starts_with("/shorts/")
        {
            return;
        }
        let Ok(Some(status)) = marker.query_selector("[role=status]") else {
            return;
        };
        let Ok(controller) = AbortController::new() else {
            return;
        };
        if let Some(o) = self.stream.take() {
            o.disconnect();
        }
        if let Some(view) = self.views.take(&next)
            && self.add_batch(&next, &view.page, &marker, false).is_ok()
        {
            self.mount_stream();
            return;
        }
        let _ = marker.set_attribute("aria-busy", "true");
        status.set_text_content(Some("正在加载…"));
        let shell = self.clone();
        spawn_local(async move {
            let result = shell.load(&next, controller, false).await;
            if !marker.is_connected() {
                return;
            }
            let _ = marker.remove_attribute("aria-busy");
            if result
                .and_then(|page| shell.add_batch(&next, &page, &marker, true))
                .is_ok()
            {
                shell.mount_stream();
            } else {
                status.set_inner_html(
                    "暂时没能加载。 <button class=\"reader-button\" type=\"button\">重试</button>",
                );
            }
        });
    }

    fn add_batch(&self, next: &str, page: &Document, marker: &Element, fresh: bool) -> Result<()> {
        if !marker.has_attribute("data-first-next") {
            marker.set_attribute("data-first-next", next)?;
        }
        let saved = page
            .clone_node_with_deep(true)?
            .unchecked_into::<Document>();
        let feed = required(self.document.query_selector(".shorts-stream .note-feed")?)?;
        let incoming = required(page.query_selector(".shorts-stream .note-feed")?)?;
        let footer = required(page.query_selector(".short-continuation")?)?;
        if incoming
            .query_selector("script,iframe,object,embed")?
            .is_some()
        {
            return Err(JsValue::UNDEFINED);
        }
        let groups = incoming.query_selector_all(".note-group")?;
        let mut beat = 0u8;
        for i in 0..groups.length() {
            let group: Element = required(groups.item(i))?.unchecked_into();
            let existing = self.document.get_element_by_id(&group.id());
            let cards = group.query_selector_all(".note-card")?;
            for j in 0..cards.length() {
                let card: Element = required(cards.item(j))?.unchecked_into();
                if self.document.get_element_by_id(&card.id()).is_some() {
                    card.remove();
                    continue;
                }
                card.set_attribute("data-appended", "")?;
                if fresh {
                    card.set_attribute("data-im-arrive", &beat.to_string())?;
                    beat = (beat + 1).min(4);
                }
                if let Some(day) = &existing {
                    day.append_child(&card)?;
                }
            }
            if existing.is_none() && group.query_selector(".note-card")?.is_some() {
                feed.append_child(&group)?;
            }
        }
        if let Some(url) = footer.get_attribute("data-next") {
            marker.set_attribute("data-next", &url)?;
        } else {
            marker.remove_attribute("data-next")?;
        }
        self.views.save(next.to_owned(), saved, -1.);
        Ok(())
    }
}

// Returning via the dock restores the full stream. Changing the filter starts
// at its first batch, retaining subsequent batches for instant scroll hits.
pub(super) fn reset(page: &Document) -> Result<()> {
    if let Some(marker) = page.query_selector(".short-continuation")?
        && let Some(next) = marker.get_attribute("data-first-next")
    {
        marker.set_attribute("data-next", &next)?;
        let nodes = page.query_selector_all(".note-card[data-appended]")?;
        for i in 0..nodes.length() {
            required(nodes.item(i))?.unchecked_ref::<Element>().remove();
        }
        let groups = page.query_selector_all(".note-group")?;
        for i in 0..groups.length() {
            let group: Element = required(groups.item(i))?.unchecked_into();
            if group.query_selector(".note-card")?.is_none() {
                group.remove();
            }
        }
    }
    Ok(())
}
