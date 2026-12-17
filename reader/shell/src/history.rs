//! Dock views share "/" but a reader opening an article must be able to
//! return to the actual filtered/paged view. Store positions, never contents.
use super::*;

pub(super) enum Visit {
    Follow,
    SearchResult(u32),
    Traverse(Entry, Option<Rc<Search>>),
}

pub(super) struct Entry {
    route: String,
    linked: bool,
    scroll: Option<i32>,
    search: u32,
}

impl Entry {
    fn encode(&self) -> JsValue {
        JsValue::from_str(&format!(
            "reader:1:{}:{}:{}:{}",
            self.linked as u8,
            self.scroll.unwrap_or(-1),
            self.search,
            self.route
        ))
    }

    fn current(shell: &Shell) -> Option<Self> {
        let state = shell.history.state().ok()?.as_string()?;
        let mut parts = state.strip_prefix("reader:1:")?.splitn(4, ':');
        let linked = parts.next()? == "1";
        let y: i32 = parts.next()?.parse().ok()?;
        let search = parts.next()?.parse().ok()?;
        let route = parts.next()?;
        // Don't fetch an untrusted history URL or use it for native fallback.
        let url = Url::new_with_base(route, &shell.window.location().href().ok()?).ok()?;
        let visible = address(&shell.window).ok()?;
        if url.origin() != shell.window.location().origin().ok()?
            || url.pathname() + &url.search() != route
            || !reader_path(&url.pathname())
            || !(route == visible || visible == "/" && shell_view(route))
        {
            return None;
        }
        Some(Self {
            route: route.to_owned(),
            linked,
            scroll: (y >= 0).then_some(y),
            search,
        })
    }
}

impl Shell {
    pub(super) fn has_source(&self) -> bool {
        Entry::current(self).is_some_and(|e| e.linked && e.route == *self.current.borrow())
    }

    pub(super) fn replacement(&self, next: &str) -> JsValue {
        if *self.current.borrow() == next {
            return self.history.state().unwrap_or(JsValue::NULL);
        }
        if Entry::current(self).is_none() {
            return JsValue::NULL;
        }
        // A Dock switch still replaces its slot, but Back/Forward can now
        // revisit that slot. Record the actual view hidden behind "/".
        Entry {
            route: next.to_owned(),
            linked: false,
            scroll: None,
            search: 0,
        }
        .encode()
    }

    pub(super) fn record(&self, next: &str, hash: &str, visit: &Visit) -> Result<()> {
        let current = self.current.borrow();
        let path = next.split('?').next().unwrap_or_default();
        let url = format!("{next}{hash}");
        if let Visit::Traverse(entry, _) = visit {
            // Traversal already changed the address. Only canonicalize a
            // republished article whose old address now resolves to an alias.
            if entry.route != next {
                self.history.replace_state_with_url(
                    &Entry {
                        route: next.to_owned(),
                        linked: entry.linked,
                        scroll: entry.scroll,
                        search: entry.search,
                    }
                    .encode(),
                    "",
                    Some(&url),
                )?;
            }
        } else if article_detail(path) && *current != next {
            let source = Entry {
                route: current.clone(),
                linked: self.has_source(),
                scroll: Some(self.window.scroll_y()?.max(0.) as i32),
                search: match visit {
                    Visit::SearchResult(token) => *token,
                    _ => 0,
                },
            };
            let detail = Entry {
                route: next.to_owned(),
                linked: true,
                scroll: None,
                search: 0,
            };
            self.history.replace_state(&source.encode(), "")?;
            self.history
                .push_state_with_url(&detail.encode(), "", Some(&url))?;
        } else {
            self.replace_address(next, hash)?;
        }
        Ok(())
    }

    pub(super) fn traverse(self: &Rc<Self>, search: Option<&Rc<Search>>, initial: bool) {
        self.cancel();
        let Some(entry) = Entry::current(self) else {
            return;
        };
        if initial && entry.route == *self.current.borrow() {
            return;
        }
        let hash = self.window.location().hash().unwrap_or_default();
        self.read(
            entry.route.clone(),
            hash,
            Vec::new(),
            Visit::Traverse(entry, search.cloned()),
        );
    }

    pub(super) fn restore(&self, visit: &Visit, hash: &str) {
        if let Visit::Traverse(entry, search) = visit {
            if let Some(y) = entry.scroll {
                self.window.scroll_to_with_x_and_y(0., y.into());
            } else {
                self.position(hash);
            }
            if let Some(pane) = search {
                pane.restore(entry.search);
            }
        } else {
            self.position(hash);
        }
    }
}
