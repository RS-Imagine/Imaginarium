use dioxus::prelude::*;

#[derive(Clone, Copy, PartialEq)]
pub enum Glyph {
    Home,
    Sun,
    Moon,
    System,
    Search,
    Clear,
    Contents,
    ToTop,
    Article,
    Notes,
    About,
    Calendar,
    Rss,
    Image,
    Settings,
    Read,
    LogOut,
}

#[component]
pub fn OutlineIcon(icon: Glyph) -> Element {
    rsx! {
        svg {
            class: "ui-icon", view_box: "0 0 24 24", fill: "none", stroke: "currentColor",
            stroke_width: "1.75", stroke_linecap: "round", stroke_linejoin: "round",
            "aria-hidden": "true",
            match icon {
                Glyph::Home => rsx! {
                    rect { x: "3.5", y: "3.5", width: "6.5", height: "6.5", rx: "1.5" }
                    rect { x: "14", y: "3.5", width: "6.5", height: "6.5", rx: "1.5" }
                    rect { x: "3.5", y: "14", width: "6.5", height: "6.5", rx: "1.5" }
                    rect { x: "14", y: "14", width: "6.5", height: "6.5", rx: "1.5" }
                },
                Glyph::Sun => rsx! {
                    circle { cx: "12", cy: "12", r: "4.25" }
                    path { d: "M12 2v2m0 16v2M2 12h2m16 0h2M5 5l1.5 1.5m11 11L19 19M5 19l1.5-1.5m11-11L19 5" }
                },
                Glyph::Moon => rsx! {
                    path { d: "M20.5 14.3A9 9 0 0 1 9.7 3.5a9 9 0 1 0 10.8 10.8Z" }
                },
                Glyph::System => rsx! {
                    rect { x: "2.5", y: "4.5", width: "19", height: "13", rx: "2.5" }
                    path { d: "M12 17.5V21m-4 0h8" }
                },
                Glyph::Search => rsx! {
                    circle { cx: "10.5", cy: "10.5", r: "6.75" }
                    path { d: "M15.5 15.5 21 21" }
                },
                Glyph::Clear => rsx! {
                    circle { cx: "12", cy: "12", r: "9" }
                    path { d: "m9 9 6 6m0-6-6 6" }
                },
                Glyph::Contents => rsx! {
                    path { d: "M9 5.5h11M9 12h11M9 18.5h11" }
                    path { d: "M4 5.5h.1M4 12h.1M4 18.5h.1", stroke_width: "3" }
                },
                Glyph::ToTop => rsx! {
                    path { d: "M5 4h14M6 14l6-6 6 6M12 8v12" }
                },
                Glyph::Article => rsx! {
                    path { d: "M7 3.5h7l4 4V19a1.5 1.5 0 0 1-1.5 1.5h-10A1.5 1.5 0 0 1 5 19V5a1.5 1.5 0 0 1 2-1.5Z" }
                    path { d: "M13.5 3.5V8H18M8 12h7M8 16h5" }
                },
                Glyph::Notes => rsx! {
                    path { d: "M6 4.5h12A2.5 2.5 0 0 1 20.5 7v8a2.5 2.5 0 0 1-2.5 2.5h-6l-4.5 3v-3H6A2.5 2.5 0 0 1 3.5 15V7A2.5 2.5 0 0 1 6 4.5Z" }
                    path { d: "M7.5 9h9m-9 4h6" }
                },
                Glyph::About => rsx! {
                    circle { cx: "12", cy: "8", r: "3.5" }
                    path { d: "M5.5 20v-1a4.5 4.5 0 0 1 4.5-4.5h4a4.5 4.5 0 0 1 4.5 4.5v1" }
                },
                Glyph::Calendar => rsx! {
                    rect { x: "3.5", y: "5.5", width: "17", height: "15", rx: "2" }
                    path { d: "M8 3.5v4m8-4v4m-12.5 3h17m-13 5h2m4 0h2" }
                },
                Glyph::Rss => rsx! {
                    circle { cx: "5.5", cy: "18.5", r: "1.5", fill: "currentColor", stroke: "none" }
                    path { d: "M4.5 11A8.5 8.5 0 0 1 13 19.5M4.5 4.5a15 15 0 0 1 15 15" }
                },
                Glyph::Settings => rsx! {
                    path { d: "M3 7h3m5 0h10M3 17h10m5 0h3" }
                    circle { cx: "8.5", cy: "7", r: "2.5" }
                    circle { cx: "15.5", cy: "17", r: "2.5" }
                },
                Glyph::Read => rsx! {
                    path { d: "M12 6C9 4 6 4 2.5 5v14c3.5-1 6.5-1 9.5 1 3-2 6-2 9.5-1V5c-3.5-1-6.5-1-9.5 1v14" }
                },
                Glyph::LogOut => rsx! {
                    path { d: "M10 4H5a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h5M9 12h12m-4-4 4 4-4 4" }
                },
                Glyph::Image => rsx! {
                    rect { x: "3.5", y: "3.5", width: "17", height: "17", rx: "3" }
                    circle { cx: "8.25", cy: "8.5", r: "1.25" }
                    path { d: "m4 16 5-4 3 3 3-3 5 5" }
                },
            }
        }
    }
}
