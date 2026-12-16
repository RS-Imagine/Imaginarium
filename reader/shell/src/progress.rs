//! Update the desktop percentage only while its row has a rendered box.
//! Scroll events need only the offset; font and image loads can change the
//! document height without a window resize, so observe the document as well.
use std::{cell::Cell, rc::Rc};
use wasm_bindgen::{JsCast, closure::Closure};
use web_sys::{Document, ResizeObserver, Window};

pub(super) struct Progress {
    window: Window,
    scroll: Closure<dyn Fn()>,
    resize: Closure<dyn Fn()>,
    observer: Option<ResizeObserver>,
}

impl Progress {
    pub(super) fn attach(window: &Window, document: &Document) -> Option<Self> {
        let row = document.get_element_by_id("article-progress")?;
        let value = row.last_element_child()?;
        let root = document.document_element()?;
        let range = Rc::new(Cell::new(0));
        let update = {
            let range = range.clone();
            let previous = Cell::new(None);
            let w = window.clone();
            Rc::new(move || {
                let percent = if range.get() > 0 {
                    (w.scroll_y().unwrap_or_default() * 100. / f64::from(range.get()))
                        .round()
                        .clamp(0., 100.) as u8
                } else {
                    100
                };
                if previous.replace(Some(percent)) != Some(percent) {
                    value.set_text_content(Some(&format!("{percent}%")));
                }
            })
        };
        let paint = update.clone();
        let scroll = Closure::<dyn Fn()>::new(move || paint());
        let listener = scroll.as_ref().clone();
        let w = window.clone();
        let area = root.clone();
        let indicator = row.clone();
        let measure = move || {
            if indicator.client_width() == 0 {
                let _ = w.remove_event_listener_with_callback("scroll", listener.unchecked_ref());
                return;
            }
            range.set(area.scroll_height() - area.client_height());
            update();
            let _ = w.add_event_listener_with_callback("scroll", listener.unchecked_ref());
        };
        row.remove_attribute("hidden").ok()?;
        measure();
        let resize = Closure::<dyn Fn()>::new(measure);
        let observer = ResizeObserver::new(resize.as_ref().unchecked_ref()).ok();
        if let Some(observer) = &observer {
            observer.observe(&root);
            observer.observe(&row);
        }
        let _ = window.add_event_listener_with_callback("resize", resize.as_ref().unchecked_ref());
        Some(Self {
            window: window.clone(),
            scroll,
            resize,
            observer,
        })
    }
}

impl Drop for Progress {
    fn drop(&mut self) {
        if let Some(observer) = &self.observer {
            observer.disconnect();
        }
        for (event, handler) in [("scroll", &self.scroll), ("resize", &self.resize)] {
            let _ = self
                .window
                .remove_event_listener_with_callback(event, handler.as_ref().unchecked_ref());
        }
    }
}
