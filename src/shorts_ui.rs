//! Shared mobile drawer and desktop calendar for published short notes.
use crate::{
    notes::{calendar_url, offset_month},
    ui::{Glyph, OutlineIcon},
};
use chrono::{Datelike, NaiveDate};
use dioxus::prelude::*;

#[component]
pub(crate) fn CalendarLauncher(
    month: NaiveDate,
    first_month: NaiveDate,
    last_month: NaiveDate,
    dates: std::collections::BTreeSet<NaiveDate>,
    #[props(default)] query: String,
    #[props(default)] partial: bool,
) -> Element {
    rsx! {
        a { class: "tap-link narrow-calendar calendar-fallback", href: calendar_url(month, false) + &query,
            aria_label: "按日历浏览", title: "按日历浏览",
            OutlineIcon { icon: Glyph::Calendar }
        }
        button {
            class: "tap-link narrow-calendar calendar-trigger", r#type: "button",
            "popovertarget": "shorts-calendar-drawer", aria_label: "打开短记日历", title: "短记日历",
            OutlineIcon { icon: Glyph::Calendar }
        }
        section {
            class: "panel glass-surface calendar-panel calendar-drawer glass-floating", id: "shorts-calendar-drawer",
            "popover": "auto", role: "dialog", aria_labelledby: "shorts-calendar-drawer-title",
            div { class: "panel-heading",
                h2 { class: "calendar-title", id: "shorts-calendar-drawer-title",
                    OutlineIcon { icon: Glyph::Calendar }
                    "短记日历"
                }
                button {
                    class: "tap-link calendar-close", r#type: "button", autofocus: true,
                    "popovertarget": "shorts-calendar-drawer", "popovertargetaction": "hide", "关闭"
                }
            }
            CalendarMonthNav { month, first_month, last_month, link_to_month: true, query: query.clone() }
            CalendarGrid { month, selected: None, dates, query: query.clone() }
            if partial { p { class: "timeline-intro", "日历只标记本页的短记。其他页也可能有同月的短记。" } }
        }
    }
}

pub(crate) fn calendar_heading(date: NaiveDate, daily: bool) -> String {
    date.format(if daily {
        "%Y 年 %-m 月 %-d 日"
    } else {
        "%Y 年 %-m 月"
    })
    .to_string()
}

#[component]
pub(crate) fn CalendarMonthNav(
    month: NaiveDate,
    first_month: NaiveDate,
    last_month: NaiveDate,
    link_to_month: bool,
    #[props(default)] query: String,
) -> Element {
    let previous = offset_month(month, -1).filter(|d| *d >= first_month);
    let next = offset_month(month, 1).filter(|d| *d <= last_month);
    let month_label = month.format("%Y 年 %-m 月").to_string();
    rsx! {
        nav { class: "calendar-nav", aria_label: "月份导航",
            if let Some(previous) = previous {
                a { class: "tap-link month-step", href: calendar_url(previous, false) + &query, aria_label: "上个月", "‹" }
            } else {
                span { class: "month-step inactive-month", aria_hidden: "true", "‹" }
            }
            if link_to_month {
                a { class: "tap-link", href: calendar_url(month, false) + &query, "{month_label}" }
            } else {
                strong { "{month_label}" }
            }
            if let Some(next) = next {
                a { class: "tap-link month-step", href: calendar_url(next, false) + &query, aria_label: "下个月", "›" }
            } else {
                span { class: "month-step inactive-month", aria_hidden: "true", "›" }
            }
        }
    }
}

#[component]
pub(crate) fn CalendarGrid(
    month: NaiveDate,
    selected: Option<NaiveDate>,
    dates: std::collections::BTreeSet<NaiveDate>,
    #[props(default)] query: String,
) -> Element {
    let days = offset_month(month, 1)
        .expect("site dates support the next month")
        .signed_duration_since(month)
        .num_days();
    rsx! {
        div { class: "calendar-grid", role: "group", aria_label: "当月日期",
            for day in ["一", "二", "三", "四", "五", "六", "日"] {
                span { class: "weekday", "{day}" }
            }
            for _ in 0..month.weekday().num_days_from_monday() {
                span { aria_hidden: "true" }
            }
            for day in 1..=days {
                {
                    let cell = month.with_day(day as u32).expect("valid calendar cell");
                    let iso = cell.format("%Y-%m-%d").to_string();
                    if dates.contains(&cell) {
                        rsx! {
                            a {
                                class: "tap-link calendar-day", href: calendar_url(cell, true) + &query,
                                "data-calendar-date": "{iso}",
                                aria_current: (selected == Some(cell)).then_some("date"),
                                aria_label: cell.format("%Y 年 %-m 月 %-d 日的短记").to_string(),
                                "{day}"
                            }
                        }
                    } else {
                        rsx! { span { class: "calendar-day", "data-calendar-date": "{iso}", "{day}" } }
                    }
                }
            }
        }
    }
}

pub(crate) fn note_day(day: NaiveDate) -> Element {
    rsx! {
        h2 { class: "note-day",
            time { datetime: day.format("%Y-%m-%d").to_string(),
                {day.format("%Y 年 %-m 月 %-d 日").to_string()}
            }
        }
    }
}
