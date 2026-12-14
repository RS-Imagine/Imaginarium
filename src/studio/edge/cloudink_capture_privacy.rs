//! Conservative source-export guard for the pinned CloudInk writer. These
//! checks reject known hidden/unprojected source, not arbitrary unsafe HTML
//! in a public renderer. No source fields or bytes are rewritten.
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
};

use pulldown_cmark::{Event, Options, Parser, Tag};
use serde::{
    Deserialize, Deserializer,
    de::{Error, IgnoredAny, MapAccess, Visitor},
};

use super::{Failure, ReadResult};
use crate::{
    cloudink_media,
    cloudink_r2::{Release, valid_release_id},
    cloudink_reader,
};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Pointer {
    id: String,
    #[serde(rename = "published_at")]
    _published_at: Option<IgnoredAny>,
    pages: Option<UniqueStrings>,
    #[serde(rename = "previous_ids")]
    previous_ids: Option<Vec<String>>,
    publishing: Option<IgnoredAny>,
    clarity_id: Option<String>,
    site_icon: Option<String>,
    site_icon_size: Option<u64>,
    #[serde(rename = "postRedirects")]
    _post_redirects: Option<IgnoredAny>,
    template_version: Option<String>,
    response_version: Option<String>,
    generation_version: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    #[serde(rename = "schema_version")]
    _schema_version: IgnoredAny,
    #[serde(rename = "id")]
    _id: IgnoredAny,
    #[serde(rename = "created_at")]
    _created_at: IgnoredAny,
    #[serde(rename = "markdown_posts")]
    _markdown_posts: IgnoredAny,
    #[serde(rename = "markdown_shorts")]
    _markdown_shorts: Option<IgnoredAny>,
    #[serde(rename = "about_markdown")]
    _about_markdown: Option<IgnoredAny>,
    site: PublicSite,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PublicSite {
    title: Option<String>,
    big_title: Option<String>,
    subtitle: Option<String>,
    author: Option<String>,
    description: Option<String>,
    footer: Option<String>,
    clarity_id: Option<String>,
    about: Option<String>,
    theme_palette: Option<String>,
    reading_font: Option<String>,
    site_icon: Option<String>,
    site_icon_size: Option<u64>,
    home_illustration: Option<String>,
    author_avatars: Option<UniqueStrings>,
}

struct UniqueStrings(BTreeMap<String, String>);

impl<'de> Deserialize<'de> for UniqueStrings {
    fn deserialize<D: Deserializer<'de>>(de: D) -> Result<Self, D::Error> {
        struct Unique;
        impl<'de> Visitor<'de> for Unique {
            type Value = UniqueStrings;
            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("an object with unique string keys and string values")
            }
            fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Self::Value, M::Error> {
                let mut values = BTreeMap::new();
                while let Some((key, value)) = map.next_entry()? {
                    if values.len() >= 750 || values.insert(key, value).is_some() {
                        return Err(M::Error::custom("excessive or repeated public settings"));
                    }
                }
                Ok(UniqueStrings(values))
            }
        }
        de.deserialize_map(Unique)
    }
}

pub(super) fn check_pointer(bytes: &[u8], release: &Release) -> ReadResult<()> {
    let pointer: Pointer = serde_json::from_slice(bytes).map_err(|_| Failure::Format)?;
    let catalog = cloudink_reader::project(release).map_err(|_| Failure::Format)?;
    if pointer.id != release.id
        || pointer.publishing.is_some()
        || pointer
            .previous_ids
            .as_ref()
            .is_some_and(|ids| ids.len() > 2 || ids.iter().any(|id| !valid_release_id(id)))
        || pointer
            .clarity_id
            .as_deref()
            .is_some_and(|id| !analytics(id))
        || pointer
            .site_icon
            .as_deref()
            .is_some_and(|key| !icon_key(key))
        || pointer.site_icon_size.is_some_and(|n| n > 10 * 1024 * 1024)
        || [
            pointer.template_version,
            pointer.response_version,
            pointer.generation_version,
        ]
        .iter()
        .flatten()
        .any(|value| {
            value.len() > 128
                || !value
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        })
        || pointer.pages.as_ref().is_some_and(|pages| {
            pages
                .0
                .iter()
                .any(|(path, hash)| !hex_digest(hash) || !known_page(path, &catalog))
        })
    {
        return Err(Failure::Format);
    }
    Ok(())
}

