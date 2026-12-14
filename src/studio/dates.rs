//! CloudInk front matter is a civil date (article) or Beijing wall minute
//! (short). Never turn those values into the draft-save or release clock.
use chrono::{DateTime, FixedOffset, NaiveDate, NaiveDateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub(super) struct Dates {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated: Option<String>,
}

/// Remains on the publication gate even when the visible snapshot is removed.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub(super) struct Original {
    pub date: Option<String>,
    pub first_at: i64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct PublishedDates {
    /// Sort key; only format the time of day when the source had one.
    pub at: i64,
    pub article_day: Option<NaiveDate>,
    pub updated: Option<NaiveDate>,
    modified_at: i64,
}

fn day(input: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(input, "%Y-%m-%d")
        .ok()
        .filter(|d| input.len() == 10 && !input.starts_with("0000") && d.to_string() == input)
}

fn beijing_minute(input: &str) -> Option<i64> {
    let minute = NaiveDateTime::parse_from_str(input, "%Y-%m-%d %H:%M").ok()?;
    if input.len() != 16
        || input.starts_with("00")
        || minute.format("%Y-%m-%d %H:%M").to_string() != input
    {
        return None;
    }
    let offset = FixedOffset::east_opt(8 * 3600)?;
    Some(
        minute
            .and_local_timezone(offset)
            .single()?
            .timestamp_millis(),
    )
}

impl Dates {
    /// Older editors omit both keys. A deliberately blank field is different.
    pub(super) fn form(
        date: Option<String>,
        updated: Option<String>,
        prior: Option<&Self>,
    ) -> Self {
        let merge = |input: Option<String>, previous: Option<&String>| {
            input
                .or_else(|| previous.cloned())
                .filter(|v| !v.is_empty())
        };
        Self {
            date: merge(date, prior.and_then(|p| p.date.as_ref())),
            updated: merge(updated, prior.and_then(|p| p.updated.as_ref())),
        }
    }

    pub(super) fn original(&self, prior: Option<Original>, now: i64) -> Option<Original> {
        match prior {
            Some(old) => (old.date == self.date).then_some(old),
            None => Some(Original {
                date: self.date.clone(),
                first_at: now,
            }),
        }
    }

    pub(super) fn resolve(
        &self,
        short: bool,
        first_at: i64,
        released_at: i64,
    ) -> Result<PublishedDates, &'static str> {
        let article_day = match self.date.as_deref() {
            Some(value) if !short => Some(day(value).ok_or("原发布日期应为有效的 YYYY-MM-DD。")?),
            _ => None,
        };
        let at = match (self.date.as_deref(), article_day) {
            (_, Some(date)) => date
                .and_time(chrono::NaiveTime::MIN)
                .and_utc()
                .timestamp_millis(),
            (Some(value), None) => beijing_minute(value)
                .ok_or("短记原发布时间应为有效的北京时间 YYYY-MM-DD HH:MM（24 小时制）。")?,
            (None, None) => first_at,
        };
        let updated = match self.updated.as_deref() {
            Some(_) if short => return Err("短记不支持单独的更新日期。"),
            Some(value) => Some(day(value).ok_or("文章更新日期应为有效的 YYYY-MM-DD。")?),
            None => None,
        };
        if let (Some(date), Some(update)) = (article_day, updated)
            && update < date
        {
            return Err("更新日期不能早于原发布日期。");
        }
        Ok(PublishedDates {
            at,
            article_day,
            updated,
            modified_at: if self.date.is_some() { at } else { released_at },
        })
    }
}

impl PublishedDates {
    // Match CloudInk's date-only RSS convention: midnight GMT on the same
    // civil day, not the preceding UTC date. Never display this synthetic hour.
    pub(super) fn rss(self) -> Option<String> {
        Some(
            DateTime::<Utc>::from_timestamp_millis(self.at)?
                .format("%a, %d %b %Y %H:%M:%S GMT")
                .to_string(),
        )
    }

