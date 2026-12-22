//! Website-specific chrome: site assets, brand identity, reading fonts and Beijing times.
use crate::{site::ReadingFont, time::beijing_time};
use dioxus::prelude::*;

// Both documents reference the same published variants. The reader alone
// owns the installable app manifest and its public start URL.
pub(crate) fn site_icon_links(id: &str, swap: bool) -> Element {
    rsx! {
        link { rel: "icon", r#type: "image/png", sizes: "32x32", href: "/site-icon/32.png?v={id}" }
        if !swap {
            link { rel: "apple-touch-icon", sizes: "180x180", href: "/site-icon/180.png?v={id}" }
        }
    }
}

pub(crate) fn reading_font_link(font: ReadingFont) -> Element {
    let href = format!("{}/reading-{}.css", env!("READER_ASSET_BASE"), font.key());
    rsx! { link { rel: "stylesheet", href } }
}

pub(crate) fn brand_mark(class: &str, icon: Option<&str>, title: &str) -> Element {
    let initial = title.chars().next().unwrap_or('I');
    rsx! {
        span { class, aria_hidden: "true",
            if let Some(id) = icon {
                img { src: "/site-icon/180.png?v={id}", alt: "" }
            } else {
                "{initial}"
            }
        }
    }
}

#[component]
pub(crate) fn SavedTime(at: i64, #[props(default)] precise: bool) -> Element {
    let Some(time) = beijing_time(at) else {
        return rsx! { span { "时间未知" } };
    };
    let datetime = time.to_rfc3339();
    let display = time
        .format(if precise {
            "%Y-%m-%d %H:%M:%S"
        } else {
            "%Y-%m-%d %H:%M"
        })
        .to_string();
    rsx! { time { datetime: "{datetime}", title: "北京时间", "{display}" } }
}
