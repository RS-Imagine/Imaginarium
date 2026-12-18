//! A publication date is a civil date (article) or Beijing wall minute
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
    pub first_at: i64,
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
            Some(value) if !short => Some(day(value).ok_or("原发布日期应为有效的 yyyy/mm/dd。")?),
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
            Some(value) => Some(day(value).ok_or("文章更新日期应为有效的 yyyy/mm/dd。")?),
            None => None,
        };
        if let (Some(date), Some(update)) = (article_day, updated)
            && update < date
        {
            return Err("更新日期不能早于原发布日期。");
        }
        Ok(PublishedDates {
            first_at,
            at,
            article_day,
            updated,
            modified_at: if self.date.is_some() { at } else { released_at },
        })
    }
}

impl PublishedDates {
    #[cfg(feature = "studio-worker")]
    pub(super) fn article_order(self) -> (Option<NaiveDate>, i64) {
        (
            self.article_day
                .or_else(|| crate::time::beijing_time(self.first_at).map(|t| t.date_naive())),
            self.first_at,
        )
    }

    // Use this date-only RSS convention: midnight GMT on the same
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
