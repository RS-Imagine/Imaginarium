//! The reader and its legacy links share one publication namespace.
use super::model::{Kind, valid_id};
use crate::studio_identifiers::MediaRef;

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

// The old site's identifiers are case-sensitive and may contain underscores.
pub(super) fn valid_legacy_slug(value: &str) -> bool {
    (1..=100).contains(&value.len())
        && !valid_id(value)
        && value != "calendar"
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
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
    Archive,
    Theme,
    List(Kind),
    Numbered(Kind, usize),
    Calendar(Calendar),
    Detail(Kind, &'a str),
    LegacyPost(Option<&'a str>),
    LegacyShort(&'a str),
    Author(Kind, &'a str, usize),
    Avatar(&'a str, &'a str),
    AuthorAvatar(Kind, &'a str, &'a str),
    PublishedImage(Kind, &'a str, MediaRef<'a>),
    Missing,
}

pub(super) fn studio(path: &str) -> bool {
    path == crate::content::STUDIO_URL || path.starts_with("/studio/")
}

pub(super) fn reader(path: &str) -> Reader<'_> {
    if let Some((author, version)) = path
        .strip_prefix("/published/avatars/")
        .and_then(|s| s.split_once('/'))
        && valid_id(author)
        && (version == "initial" || valid_id(version))
    {
        return Reader::Avatar(author, version);
    }
    match path {
        "/" | "/index.html" | "/published" | "/published/" => return Reader::Home,
        "/sitemap.xml" => return Reader::Sitemap,
        "/search" | "/search/" => return Reader::Search,
        "/robots.txt" => return Reader::Robots,
        "/feed.xml" | "/published/feed.xml" => return Reader::Feed,
        "/about" | "/about/" => return Reader::About,
        "/archive" | "/archive/" | "/archive/index.html" => return Reader::Archive,
        "/published/theme.css" => return Reader::Theme,
        "/shorts/index.html" => return Reader::List(Kind::Short),
        _ => {}
    }
    if let Some((section, rest)) = path.trim_start_matches('/').split_once('/')
        && let Some(kind) = match section {
            "post" | "posts" | "articles" => Some(Kind::Article),
            "shorts" => Some(Kind::Short),
            _ => None,
        }
    {
        let rest = rest.strip_suffix("/index.html").unwrap_or(rest);
        let mut parts = rest.trim_end_matches('/').split('/');
        match (
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
        ) {
            (Some("page"), Some(page), None, None, None) => {
                return match page.parse::<usize>() {
                    Ok(value) if (1..=4000).contains(&value) && value.to_string() == page => {
                        Reader::Numbered(kind, value)
                    }
                    _ => Reader::Missing,
                };
            }
            (Some("author"), Some(id), None, None, None) if valid_id(id) => {
                return Reader::Author(kind, id, 1);
            }
            (Some("author"), Some(id), Some("page"), Some(page), None) if valid_id(id) => {
                if let Ok(page) = page.parse::<usize>()
                    && (2..=4000).contains(&page)
                {
                    return Reader::Author(kind, id, page);
                }
                return Reader::Missing;
            }
            (Some(key), Some("media"), Some(file), None, None)
                if (section == "articles" || section == "shorts")
                    && (valid_id(key) || valid_slug(key)) =>
            {
                return match MediaRef::parse(file) {
                    Some(id) => Reader::PublishedImage(kind, key, id),
                    None => Reader::Missing,
                };
            }
            (Some(key), Some("author-avatar"), Some(id), None, None)
                if (valid_id(key) || valid_slug(key)) && valid_id(id) =>
            {
                return Reader::AuthorAvatar(kind, key, id);
            }
            _ => {}
        }
    }
    if let Some(relative) = path
        .strip_prefix("/post/")
        .or_else(|| path.strip_prefix("/posts/"))
        .or_else(|| matches!(path, "/post" | "/posts").then_some(""))
    {
        let relative = relative.strip_suffix('/').unwrap_or(relative);
        let relative = relative.strip_suffix("/index.html").unwrap_or(relative);
        return if relative.is_empty() || relative == "index.html" {
            Reader::LegacyPost(None)
        } else if valid_id(relative) || valid_legacy_slug(relative) {
            Reader::LegacyPost(Some(relative))
        } else {
            Reader::Missing
        };
    }
    if let Some(relative) = path.strip_prefix("/shorts/") {
        if let Some(key) = relative.strip_suffix("/index.html") {
            return if valid_id(key) || valid_legacy_slug(key) {
                Reader::LegacyShort(key)
            } else {
                Reader::Missing
            };
        }
        let key = relative.strip_suffix('/').unwrap_or(relative);
        if valid_legacy_slug(key) && !valid_slug(key) {
            return Reader::LegacyShort(key);
        }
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

pub(super) fn numbered_path(kind: Kind, page: usize) -> String {
    let base = list_path(kind);
    if page == 1 {
        base.to_owned()
    } else {
        format!("{base}page/{page}/")
    }
}

pub(super) fn detail_path(kind: Kind, key: &str) -> String {
    format!("{}{key}/", list_path(kind))
}
