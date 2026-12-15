//! Only a visible split article has two independent vertical scroll ranges.
use super::*;
use web_sys::ResizeObserver;

struct Pair {
    panes: [Element; 2],
    echo: Cell<Option<(usize, i32)>>,
    ranges: Cell<[i32; 2]>,
}

impl Pair {
    fn align(&self, mut from: usize) {
        let ranges = self.panes.each_ref().map(|pane| {
            let height = pane.client_height();
            if height == 0 {
                0
            } else {
                pane.scroll_height() - height
            }
        });
        // Late image loads, wrapping and scroll anchoring can move the preview
        // before ResizeObserver fires. Never mistake a layout shift for a gesture.
        if self.ranges.replace(ranges) != ranges {
            from = 0;
        }
        if ranges.iter().any(|&range| range <= 0) {
            return;
        }
        let [source, target] = [&self.panes[from], &self.panes[1 - from]];
        let (distance, other) = (ranges[from], ranges[1 - from]);
        let progress = f64::from(source.scroll_top().clamp(0, distance)) / f64::from(distance);
        let top = (progress * f64::from(other)).round() as i32;
        if target.scroll_top() != top {
            target.set_scroll_top(top);
            // The browser dispatches scroll later. Ignore only the position we
            // actually wrote, not a new gesture that arrived in the meantime.
            self.echo.set(Some((1 - from, target.scroll_top())));
        }
    }
}

pub(super) struct SplitScroll {
    pair: Rc<Pair>,
    scroll: Closure<dyn FnMut(Event)>,
    observer: Option<ResizeObserver>,
    _resize: Closure<dyn FnMut()>,
}

impl SplitScroll {
    pub(super) fn attach(doc: &Document) -> Option<Self> {
        let pair = Rc::new(Pair {
            panes: [
                doc.get_element_by_id("draft-markdown")?,
                doc.get_element_by_id("studio-live-page")?,
            ],
            echo: Cell::new(None),
            ranges: Cell::new([0; 2]),
        });
        let p = pair.clone();
        let scroll = Closure::<dyn FnMut(Event)>::new(move |event: Event| {
            let Some(el) = node(&event) else { return };
            let from = usize::from(el == p.panes[1]);
            if p.echo.get() == Some((from, el.scroll_top())) {
                p.echo.set(None);
            } else {
                p.align(from);
            }
        });
        let p = pair.clone();
        let resize = Closure::<dyn FnMut()>::new(move || p.align(0));
        let observer = ResizeObserver::new(resize.as_ref().unchecked_ref()).ok();
        let split = Self {
            pair,
            scroll,
            observer,
            _resize: resize,
        };
        for pane in &split.pair.panes {
            pane.add_event_listener_with_callback("scroll", split.scroll.as_ref().unchecked_ref())
                .ok()?;
            if let Some(observer) = &split.observer {
                observer.observe(pane);
            }
        }
        Some(split)
    }

    pub(super) fn repaint(&self, output: &Element) {
        if let Some(observer) = &self.observer {
            // Re-arm for the next layout even when only source length changed
            // (e.g. blank lines). Also catches late image loads and font changes.
            self.pair.ranges.set([0; 2]);
            observer.unobserve(output);
            observer.observe(output);
        } else {
            self.pair.align(0);
        }
    }
}

impl Drop for SplitScroll {
    fn drop(&mut self) {
        if let Some(observer) = &self.observer {
            observer.disconnect();
        }
        for pane in &self.pair.panes {
            let _ = pane.remove_event_listener_with_callback(
                "scroll",
                self.scroll.as_ref().unchecked_ref(),
            );
        }
    }
}