    pub(super) fn last_modified(self) -> Option<String> {
        if let Some(day) = self.updated.or(self.article_day) {
            return Some(day.to_string());
        }
        Some(
            DateTime::<Utc>::from_timestamp_millis(self.modified_at)?
                .to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dates(raw: &str, updated: Option<&str>) -> Dates {
        Dates::form(Some(raw.into()), updated.map(str::to_owned), None)
    }

    #[test]
    fn original_day_and_update_round_trip_without_inventing_a_wall_time() {
        let dates = dates("2024-02-29", Some("2025-01-12"));
        let json = serde_json::to_string(&dates).unwrap();
        let decoded: Dates = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, dates);
        assert_eq!(Dates::form(None, None, Some(&dates)), dates);
        let stamp = decoded.resolve(false, 100, 200).unwrap();
        assert_eq!(stamp.article_day.unwrap().to_string(), "2024-02-29");
        assert_eq!(stamp.rss().unwrap(), "Thu, 29 Feb 2024 00:00:00 GMT");
        assert_eq!(stamp.last_modified().unwrap(), "2025-01-12");
        assert_eq!(
            Dates::form(None, Some(String::new()), Some(&dates)).updated,
            None
        );
    }

    #[test]
    fn minute_round_trip_observes_beijing_midnight_and_not_release_order() {
        let early = dates("2024-12-31 23:59", None)
            .resolve(true, 9, 10)
            .unwrap();
        let late = dates("2025-01-01 00:01", None).resolve(true, 2, 3).unwrap();
        assert_eq!(late.at - early.at, 120_000);
        assert_eq!(late.rss().unwrap(), "Tue, 31 Dec 2024 16:01:00 GMT");
        assert_eq!(late.last_modified().unwrap(), "2024-12-31T16:01:00.000Z");
        assert!(late.article_day.is_none());
    }

    #[test]
    fn gate_survives_withdrawal_and_missing_fields_keep_exact_legacy_times() {
        let previous: Dates = serde_json::from_str("{}").unwrap();
        let gate = previous.original(None, 123_456).unwrap();
        let wire = serde_json::to_string(&gate).unwrap();
        let locked = serde_json::from_str(&wire).unwrap();
        assert_eq!(previous.original(Some(locked), 222_222), Some(gate.clone()));
        let republished = previous.resolve(false, gate.first_at, 222_222).unwrap();
        assert_eq!(republished.at, 123_456);
        assert_eq!(
            republished.last_modified().unwrap(),
            "1970-01-01T00:03:42.222Z"
        );
        assert!(
            dates("2026-01-01", None)
                .original(Some(gate), 400)
                .is_none()
        );
        let original = dates("2023-01-01", None).original(None, 5).unwrap();
        assert!(
            dates("2023-01-02", None)
                .original(Some(original.clone()), 7)
                .is_none()
        );
        assert_eq!(
            dates("2023-01-01", Some("2026-01-02")).original(Some(original.clone()), 7),
            Some(original)
        );
    }

    #[test]
    fn reject_noncanonical_invalid_and_wrong_precision_dates() {
        for raw in ["0000-01-01", "2023-02-29", "2024-2-9", "2024-02-29 10:10"] {
            assert!(dates(raw, None).resolve(false, 0, 0).is_err());
        }
        for raw in [
            "2024-01-01",
            "0099-01-01 00:00",
            "2024-01-01 24:00",
            "2024-01-01 00:00:01",
            "2024-01-01T23:59Z",
            "2024-02-30 10:30",
        ] {
            assert!(dates(raw, None).resolve(true, 0, 0).is_err());
        }
        assert!(
            dates("2025-02-01 10:10", Some("2025-02-01"))
                .resolve(true, 0, 0)
                .is_err()
        );
        assert!(
            dates("2025-02-01", Some("2025-01-01"))
                .resolve(false, 0, 0)
                .is_err()
        );
    }
}
