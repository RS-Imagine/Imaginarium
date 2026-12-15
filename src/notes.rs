//! Date and link helpers for the short-note calendar (Beijing, UTC+08:00).
use chrono::{Datelike, Months, NaiveDate};

pub const SHORTS_URL: &str = "/shorts/";

pub fn month_start(date: NaiveDate) -> NaiveDate {
    date.with_day(1).expect("every month starts on day one")
}

pub fn offset_month(date: NaiveDate, delta: i8) -> Option<NaiveDate> {
    let distance = Months::new(u32::from(delta.unsigned_abs()));
    if delta < 0 {
        date.checked_sub_months(distance)
    } else {
        date.checked_add_months(distance)
    }
}

pub fn calendar_url(date: NaiveDate, day: bool) -> String {
    let format = if day { "%Y-%m-%d" } else { "%Y-%m" };
    format!("{SHORTS_URL}calendar/{}/", date.format(format))
}

/// Only counts and page numbers travel with the calendar, never unseen bodies.
pub type CalendarIndex = std::collections::BTreeMap<NaiveDate, (usize, usize)>;

pub fn day_link(query: &str, date: NaiveDate, page: usize) -> String {
    let suffix = if page == 1 {
        String::new()
    } else {
        format!("page/{page}/")
    };
    format!("{SHORTS_URL}{suffix}{query}#shorts-day-{date}")
}

pub fn day_label(day: NaiveDate, count: usize) -> String {
    format!(
        "{} 年 {} 月 {} 日，共 {count} 条短记",
        day.year(),
        day.month(),
        day.day()
    )
}

pub fn month_label(month: NaiveDate) -> String {
    format!("{:04} 年 {} 月", month.year(), month.month())
}

pub fn days_in(month: NaiveDate) -> impl Iterator<Item = NaiveDate> {
    month
        .iter_days()
        .take_while(move |day| day.month() == month.month())
}
