//! The same calendar sits in the desktop rail and the narrow-screen sheet.
//! Date links work without Wasm. The shell changes only the grid on month steps.
use crate::{
    notes::{
        CalendarIndex, calendar_url, day_label, day_link, days_in, month_label, month_start,
        offset_month,
    },
    ui::{Glyph, OutlineIcon, SiteContext},
};
use chrono::{Datelike, NaiveDate};
use dioxus::prelude::*;
use std::fmt::Write;

#[component]
pub(crate) fn CalendarPanel(
    today: NaiveDate,
    month: NaiveDate,
    dates: CalendarIndex,
    base: String,
    query: String,
    partial: bool,
) -> Element {
    let mut index = String::new();
    for (date, (count, page)) in &dates {
        write!(index, "{date}:{count}:{page} ").unwrap();
    }
    let first = month_start(dates.keys().next().copied().unwrap_or(today).min(today));
    let step = |delta, label: &str, glyph: &str| {
        let href = offset_month(month, delta)
            .filter(|m| (first..=month_start(today)).contains(m))
            .map(|m| calendar_url(m, false) + &query);
        rsx! {
            a { class: "tap-link month-step", "data-month-step": "{delta}",
                aria_label: "{label}", aria_disabled: href.is_none().to_string(), href,
                "{glyph}"
            }
        }
    };
    rsx! {
        a { class: "tap-link narrow-calendar calendar-fallback", href: "#shorts-calendar-drawer",
            aria_label: "按日历浏览", title: "按日历浏览", OutlineIcon { icon: Glyph::Calendar }
        }
        button {
            class: "tap-link narrow-calendar calendar-trigger", r#type: "button",
            "popovertarget": "shorts-calendar-drawer", aria_label: "短记日历", title: "短记日历",
            OutlineIcon { icon: Glyph::Calendar }
        }
        div { class: "reader-context reader-stack shorts-context",
            SiteContext { about_link: true }
            section {
                class: "panel glass-surface calendar-panel calendar-drawer glass-floating glass-glint-track",
                id: "shorts-calendar-drawer", "popover": "auto", aria_labelledby: "shorts-calendar-title",
                "data-calendar-index": "{index}", "data-calendar-month": "{month}",
                "data-calendar-base": "{base}", "data-calendar-query": "{query}",
                "data-calendar-today": "{today}", "data-calendar-first": "{first}",
                div { class: "panel-heading",
                    h2 { class: "calendar-title", id: "shorts-calendar-title",
                        OutlineIcon { icon: Glyph::Calendar }
                        "短记日历"
                    }
                    nav { class: "calendar-nav", aria_label: "月份导航",
                        span { class: "calendar-month", aria_live: "polite", {month_label(month)} }
                        {step(-1, "上一个月", "‹")}
                        {step(1, "下一个月", "›")}
                    }
                    button { class: "tap-link calendar-close", r#type: "button",
                        "popovertarget": "shorts-calendar-drawer", "popovertargetaction": "hide",
                        aria_label: "关闭日历", "×"
                    }
                }
                div { class: "calendar-grid calendar-week", aria_hidden: "true",
                    for day in ["一", "二", "三", "四", "五", "六", "日"] {
                        span { class: "weekday", "{day}" }
                    }
                }
                div { class: "calendar-grid calendar-days", role: "group", aria_label: "按日期查找短记",
                    for _ in 0..month.weekday().num_days_from_monday() {
                        span { aria_hidden: "true" }
                    }
                    for day in days_in(month) {
                        if let Some(&(count, page)) = dates.get(&day).filter(|_| day <= today) {
                            a {
                                class: "tap-link calendar-day", href: day_link(&base, day, page),
                                "data-calendar-date": "{day}", "data-level": "{count.min(4)}",
                                aria_current: (day == today).then_some("date"),
                                aria_label: day_label(day, count), "{day.day()}"
                            }
                        } else {
                            span { class: "calendar-day", "data-calendar-date": "{day}",
                                aria_current: (day == today).then_some("date"), "{day.day()}"
                            }
                        }
                    }
                }
                if partial {
                    p { class: "timeline-intro", "日历仅标记已载入索引的短记。" }
                }
            }
        }
    }
}
