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
