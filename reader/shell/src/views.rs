// Public views are single-use DOM snapshots. No history/storage serialization.
// Keep the fetch time across restores so frequent navigation cannot prolong stale data.
use super::*;
use std::{cell::Cell, collections::VecDeque};
use web_sys::js_sys::Date;

const TTL: f64 = 60_000.;
pub(super) struct View {
    route: String,
    pub page: Document,
    pub y: f64,
    pub fetched: f64,
}
pub(super) struct Views {
    pub current: Cell<f64>,
    entries: RefCell<VecDeque<View>>,
    changes: Option<web_sys::BroadcastChannel>,
}
impl Views {
    pub fn new() -> Self {
        Self {
            current: Cell::new(Date::now()),
            entries: RefCell::default(),
            changes: web_sys::BroadcastChannel::new("imaginarium-public").ok(),
        }
    }
    pub fn clear(&self) {
        self.entries.borrow_mut().clear();
        self.current.set(0.);
    }
    pub fn fresh(&self) -> bool {
        Date::now() - self.current.get() < TTL
    }
    pub fn take(&self, route: &str) -> Option<View> {
        let mut entries = self.entries.borrow_mut();
        entries.retain(|v| Date::now() - v.fetched < TTL);
        let i = entries.iter().position(|v| v.route == route)?;
        entries.remove(i)
    }
    pub fn save(&self, route: String, page: Document, y: f64) {
        let mut entries = self.entries.borrow_mut();
        entries.retain(|v| v.route != route && Date::now() - v.fetched < TTL);
        if entries.len() >= 8 {
            entries.pop_front();
        }
        entries.push_back(View {
            route,
            page,
            y,
            fetched: self.current.get(),
        });
    }
    pub fn last_notes(&self) -> Option<String> {
        self.entries
            .borrow()
            .iter()
            .rev()
            .find(|v| v.route.starts_with("/shorts/") && v.y >= 0. && Date::now() - v.fetched < TTL)
            .map(|v| v.route.clone())
    }
}

impl Shell {
    pub(super) fn watch_changes(self: &Rc<Self>) -> Result<()> {
        if let Some(channel) = &self.views.changes {
            let weak = Rc::downgrade(self);
            listen(channel, "message", move |_| {
                if let Some(shell) = weak.upgrade() {
                    shell.views.clear()
                }
            })?;
        }
        Ok(())
    }
    pub(super) fn remember(&self) -> Result<()> {
        let route = self.current.borrow().clone();
        if !self.views.fresh() || route.starts_with("/search/") {
            return Ok(());
        }
        // Clone only the public view and metadata consumed by commit, excluding
        // transient dialogs, search results and script nodes in the shell.
        let page=DomParser::new()?.parse_from_string("<!doctype html><body class=reader-site><div id=view-status></div><header class=masthead></header><nav class=primary-nav></nav>",SupportedType::TextHtml)?;
        page.set_title(&self.document.title());
        for (selector, parent) in [
            (
                "head meta[name=description],head meta[property^='og:'],head meta[name^='twitter:'],head link[rel=canonical],head link[rel=icon]",
                "head",
            ),
            (".masthead .sidebar-intro", ".masthead"),
            (".primary-nav .list-marker", ".primary-nav"),
            ("main#main", "body"),
        ] {
            let target = required(page.query_selector(parent)?)?;
            let nodes = self.document.query_selector_all(selector)?;
            for i in 0..nodes.length() {
                target.append_child(&required(nodes.item(i))?.clone_node_with_deep(true)?)?;
            }
        }
        // Leave pagination markers in the snapshot, but never replay an old arrival.
        let arrived = page.query_selector_all("[data-im-arrive]")?;
        for i in 0..arrived.length() {
            required(arrived.item(i))?
                .unchecked_ref::<Element>()
                .remove_attribute("data-im-arrive")?;
        }
        self.views.save(route, page, self.window.scroll_y()?);
        Ok(())
    }
}
