//! The reader and its legacy links share one publication namespace.
use super::model::{Kind, valid_id};

// Only the configured origin passes dispatch. Do not derive it from Host.
pub(super) fn preview_origin(origin: &str) -> bool {
    // The existing Studio preview is a single pinned alternative, not a wildcard.
    if origin == "https://imaginarium-studio-preview.rs-imagine.workers.dev" {
        return true;
    }
    let Some(label) = origin
        .strip_prefix("https://imaginarium-reader-preview.")
        .and_then(|host| host.strip_suffix(".workers.dev"))
    else {
        return false;
    };
    (1..=63).contains(&label.len())
        && label != "replace-me"
        && !label.starts_with('-')
        && !label.ends_with('-')
        && label
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

pub(super) fn valid_slug(value: &str) -> bool {
    (1..=64).contains(&value.len())
        && !valid_id(value)
        && value != "calendar"
        && value.split('-').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        })
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Calendar {
    Latest,
    Month(chrono::NaiveDate),
    Day(chrono::NaiveDate),
}

#[derive(PartialEq)]
pub(super) enum Reader<'a> {
    Home,
    Feed,
    Search,
    Sitemap,
    Robots,
    About,
    Theme,
    List(Kind),
    Calendar(Calendar),
    Detail(Kind, &'a str),
    Missing,
}

pub(super) fn studio(path: &str) -> bool {
    path == "/studio" || path.starts_with("/studio/")
}

pub(super) fn reader(path: &str) -> Reader<'_> {
    match path {
        "/" | "/index.html" | "/published" | "/published/" => return Reader::Home,
        "/sitemap.xml" => return Reader::Sitemap,
        "/search" | "/search/" => return Reader::Search,
        "/robots.txt" => return Reader::Robots,
        "/feed.xml" | "/published/feed.xml" => return Reader::Feed,
        "/about" | "/about/" => return Reader::About,
        "/published/theme.css" => return Reader::Theme,
        _ => {}
    }
    let Some(relative) = path
        .strip_prefix("/published/")
        .or_else(|| path.strip_prefix('/'))
    else {
        return Reader::Missing;
    };
    let mut parts = relative.strip_suffix('/').unwrap_or(relative).split('/');
    let kind = match parts.next() {
        Some("posts") => Kind::Article,
        Some(name) => match Kind::from_segment(name) {
            Some(kind) => kind,
            None => return Reader::Missing,
        },
        None => return Reader::Missing,
    };
    match (parts.next(), parts.next()) {
        (None, None) => Reader::List(kind),
        (Some("calendar"), value) if kind == Kind::Short && parts.next().is_none() => {
            let Some(value) = value else {
                return Reader::Calendar(Calendar::Latest);
            };
            let iso = match value.len() {
                7 => format!("{value}-01"),
                10 => value.to_owned(),
                _ => return Reader::Missing,
            };
            match chrono::NaiveDate::parse_from_str(&iso, "%Y-%m-%d") {
                Ok(date) if date.to_string() == iso && !iso.starts_with("0000") => {
                    Reader::Calendar(if value.len() == 7 {
                        Calendar::Month(date)
                    } else {
                        Calendar::Day(date)
                    })
                }
                _ => Reader::Missing,
            }
        }
        (Some(key), None) if valid_id(key) || valid_slug(key) => Reader::Detail(kind, key),
        _ => Reader::Missing,
    }
}

pub(super) fn list_path(kind: Kind) -> &'static str {
    match kind {
        Kind::Article => crate::content::ARTICLES_URL,
        Kind::Short => crate::notes::SHORTS_URL,
    }
}

pub(super) fn detail_path(kind: Kind, key: &str) -> String {
    format!("{}{key}/", list_path(kind))
}
