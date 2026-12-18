//! Reuse the desktop list as a mobile sheet. Native anchors and the inline
//! disclosure remain usable without this enhancement.
use super::{Document, Element, HtmlElement, JsCast, Rc, RefCell, Window, content_switch};
use wasm_bindgen::closure::Closure;
use web_sys::{
    IntersectionObserver, IntersectionObserverInit, NodeList, ScrollBehavior, ScrollToOptions,
};

pub(super) struct Outline {
    observer: IntersectionObserver,
    update: Closure<dyn FnMut()>,
    article: Rc<RefCell<Option<Article>>>,
}

struct Article {
    header: Element,
    actions: Element,
    headings: Vec<Element>,
    links: NodeList,
    current: Option<Element>,
}

impl Outline {
    pub(super) fn install(window: &Window) -> Option<Self> {
        let article = Rc::new(RefCell::new(None::<Article>));
        let mounted = article.clone();
        let update = Closure::<dyn FnMut()>::new(move || {
            if let Some(page) = mounted.borrow_mut().as_mut() {
                page.update();
            }
        });
        let options = IntersectionObserverInit::new();
        options.set_root_margin("-80px 0px 0px 0px");
        let callback = update.as_ref().unchecked_ref();
        let observer = IntersectionObserver::new_with_options(callback, &options).ok()?;
        // WebKit can deliver resize before the new layout has settled. Release
        // the top layer when the same outline becomes a persistent sidebar.
        if let Ok(Some(desktop)) = window.match_media("(min-width: 1100px)")
            && let Some(doc) = window.document()
        {
            let media = desktop.clone();
            let _ = content_switch::listen(&desktop, "change", move |_| {
                if media.matches()
                    && let Ok(Some(title)) = doc.query_selector("#article_outline:popover-open h2")
                {
                    close(&doc);
                    content_switch::focus(title.unchecked_ref());
                }
            });
        }
        // A long fling can skip an entire heading between two intersections.
        let _ = window.add_event_listener_with_callback("scrollend", callback);
        Some(Self {
            observer,
            update,
            article,
        })
    }

    pub(super) fn mount(&self, doc: &Document) {
        self.observer.disconnect();
        self.article.take();
        let Some(actions) = doc.get_element_by_id("reading_actions") else {
            return;
        };
        let Ok(Some(header)) = doc.query_selector(".article-headline") else {
            return;
        };
        let Ok(links) = doc.query_selector_all("#article_outline a[data-heading-level]") else {
            return;
        };
        let Ok(nodes) = doc.query_selector_all(".article-prose :is(h2,h3,h4,h5,h6)[id]") else {
            return;
        };
        let headings = (0..nodes.length())
            .filter_map(|i| nodes.item(i).map(JsCast::unchecked_into))
            .collect::<Vec<Element>>();
        if let Some(panel) = doc.get_element_by_id("article_outline") {
            let _ = panel
                .add_event_listener_with_callback("toggle", self.update.as_ref().unchecked_ref());
        }
        self.observer.observe(&header);
        for heading in &headings {
            self.observer.observe(heading);
        }
        self.article.replace(Some(Article {
            header,
            actions,
            headings,
            links,
            current: None,
        }));
    }
}

impl Article {
    fn update(&mut self) {
        // Only measure at section boundaries, not on scroll or animation frames.
        let crossed = |el: &Element| el.get_bounding_client_rect().bottom() <= 80.;
        let show = crossed(&self.header);
        let index = self.headings.partition_point(crossed);
        let current = index
            .checked_sub(1)
            .and_then(|i| self.links.item(i as u32))
            .map(JsCast::unchecked_into::<Element>);
        if show == self.actions.has_attribute("data-hidden") {
            let _ = self.actions.toggle_attribute("data-hidden");
        }
        if self.current != current {
            if let Some(old) = self.current.take() {
                let _ = old.remove_attribute("aria-current");
            }
            if let Some(link) = &current {
                let _ = link.set_attribute("aria-current", "location");
            }
            self.current = current;
        }
        // Only move the list's own scrollport; never scroll the article here.
        if let Some(link) = &self.current
            && let Some(list) = link.parent_element().and_then(|li| li.parent_element())
            && list.client_height() > 0
        {
            let bounds = list.get_bounding_client_rect();
            let item = link.get_bounding_client_rect();
            if item.top() < bounds.top() || item.bottom() > bounds.bottom() {
                list.set_scroll_top(list.scroll_top() + (item.top() - bounds.top()) as i32);
            }
        }
    }
}

pub(super) fn close(doc: &Document) {
    if let Some(panel) = doc.get_element_by_id("article_outline")
        && panel.matches(":popover-open").unwrap_or(false)
    {
        let _ = panel.unchecked_ref::<HtmlElement>().hide_popover();
    }
}

pub(super) fn to_top(window: &Window, doc: &Document) {
    if let Some(main) = doc.get_element_by_id("main") {
        content_switch::focus(main.unchecked_ref());
    }
    let options = ScrollToOptions::new();
    options.set_top(0.);
    if let Ok(Some(motion)) = window.match_media("(prefers-reduced-motion: no-preference)")
        && motion.matches()
    {
        options.set_behavior(ScrollBehavior::Smooth);
    }
    window.scroll_to_with_scroll_to_options(&options);
}
