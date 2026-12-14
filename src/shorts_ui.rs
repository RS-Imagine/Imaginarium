use crate::{
    markdown,
    notes::{
        PublishedShort, SHORTS_INTRO, SHORTS_URL, calendar_bounds, calendar_url, month_start,
        offset_month, permalink,
    },
    ui::{Byline, Glyph, OutlineIcon, PageHeading},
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

#[component]
pub fn ShortsPage(notes: Vec<PublishedShort>) -> Element {
    let latest_month = notes.first().map(|note| month_start(note.date.date()));
    let bounds = calendar_bounds(&notes);
    let dates = calendar_dates(&notes);
    rsx! {
        div { class: "reader-columns",
            section { class: "panel glass-surface shorts-stream glass-frosted", aria_labelledby: "shorts-timeline",
                header { class: "timeline-heading",
                    div { class: "panel-heading",
                        h1 { id: "shorts-timeline", "短记" }
                        div { class: "timeline-actions",
                            span { class: "item-count", "共 {notes.len()} 条" }
                            if let Some((month, (first_month, last_month))) = latest_month.zip(bounds) {
                                CalendarLauncher { month, first_month, last_month, dates: dates.clone() }
                            }
                        }
                    }
                    p { class: "timeline-intro", "{SHORTS_INTRO}" }
                }
                ShortFeed { notes }
            }
            aside { class: "panel glass-surface reader-context calendar-panel shorts-calendar-preview glass-frosted",
                div { class: "panel-heading",
                    h2 { class: "calendar-title",
                        OutlineIcon { icon: Glyph::Calendar }
                        "短记日历"
                    }
                    if let Some(month) = latest_month {
                        a { class: "tap-link calendar-month-link", href: calendar_url(month, false),
                            aria_label: format!("按日历浏览 {} 年 {} 月", month.year(), month.month()),
                            {month.format("%Y 年 %-m 月").to_string()}
                        }
                    }
                }
                if let Some(month) = latest_month {
                    CalendarGrid { month, selected: None, dates }
                } else {
                    p { class: "empty-notes", "还没有短记。" }
                }
            }
        }
    }
}

#[component]
pub fn CalendarPage(
    date: NaiveDate,
    daily: bool,
    notes: Vec<PublishedShort>,
    first_month: NaiveDate,
    last_month: NaiveDate,
) -> Element {
    let month = month_start(date);
    let heading = calendar_heading(date, daily);
    let dates = calendar_dates(&notes);
    let displayed = notes
        .into_iter()
        .filter(|note| !daily || note.date.date() == date)
        .collect::<Vec<_>>();
    let empty_message = if daily {
        "当天没有短记。"
    } else {
        "本月没有短记。"
    };

    rsx! {
        PageHeading { title: heading, summary: "短记日历 · 北京时间" }
        section { class: "reader-columns context-first", aria_labelledby: "calendar-heading",
            aside { class: "panel glass-surface reader-context calendar-panel glass-frosted",
                div { class: "panel-heading",
                    h2 { class: "calendar-title", id: "calendar-heading",
                        OutlineIcon { icon: Glyph::Calendar }
                        "短记日历"
                    }
                    a { class: "tap-link", href: SHORTS_URL, "全部短记" }
                }
                CalendarMonthNav { month, first_month, last_month, link_to_month: daily }
                CalendarGrid { month, selected: daily.then_some(date), dates }
            }
            div { class: "panel glass-surface shorts-stream glass-frosted",
                ShortFeed {
                    notes: displayed,
                    empty_message,
                    show_group_date: !daily,
                }
            }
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

fn calendar_dates(notes: &[PublishedShort]) -> std::collections::BTreeSet<NaiveDate> {
    notes.iter().map(|note| note.date.date()).collect()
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

#[component]
fn ShortFeed(
    notes: Vec<PublishedShort>,
    #[props(default = "还没有短记。")] empty_message: &'static str,
    #[props(default = true)] show_group_date: bool,
) -> Element {
    rsx! {
        div { class: "note-feed",
            if notes.is_empty() {
                p { class: "empty-notes", "{empty_message}" }
            }
            for group in notes.chunk_by(|a,b| a.date.date() == b.date.date()) {
                section { class: "note-group",
                    if show_group_date {
                        {note_day(group[0].date.date())}
                    }
                    for note in group {
                        ShortCard { key: "{note.short.slug}", note: *note }
                    }
                }
            }
        }
    }
}

#[component]
fn ShortCard(note: PublishedShort) -> Element {
    let short = note.short;
    let id = format!("note-{}", short.slug);
    let heading_prefix = format!("{id}-");
    let date = note.date.format("%Y-%m-%dT%H:%M:00+08:00").to_string();
    let clock = short
        .beijing_time
        .split_once(' ')
        .map_or(short.beijing_time, |(_, clock)| clock);
    let rendered = markdown::render(short.markdown, &heading_prefix);
    rsx! {
        article { class: "note-card", id: "{id}",
            header { class: "note-header",
                Byline {
                    example: short.example, label: clock, datetime: date, authors: short.authors,
                    time_link: Some(permalink(short.slug)), show_initials: true,
                }
                if let Some(title) = short.title {
                    h3 { class: "note-title", "{title}" }
                }
            }
            div { class: "prose markdown-body", dangerous_inner_html: rendered.html }
        }
    }
}
