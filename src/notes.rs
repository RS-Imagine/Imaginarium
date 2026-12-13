//! Public short-note content. Dates here are local Beijing time (UTC+08:00).
use chrono::{Datelike, Months, NaiveDate, NaiveDateTime};

pub const SHORTS_URL: &str = "/shorts/";
pub const SHORTS_INTRO: &str = "随手记下的片段，按北京时间倒序。";

#[derive(PartialEq)]
pub struct Short {
    pub example: bool,
    pub slug: &'static str,
    pub title: Option<&'static str>,
    pub beijing_time: &'static str,
    pub authors: &'static [&'static str],
    pub markdown: &'static str,
}

pub fn parse_time(value: &str) -> Option<NaiveDateTime> {
    let time = NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M").ok()?;
    (time.format("%Y-%m-%d %H:%M").to_string() == value).then_some(time)
}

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

pub fn calendar_bounds(notes: &[PublishedShort]) -> Option<(NaiveDate, NaiveDate)> {
    let first = month_start(notes.last()?.date.date());
    let last = month_start(notes.first()?.date.date());
    // Generate a neighboring empty month at each end of the published notes.
    Some((
        offset_month(first, -1).unwrap_or(first),
        offset_month(last, 1).unwrap_or(last),
    ))
}

#[derive(Clone, Copy, PartialEq)]
pub struct PublishedShort {
    pub date: NaiveDateTime,
    pub short: &'static Short,
}

pub fn permalink(slug: &str) -> String {
    format!("{SHORTS_URL}#note-{slug}")
}