fn known_page(path: &str, catalog: &cloudink_reader::Catalog<'_>) -> bool {
    if matches!(
        path,
        "index.html"
            | "post/index.html"
            | "post/catalog.json"
            | "archive/index.html"
            | "shorts/index.html"
            | "shorts/catalog.json"
            | "404.html"
            | "styles.css"
            | "client.js"
            | "favicon.svg"
            | "manifest.webmanifest"
            | "sw.js"
            | "search_index.json"
            | "site.json"
            | "_release.json"
            | "about/index.html"
    ) {
        return true;
    }
    let Some(page) = path.strip_suffix("/index.html") else {
        return false;
    };
    if let Some(slug) = page.strip_prefix("posts/") {
        return catalog.articles.iter().any(|article| article.slug == slug);
    }
    let mut parts = page.split('/');
    if !matches!(parts.next(), Some("post" | "shorts")) {
        return false;
    }
    let page_number = |p: &str| {
        p.parse::<usize>()
            .is_ok_and(|n| (2..=3000).contains(&n) && n.to_string() == p)
    };
    let author_hash = |p: &str| p.len() == 32 && lower_hex(p);
    match (
        parts.next(),
        parts.next(),
        parts.next(),
        parts.next(),
        parts.next(),
    ) {
        (Some("page"), Some(page), None, None, None) => page_number(page),
        (Some("author"), Some(id), None, None, None) => author_hash(id),
        (Some("author"), Some(id), Some("page"), Some(page), None) => {
            author_hash(id) && page_number(page)
        }
        _ => false,
    }
}

pub(super) fn check_release(
    bytes: &[u8],
    release: &Release,
    origin: Option<&str>,
) -> ReadResult<()> {
    let envelope: Envelope = serde_json::from_slice(bytes).map_err(|_| Failure::Format)?;
    let catalog = cloudink_reader::project(release).map_err(|_| Failure::Format)?;
    let about = cloudink_reader::about_page(release).map_err(|_| Failure::Format)?;
    if catalog.articles.len() != release.markdown_posts.len()
        || catalog.shorts.len() != release.markdown_shorts.len()
        || about.is_none() && release.about_markdown.is_some()
    {
        return Err(Failure::Format);
    }
    check_site(&envelope.site, &catalog, about)?;
    for article in &catalog.articles {
        check_source(
            release
                .markdown_posts
                .get(article.slug)
                .ok_or(Failure::Format)?,
            article.markdown,
            origin,
            &[
                "slug",
                "title",
                "description",
                "date",
                "updated",
                "author",
                "authors",
                "aliases",
                "draft",
            ],
        )?;
    }
    for short in &catalog.shorts {
        check_source(
            release
                .markdown_shorts
                .get(short.slug)
                .ok_or(Failure::Format)?,
            short.markdown,
            origin,
            &["slug", "date", "author", "authors", "aliases", "draft"],
        )?;
    }
    if let Some(body) = about {
        check_source(
            release.about_markdown.as_deref().ok_or(Failure::Format)?,
            body,
            origin,
            &["title", "description", "draft"],
        )?;
    }
    Ok(())
}

fn check_site(
    site: &PublicSite,
    catalog: &cloudink_reader::Catalog<'_>,
    about: Option<&str>,
) -> ReadResult<()> {
    if [
        (&site.title, 300),
        (&site.big_title, 300),
        (&site.subtitle, 1000),
        (&site.author, 300),
        (&site.description, 2000),
        (&site.footer, 2000),
    ]
    .iter()
    .any(|(value, limit)| {
        value
            .as_deref()
            .is_some_and(|v| v.encode_utf16().count() > *limit || v.chars().any(char::is_control))
    }) || site.clarity_id.as_deref().is_some_and(|id| !analytics(id))
        || site
            .theme_palette
            .as_deref()
            .is_some_and(|v| !matches!(v, "ink" | "neutral" | "brown" | "blue" | "violet" | "rose"))
        || site
            .reading_font
            .as_deref()
            .is_some_and(|v| !matches!(v, "serif" | "sans"))
        || site.site_icon.as_deref().is_some_and(|key| !icon_key(key))
        || site.site_icon_size.is_some_and(|n| n > 10 * 1024 * 1024)
        || site.home_illustration.as_deref().is_some_and(|key| {
            !matches!(key, "" | "default")
                && (!cloudink_media::valid_key(key) || key.ends_with(".ico"))
        })
    {
        return Err(Failure::Format);
    }
    if let Some(settings_about) = site
        .about
        .as_deref()
        .filter(|value| !value.trim().is_empty())
        && !about.is_some_and(|body| {
            body == settings_about || body.strip_prefix('\n') == Some(settings_about)
        })
    {
        return Err(Failure::Format);
    }
    if let Some(avatars) = &site.author_avatars {
        let public_authors: BTreeSet<_> = catalog
            .articles
            .iter()
            .flat_map(|post| post.authors.iter().map(String::as_str))
            .chain(
                catalog
                    .shorts
                    .iter()
                    .flat_map(|note| note.authors.iter().map(String::as_str)),
            )
            .chain(site.author.as_deref())
            .collect();
        if avatars.0.iter().any(|(name, key)| {
            !public_authors.contains(name.as_str())
                || !cloudink_media::valid_key(key)
                || key.ends_with(".ico")
        }) {
            return Err(Failure::Format);
        }
    }
    Ok(())
}

