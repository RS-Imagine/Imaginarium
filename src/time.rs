//! Display and calendar conversions for the site's Beijing time.
use chrono::{DateTime, FixedOffset, Utc};

pub(crate) fn beijing_minute(at: i64) -> Option<String> {
    Some(beijing_time(at)?.format("%Y-%m-%d %H:%M").to_string())
}

pub(crate) fn beijing_time(at: i64) -> Option<DateTime<FixedOffset>> {
    let beijing = FixedOffset::east_opt(8 * 3600).expect("eight hours is a valid UTC offset");
    Some(DateTime::<Utc>::from_timestamp_millis(at)?.with_timezone(&beijing))
}