fn check_source(source: &str, body: &str, origin: Option<&str>, fields: &[&str]) -> ReadResult<()> {
    let (_, front_and_body) = source.split_once('\n').ok_or(Failure::Format)?;
    let prefix = front_and_body.strip_suffix(body).ok_or(Failure::Format)?;
    let (header, marker) = prefix
        .trim_end_matches(['\r', '\n'])
        .rsplit_once('\n')
        .ok_or(Failure::Format)?;
    if marker.trim() != "+++" || header.lines().any(hidden_header_line) {
        return Err(Failure::Format);
    }
    let header: toml::Table = toml::from_str(header).map_err(|_| Failure::Format)?;
    if header.iter().any(|(k, v)| {
        !fields.contains(&k.as_str())
            || match k.as_str() {
                "draft" => v.as_bool() != Some(false),
                "authors" | "aliases" => v
                    .as_array()
                    .is_none_or(|values| values.iter().any(|v| !v.is_str())),
                _ => !v.is_str(),
            }
    }) {
        return Err(Failure::Format);
    }
    let mut parser = Parser::new_ext(
        body,
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_HEADING_ATTRIBUTES,
    );
    let count = parser.reference_definitions().iter().count();
    let mut used = BTreeSet::new();
    let mut raw = false;
    while let Some(event) = parser.next() {
        match event {
            Event::Start(Tag::Link { id, dest_url, .. } | Tag::Image { id, dest_url, .. }) => {
                let target = dest_url.as_ref();
                if target.starts_with("//")
                    || target.contains('\\')
                    || target.split_once(':').is_some_and(|(scheme, _)| {
                        !scheme.contains(['/', '#', '?'])
                            && !matches!(scheme, "https" | "http" | "mailto")
                    })
                {
                    return Err(Failure::Format);
                }
                if let Some(reference) = parser.reference_definitions().get(&id) {
                    used.insert(reference.span.start);
                }
            }
            Event::Html(_) | Event::InlineHtml(_) => raw = true,
            _ => {}
        }
    }
    if used.len() != count || (raw && cloudink_media::rewrite_legacy_raster(body, origin).is_err())
    {
        return Err(Failure::Format);
    }
    Ok(())
}

fn hidden_header_line(line: &str) -> bool {
    let mut quote = None;
    let mut escaped = false;
    for ch in line.chars() {
        if escaped {
            escaped = false;
        } else if let Some(delimiter) = quote {
            if ch == delimiter {
                quote = None;
            } else if ch == '\\' && delimiter == '"' {
                escaped = true;
            }
        } else if matches!(ch, '"' | '\'') {
            quote = Some(ch);
        } else if ch == '#' {
            return true;
        }
    }
    // The pinned writer emits single-line TOML values with JSON escaping.
    quote.is_some()
}

fn analytics(id: &str) -> bool {
    id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn icon_key(key: &str) -> bool {
    key.is_empty()
        || key
            .strip_prefix("uploads/icons/")
            .and_then(|name| name.split_once('.'))
            .is_some_and(|(hash, ext)| {
                hex_digest(hash)
                    && matches!(
                        ext,
                        "png" | "jpg" | "jpeg" | "gif" | "webp" | "avif" | "ico" | "svg"
                    )
            })
}

fn lower_hex(value: &str) -> bool {
    value
        .bytes()
        .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

pub(super) fn hex_digest(value: &str) -> bool {
    value.len() == 64 && lower_hex(value)
}
