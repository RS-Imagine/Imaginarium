//! Pure media-reference preflight and Markdown rewriting. No I/O or HTML output.
use pulldown_cmark::{BrokenLink, Event, Options, Parser, Tag, TagEnd};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
};

#[cfg(any(test, target_arch = "wasm32"))]
use crate::image_format;
use crate::image_format::ImageFormat;

// Offline building block only; deliberately not called from the Worker.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod attestation;
pub(crate) mod site_assets;

const MAX_REFS: usize = 128;
const TARGET_MAX_BYTES: usize = 2 * 1024 * 1024;
const CLOUDINK_SIZES: &str = "(max-width: 759px) calc(100vw - 44px), 720px";
const ISSUE_UNSAFE: &str = "unsafe_or_unsupported_media_reference";
const ISSUE_ORIGIN: &str = "media_source_origin_not_verified";

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Scope {
    Published,
    Draft,
    SiteUnverified,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Status {
    // Tested with the native PNG decoder under bounded input/dimensions.
    ValidatedPng,
    // Format signature only. Not approved for serving or import.
    SignatureOnly,
    Invalid,
    #[cfg(not(target_arch = "wasm32"))]
    Missing,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Serialize, Default)]
pub(super) struct Audit {
    documents: Vec<Document>,
    referenced_published: usize,
    referenced_draft_only: usize,
    referenced_site_only: usize,
    not_found_in_audited_references: usize,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Serialize)]
struct Document {
    path: String,
    scope: Scope,
    images: Vec<Image>,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Serialize)]
struct Image {
    original_key: String,
    status: Status,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    variants: Vec<Asset>,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Serialize)]
struct Asset {
    key: String,
    status: Status,
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) struct Scan {
    found: BTreeMap<String, BTreeSet<String>>,
    issues: BTreeSet<&'static str>,
    events: usize,
}

#[cfg(not(target_arch = "wasm32"))]
impl Scan {
    fn new() -> Self {
        Self {
            found: BTreeMap::new(),
            issues: BTreeSet::new(),
            events: 0,
        }
    }

    fn event(&mut self) -> bool {
        self.events += 1;
        if self.events > MAX_REFS {
            self.issues.insert("media_scan_limit");
            return false;
        }
        true
    }

    fn add(&mut self, result: Result<(String, BTreeSet<String>), &'static str>) {
        match result {
            Ok((key, variants)) => self.found.entry(key).or_default().extend(variants),
            Err(code) => {
                self.issues.insert(code);
            }
        }
    }

    pub(super) fn asset(key: &str) -> Self {
        let mut scan = Self::new();
        scan.add(
            valid_key(key)
                .then(|| record(key.to_owned()))
                .ok_or(ISSUE_UNSAFE),
        );
        scan
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Audit {
    pub(super) fn add(
        &mut self,
        path: &str,
        scope: Scope,
        scan: Scan,
        inventory: &BTreeMap<String, Status>,
        mut notice: impl FnMut(&'static str, Option<&str>),
    ) {
        for issue in scan.issues {
            notice(issue, None);
        }
        let images: Vec<_> = scan
            .found
            .into_iter()
            .map(|(original_key, referenced)| {
                let status = inventory
                    .get(&original_key)
                    .copied()
                    .unwrap_or(Status::Missing);
                match status {
                    Status::Missing => notice("missing_original_media", Some(&original_key)),
                    Status::Invalid => notice("invalid_original_media", Some(&original_key)),
                    Status::SignatureOnly => notice(
                        "original_media_needs_format_or_policy_review",
                        Some(&original_key),
                    ),
                    Status::ValidatedPng => {}
                }
                let variants = referenced
                    .into_iter()
                    .map(|key| {
                        let status = inventory.get(&key).copied().unwrap_or(Status::Missing);
                        match status {
                            Status::Missing => notice("missing_media_variant", Some(&key)),
                            Status::Invalid => notice("invalid_media_variant", Some(&key)),
                            _ => {}
                        }
                        Asset { key, status }
                    })
                    .collect();
                Image {
                    original_key,
                    status,
                    variants,
                }
            })
            .collect();
        if !images.is_empty() {
            if matches!(scope, Scope::SiteUnverified) {
                notice("site_media_visibility_unverified", None);
            }
            self.documents.push(Document {
                path: path.to_owned(),
                scope,
                images,
            });
        }
    }

    pub(super) fn summarize(&mut self, inventory: &BTreeMap<String, Status>) {
        let mut keys = BTreeMap::<&str, u8>::new();
        for doc in &self.documents {
            let flag = match doc.scope {
                Scope::Published => 4,
                Scope::Draft => 2,
                Scope::SiteUnverified => 1,
            };
            for image in &doc.images {
                *keys.entry(image.original_key.as_str()).or_default() |= flag;
                for variant in &image.variants {
                    *keys.entry(variant.key.as_str()).or_default() |= flag;
                }
            }
        }
        for key in inventory.keys() {
            match keys.get(key.as_str()).copied().unwrap_or(0) {
                4..=7 => self.referenced_published += 1,
                2..=3 => self.referenced_draft_only += 1,
                1 => self.referenced_site_only += 1,
                _ => self.not_found_in_audited_references += 1,
            }
        }
    }
}

// Deliberately narrower than rewriting arbitrary URLs: accept only one
// canonical HTTPS source origin independently supplied by the operator.
pub(crate) fn valid_origin(value: &str) -> bool {
    value.strip_prefix("https://").is_some_and(|host| {
        host.len() <= 253
            && host.contains('.')
            && host.split('.').all(|label| {
                (1..=63).contains(&label.len())
                    && !label.starts_with('-')
                    && !label.ends_with('-')
                    && label
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            })
    })
}

pub(crate) fn valid_key(value: &str) -> bool {
    let Some(stem) = value.strip_prefix("uploads/") else {
        return false;
    };
    let Some((_, ext)) = stem.rsplit_once('.') else {
        return false;
    };
    value.len() <= 1024
        && (matches!(ext, "png" | "jpg" | "jpeg" | "gif" | "webp" | "avif")
            || matches!(ext, "svg" | "ico") && icon_digest(value).is_some())
        && stem
            .as_bytes()
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || b"_.-/".contains(b))
        && !stem.split('/').any(|part| matches!(part, "" | "." | ".."))
        && !stem
            .rsplit('/')
            .next()
            .is_some_and(|part| part.starts_with('.'))
}

fn icon_digest(key: &str) -> Option<&str> {
    let (hash, ext) = key.strip_prefix("uploads/icons/")?.split_once('.')?;
    (digest_shape(hash)
        && matches!(
            ext,
            "svg" | "ico" | "png" | "jpg" | "jpeg" | "webp" | "gif" | "avif"
        ))
    .then_some(hash)
}

fn digest_shape(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub(crate) fn variant(key: &str) -> Option<(&str, u32)> {
    [
        (640, ".w640.webp"),
        (1280, ".w1280.webp"),
        (1920, ".w1920.webp"),
    ]
    .into_iter()
    .find_map(|(width, suffix)| {
        key.strip_suffix(suffix)
            .filter(|p| valid_key(p))
            .map(|p| (p, width))
    })
}

fn parent(key: &str) -> &str {
    variant(key).map_or(key, |(parent, _)| parent)
}

pub(crate) fn status(key: &str, bytes: &[u8], hash: &str) -> (Status, Option<&'static str>) {
    if icon_digest(key).is_some_and(|digest| digest != hash)
        || (parent(key) == key
            && key.strip_prefix("uploads/sha256/").is_some_and(|tail| {
                !tail
                    .split_once('.')
                    .is_some_and(|(digest, _)| digest_shape(digest) && digest == hash)
            }))
    {
        return (Status::Invalid, Some("media_key_digest_mismatch"));
    }
    let ext = key.rsplit_once('.').expect("validated key").1;
    let magic = match ext {
        "png" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "jpg" | "jpeg" => bytes.starts_with(b"\xff\xd8\xff"),
        "gif" => bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a"),
        "webp" => bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"),
        "avif" => {
            bytes.get(4..8) == Some(b"ftyp")
                && bytes.get(8..bytes.len().min(64)).is_some_and(|header| {
                    header
                        .chunks_exact(4)
                        .any(|brand| matches!(brand, b"avif" | b"avis"))
                })
        }
        "ico" => bytes.starts_with(b"\0\0\x01\0"),
        // Never approve raw SVG for public rendering. This only distinguishes
        // an archived SVG-shaped source from a type mismatch.
        "svg" => std::str::from_utf8(bytes).is_ok_and(|source| {
            let source = source.trim_start_matches('\u{feff}').trim_start();
            source.starts_with("<svg") || source.starts_with("<?xml") && source.contains("<svg")
        }),
        _ => false,
    };
    if !magic {
        return (Status::Invalid, Some("media_type_mismatch"));
    }
    if bytes.len() > TARGET_MAX_BYTES {
        return (Status::SignatureOnly, Some("media_over_target_byte_limit"));
    }
    if ext != "png" {
        return (Status::SignatureOnly, None);
    }
    let Ok(mut reader) = png::Decoder::new(std::io::Cursor::new(bytes)).read_info() else {
        return (Status::Invalid, Some("invalid_media_png"));
    };
    let info = reader.info();
    if info.width > 2048 || info.height > 2048 {
        return (Status::SignatureOnly, Some("media_over_target_dimensions"));
    }
    if info.animation_control.is_some() {
        return (Status::SignatureOnly, Some("animated_png_needs_review"));
    }
    let Some(len) = reader
        .output_buffer_size()
        .filter(|&size| size <= 32 * 1024 * 1024)
    else {
        return (Status::Invalid, Some("invalid_media_png"));
    };
    if reader.next_frame(&mut vec![0u8; len]).is_err() || reader.finish().is_err() {
        return (Status::Invalid, Some("invalid_media_png"));
    }
    (Status::ValidatedPng, None)
}

fn percent_once(value: &str) -> Option<String> {
    let mut decoded = Vec::with_capacity(value.len());
    let mut bytes = value.as_bytes().iter().copied();
    while let Some(byte) = bytes.next() {
        decoded.push(if byte == b'%' {
            let high = char::from(bytes.next()?).to_digit(16)? as u8;
            let low = char::from(bytes.next()?).to_digit(16)? as u8;
            high * 16 + low
        } else {
            byte
        });
    }
    String::from_utf8(decoded).ok()
}

fn url_key(raw: &str, source_origin: Option<&str>) -> Result<String, &'static str> {
    if raw.len() > 3136 || raw.bytes().any(|b| !b.is_ascii_graphic() || b == b'\\') {
        return Err(ISSUE_UNSAFE);
    }
    let path = if raw.starts_with("https://") || raw.starts_with("http://") {
        source_origin
            .and_then(|origin| raw.strip_prefix(origin))
            .filter(|rest| rest.starts_with('/') && !rest.starts_with("//"))
            .ok_or(ISSUE_ORIGIN)?
    } else {
        raw
    };
    let key = path
        .strip_prefix("/images/")
        .or_else(|| path.strip_prefix("/api/image?key="))
        .and_then(percent_once)
        .filter(|key| valid_key(key))
        .ok_or(ISSUE_UNSAFE)?;
    Ok(key)
}

fn record(key: String) -> (String, BTreeSet<String>) {
    let original = parent(&key).to_owned();
    let derivatives = if original != key {
        BTreeSet::from([key])
    } else {
        BTreeSet::new()
    };
    (original, derivatives)
}

fn entities(value: &str) -> Option<String> {
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    while let Some((before, after)) = rest.split_once('&') {
        let (name, next) = after.split_once(';')?;
        out.push_str(before);
        let ch = match name {
            "amp" => '&',
            "quot" => '"',
            "apos" => '\'',
            "lt" => '<',
            "gt" => '>',
            _ => {
                let n = name.strip_prefix('#')?;
                let code = if let Some(hex) = n.strip_prefix('x').or_else(|| n.strip_prefix('X')) {
                    u32::from_str_radix(hex, 16).ok()?
                } else {
                    n.parse::<u32>().ok()?
                };
                char::from_u32(code)?
            }
        };
        out.push(ch);
        rest = next;
    }
    out.push_str(rest);
    Some(out)
}

fn attributes(tag: &str) -> Option<BTreeMap<&str, &str>> {
    let mut rest = tag.trim().strip_prefix("<img")?;
    if !rest.as_bytes().first()?.is_ascii_whitespace() {
        return None;
    }
    let mut attrs = BTreeMap::new();
    loop {
        rest = rest.trim_start_matches(char::is_whitespace);
        if matches!(rest, ">" | "/>") {
            return Some(attrs);
        }
        let size = rest
            .bytes()
            .take_while(|b| b.is_ascii_lowercase() || *b == b'-')
            .count();
        let name = rest.get(..size)?;
        if !matches!(
            name,
            "src" | "alt" | "width" | "height" | "srcset" | "sizes" | "data-full-src"
        ) {
            return None;
        }
        let quoted = rest
            .get(size..)?
            .trim_start()
            .strip_prefix('=')?
            .trim_start();
        let quote = quoted.chars().next()?;
        if !matches!(quote, '"' | '\'') {
            return None;
        }
        let (value, remaining) = quoted.get(1..)?.split_once(quote)?;
        if value.chars().any(char::is_control) || attrs.insert(name, value).is_some() {
            return None;
        }
        if !remaining.starts_with(char::is_whitespace) && !matches!(remaining, ">" | "/>") {
            return None;
        }
        rest = remaining;
    }
}

fn width(value: &str) -> Option<u32> {
    value
        .bytes()
        .all(|b| b.is_ascii_digit())
        .then(|| value.parse::<u32>().ok())
        .flatten()
        .filter(|&n| n != 0 && n <= 100_000)
}

#[cfg(not(target_arch = "wasm32"))]
fn html_image(
    tag: &str,
    source_origin: Option<&str>,
) -> Result<(String, BTreeSet<String>), &'static str> {
    let attrs = attributes(tag).ok_or("unsupported_cloudink_image_html")?;
    html_image_attrs(&attrs, source_origin)
}

fn html_image_attrs(
    attrs: &BTreeMap<&str, &str>,
    source_origin: Option<&str>,
) -> Result<(String, BTreeSet<String>), &'static str> {
    for name in ["width", "height"] {
        if attrs.get(name).is_some_and(|value| width(value).is_none()) {
            return Err("unsupported_cloudink_image_html");
        }
    }
    if attrs.get("sizes").is_some_and(|&v| v != CLOUDINK_SIZES) {
        return Err("unsupported_cloudink_image_html");
    }
    let url = |value: &str| url_key(&entities(value).ok_or(ISSUE_UNSAFE)?, source_origin);
    let src = url(attrs.get("src").ok_or(ISSUE_UNSAFE)?)?;
    let (original, mut variants) = record(src);
    if let Some(full) = attrs.get("data-full-src") {
        let full = url(full)?;
        if full != original {
            return Err("media_image_family_mismatch");
        }
    }
    if let Some(srcset) = attrs.get("srcset") {
        let srcset = entities(srcset).ok_or(ISSUE_UNSAFE)?;
        let mut widths = BTreeSet::new();
        for (index, candidate) in srcset.split(',').enumerate() {
            if index >= 4 {
                return Err("unsupported_cloudink_image_html");
            }
            let mut parts = candidate.split_ascii_whitespace();
            let candidate = url_key(parts.next().ok_or(ISSUE_UNSAFE)?, source_origin)?;
            let size = parts
                .next()
                .and_then(|p| p.strip_suffix('w'))
                .and_then(width)
                .filter(|size| widths.insert(*size))
                .ok_or("unsupported_cloudink_image_html")?;
            if parts.next().is_some()
                || parent(&candidate) != original
                || variant(&candidate).is_some_and(|(_, preset)| preset != size)
            {
                return Err("media_image_family_mismatch");
            }
            if candidate != original {
                variants.insert(candidate);
            }
        }
    }
    Ok((original, variants))
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn markdown(body: &str, source_origin: Option<&str>) -> Scan {
    let mut scan = Scan::new();
    for event in Parser::new_ext(body, parse_options()) {
        match event {
            Event::Start(Tag::Image { dest_url, .. }) => {
                if !scan.event() {
                    break;
                }
                scan.add(url_key(&dest_url, source_origin).map(record));
            }
            Event::Html(html) | Event::InlineHtml(html) => {
                if !scan.event() {
                    break;
                }
                if html.trim_start().starts_with("<img") {
                    scan.add(html_image(&html, source_origin));
                } else {
                    scan.issues.insert("raw_html_not_mapped");
                }
            }
            _ => {}
        }
    }
    scan
}

const ISSUE_UNRESOLVED: &str = "unresolved_cloudink_markdown_image";
#[cfg(not(target_arch = "wasm32"))]
const ISSUE_ORIGINAL: &str = "missing_verified_original_media";
const ISSUE_WIRE: &str = "invalid_native_media_id";
const ISSUE_CONTEXT: &str = "image_rewrite_changed_markdown_context";
const BROKEN_MARKER: &str = "urn:imaginarium:unresolved-cloudink-image";

fn parse_options() -> Options {
    Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_HEADING_ATTRIBUTES
}

fn native_image_path(wire: &str) -> Result<String, &'static str> {
    let id = |key: &str| {
        key.len() == 32
            && key
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    };
    if id(wire) {
        return Ok(format!("/studio/media/{wire}.png"));
    }
    if wire
        .split_once('.')
        .is_some_and(|(key, ext)| id(key) && matches!(ext, "jpg" | "webp" | "gif"))
    {
        Ok(format!("/studio/media/{wire}"))
    } else {
        Err(ISSUE_WIRE)
    }
}

#[derive(Debug, PartialEq)]
struct MarkdownImage {
    url: String,
    alt: String,
    title: String,
}

impl MarkdownImage {
    fn serialized(&self) -> String {
        // Entity-encode ASCII punctuation before placing plain alt/title back
        // into Markdown. This keeps labels from becoming markup (including
        // pipes in tables, brackets, quotes, or angle brackets).
        let literal = |value: &str| {
            use std::fmt::Write;
            let mut safe = String::with_capacity(value.len());
            for ch in value.chars() {
                if ch.is_ascii_punctuation() || ch.is_control() {
                    let _ = write!(safe, "&#{};", u32::from(ch));
                } else {
                    safe.push(ch);
                }
            }
            safe
        };
        if self.title.is_empty() {
            format!("![{}]({})", literal(&self.alt), self.url)
        } else {
            format!(
                "![{}]({} \"{}\")",
                literal(&self.alt),
                self.url,
                literal(&self.title)
            )
        }
    }
}

struct ImagePatch {
    span: Range<usize>,
    image: MarkdownImage,
}

// Match the reader's plain accessible alt text, not source Markdown styling.
// Nested image nodes do not represent independent rendered images and are
// deliberately rejected rather than granting access to a second source.
fn image_alt<'a>(
    events: &mut impl Iterator<Item = (Event<'a>, Range<usize>)>,
    reject_html: bool,
) -> Result<String, &'static str> {
    let mut out = String::new();
    for (event, _) in events {
        match event {
            Event::End(TagEnd::Image) => return Ok(out),
            Event::Start(Tag::Image { .. }) => return Err("ambiguous_nested_markdown_image"),
            Event::Html(_) | Event::InlineHtml(_) if reject_html => {
                return Err("ambiguous_nested_markdown_image");
            }
            Event::Text(text) | Event::Code(text) | Event::InlineHtml(text) => out.push_str(&text),
            Event::SoftBreak | Event::HardBreak | Event::Rule => out.push(' '),
            Event::InlineMath(text) => {
                out.push('$');
                out.push_str(&text);
                out.push('$');
            }
            Event::DisplayMath(text) => {
                out.push_str("$$");
                out.push_str(&text);
                out.push_str("$$");
            }
            Event::TaskListMarker(true) => out.push_str("[x]"),
            Event::TaskListMarker(false) => out.push_str("[ ]"),
            Event::FootnoteReference(_) => return Err(ISSUE_CONTEXT),
            _ => {}
        }
    }
    Err(ISSUE_CONTEXT)
}

fn confirm_rewrite(output: &str, patches: &[ImagePatch]) -> Result<(), &'static str> {
    let mut events = Parser::new_ext(output, parse_options()).into_offset_iter();
    let mut expected = patches.iter().map(|patch| &patch.image);
    while let Some((event, _)) = events.next() {
        match event {
            Event::Start(Tag::Image {
                dest_url, title, ..
            }) => {
                let found = MarkdownImage {
                    url: dest_url.into_string(),
                    alt: image_alt(&mut events, false)?,
                    title: title.into_string(),
                };
                if expected.next() != Some(&found) {
                    return Err(ISSUE_CONTEXT);
                }
            }
            Event::Html(raw) | Event::InlineHtml(raw) if !raw.trim().is_empty() => {
                return Err(ISSUE_CONTEXT);
            }
            _ => {}
        }
    }
    if expected.next().is_some() {
        return Err(ISSUE_CONTEXT);
    }
    Ok(())
}

/// Replace actual CloudInk inline/reference images and strictly recognized raw
/// img elements with native private-library Markdown. Keys in `originals` are
/// verified CloudInk original objects, never previews. The returned grants
/// identify only this document's active references; callers decide visibility.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn rewrite(
    body: &str,
    origin: Option<&str>,
    originals: &BTreeMap<String, String>,
) -> Result<(String, BTreeSet<String>), &'static str> {
    let mut grants = BTreeSet::new();
    let output = rewrite_images(body, origin, false, |original| {
        let wire = originals.get(original).ok_or(ISSUE_ORIGINAL)?;
        grants.insert(wire.clone());
        Ok(wire.clone())
    })?;
    Ok((output, grants))
}

const MAX_LEGACY_GRANTS: usize = 12;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LegacyGrant {
    pub(crate) key: String,
    pub(crate) format: ImageFormat,
}

/// A stable ID denotes the original byte object, not who may request it.
/// Document and published-site scopes must independently grant that object.
fn original_grant(original: &str) -> Result<(String, LegacyGrant), &'static str> {
    use sha2::{Digest, Sha256};
    use std::fmt::Write;

    let format = legacy_raster_format(original).ok_or("unsupported_cloudink_raster_original")?;
    let mut hash = Sha256::new();
    // Previously generated PNG paths remain byte-for-byte stable.
    hash.update(if format == ImageFormat::Png {
        b"imaginarium:cloudink-legacy-png:v1\0".as_slice()
    } else {
        b"imaginarium:cloudink-legacy-raster:v1\0".as_slice()
    });
    hash.update(original.as_bytes());
    let mut id = String::with_capacity(32);
    for byte in &hash.finalize()[..16] {
        write!(id, "{byte:02x}").expect("writing to a String cannot fail");
    }
    Ok((
        id,
        LegacyGrant {
            key: original.to_owned(),
            format,
        },
    ))
}

/// Obtain synthetic image destinations and their exact CloudInk object keys
/// from one source body. This certifies grammar only, not object existence,
/// image contents or public access. Serve only after checking the selected
/// active source again, then verifying the original bytes independently.
pub(crate) fn rewrite_legacy_raster(
    body: &str,
    origin: Option<&str>,
) -> Result<(String, BTreeMap<String, LegacyGrant>), &'static str> {
    // CloudInk accepts up to 1,000,000 UTF-16 units in an article body,
    // plus the Markdown separator from the published source envelope.
    if body.len() > 3_000_002 {
        return Err("cloudink_media_body_limit");
    }
    let mut grants: BTreeMap<String, LegacyGrant> = BTreeMap::new();
    let output = rewrite_images(body, origin, true, |original| {
        let (id, grant) = original_grant(original)?;
        let format = grant.format;
        if let Some(previous) = grants.get(&id) {
            if previous != &grant {
                return Err("cloudink_media_id_collision");
            }
        } else {
            if grants.len() >= MAX_LEGACY_GRANTS {
                return Err("cloudink_media_grant_limit");
            }
            grants.insert(id.clone(), grant);
        }
        if format == ImageFormat::Png {
            Ok(id)
        } else {
            Ok(format!("{id}.{}", format.ext()))
        }
    })?;
    Ok((output, grants))
}

/// Classify a normalized original object key, never an optimizer or icon derivative.
pub(crate) fn legacy_raster_format(key: &str) -> Option<ImageFormat> {
    if !valid_key(key) || variant(key).is_some() {
        return None;
    }
    let (stem, ext) = key.rsplit_once('.')?;
    let format = ImageFormat::from_ext(if ext == "jpeg" { "jpg" } else { ext })?;
    if let Some(hash) = stem.strip_prefix("uploads/sha256/") {
        return digest_shape(hash).then_some(format);
    }
    if key.starts_with("uploads/icons/") {
        return icon_digest(key).map(|_| format);
    }
    // Require an actual file stem on a legacy name, not the extension alone.
    (!stem.rsplit('/').next()?.is_empty()).then_some(format)
}

/// Do not trust the extension or stored metadata alone. Preserve the original
/// object as-is after bounded structural validation (plus PNG decoding) and
/// content-address validation for both modern upload namespaces.
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) fn inspect_legacy_raster(
    grant: &LegacyGrant,
    declared_mime: &str,
    bytes: &[u8],
) -> Option<ImageFormat> {
    use sha2::{Digest, Sha256};

    let format = legacy_raster_format(&grant.key)?;
    if format != grant.format
        || !format.accepts(declared_mime)
        || image_format::inspect(bytes) != Some(format)
    {
        return None;
    }
    let hash = format!("{:x}", Sha256::digest(bytes));
    let checked = status(&grant.key, bytes, &hash).0;
    match (format, checked) {
        (ImageFormat::Png, Status::ValidatedPng)
        | (ImageFormat::Jpeg | ImageFormat::Webp | ImageFormat::Gif, Status::SignatureOnly) => {
            Some(format)
        }
        _ => None,
    }
}

fn rewrite_images(
    body: &str,
    origin: Option<&str>,
    strict_legacy: bool,
    mut resolve: impl FnMut(&str) -> Result<String, &'static str>,
) -> Result<String, &'static str> {
    if origin.is_some_and(|value| !valid_origin(value)) {
        return Err(ISSUE_ORIGIN);
    }
    let mut patches = Vec::new();
    // Making broken references temporarily visible distinguishes unresolved
    // image syntax from ordinary [bracketed words] and escaped/code examples.
    // The temporary destination is never written into the output.
    let broken = |_: BrokenLink<'_>| Some((BROKEN_MARKER.into(), "".into()));
    let mut events = Parser::new_with_broken_link_callback(body, parse_options(), Some(broken))
        .into_offset_iter();
    while let Some((event, range)) = events.next() {
        let (span, original, alt, title) = match event {
            Event::Start(Tag::Image {
                dest_url, title, ..
            }) => {
                if dest_url.as_ref() == BROKEN_MARKER {
                    return Err(ISSUE_UNRESOLVED);
                }
                let original = record(url_key(&dest_url, origin)?).0;
                (
                    range,
                    original,
                    image_alt(&mut events, strict_legacy)?,
                    title.into_string(),
                )
            }
            Event::Html(raw) | Event::InlineHtml(raw) => {
                if raw.trim().is_empty() {
                    continue;
                }
                let original_source = body.get(range.clone()).ok_or(ISSUE_CONTEXT)?;
                let tag = original_source.trim_matches(|ch: char| ch.is_ascii_whitespace());
                if !tag.starts_with("<img") {
                    return Err("raw_html_not_mapped");
                }
                let attrs = attributes(tag).ok_or("unsupported_cloudink_image_html")?;
                let (original, _) = html_image_attrs(&attrs, origin)?;
                let alt = entities(attrs.get("alt").copied().unwrap_or_default())
                    .ok_or("invalid_cloudink_image_alt")?;
                let leading = original_source.len()
                    - original_source
                        .trim_start_matches(|ch: char| ch.is_ascii_whitespace())
                        .len();
                let start = range.start + leading;
                (start..start + tag.len(), original, alt, String::new())
            }
            _ => continue,
        };
        if patches.len() >= MAX_REFS {
            return Err("media_scan_limit");
        }
        if parent(&original) != original {
            return Err("media_image_family_mismatch");
        }
        // Reused reference titles and escaped punctuation can substantially
        // expand the serialised output. Bound label expansion on the Worker.
        if strict_legacy && alt.len() + title.len() > 4_096 {
            return Err("cloudink_media_label_limit");
        }
        let wire = resolve(&original)?;
        let image = MarkdownImage {
            url: native_image_path(&wire)?,
            alt,
            title,
        };
        patches.push(ImagePatch { span, image });
    }
    if patches.is_empty() {
        return Ok(body.to_owned());
    }
    let mut output = String::with_capacity(body.len());
    let mut previous = 0;
    for patch in &patches {
        output.push_str(body.get(previous..patch.span.start).ok_or(ISSUE_CONTEXT)?);
        output.push_str(&patch.image.serialized());
        previous = patch.span.end;
    }
    output.push_str(body.get(previous..).ok_or(ISSUE_CONTEXT)?);
    confirm_rewrite(&output, &patches)?;
    Ok(output)
}

#[cfg(test)]
mod rewrite_tests {
    use super::*;

    const PNG: &str = "0123456789abcdef0123456789abcdef";
    const JPEG: &str = "a123456789abcdef0123456789abcdef.jpg";
    const AV: &str = "b123456789abcdef0123456789abcdef.webp";

    fn library() -> BTreeMap<String, String> {
        BTreeMap::from([
            ("uploads/edge/photo.png".into(), PNG.into()),
            ("uploads/another.jpeg".into(), JPEG.into()),
            ("uploads/vectorized.webp".into(), AV.into()),
        ])
    }

    fn parsed_images(output: &str) -> Vec<MarkdownImage> {
        let mut events = Parser::new_ext(output, parse_options()).into_offset_iter();
        let mut images = Vec::new();
        while let Some((event, _)) = events.next() {
            if let Event::Start(Tag::Image {
                dest_url, title, ..
            }) = event
            {
                images.push(MarkdownImage {
                    url: dest_url.into_string(),
                    title: title.into_string(),
                    alt: image_alt(&mut events, false).unwrap(),
                });
            }
        }
        images
    }

    #[test]
    fn rewrites_inline_and_reference_uses_without_touching_surrounding_content() {
        let body = concat!(
            "> *Unchanged* and ![a **bold** &amp; `code`][pic] after.\n",
            "> Another ![second](/images/uploads/another.jpeg) here.\n\n",
            "Ordinary [unknown] and `![ignored](https://outside.example/a.png)`.\n\n",
            "[pic]: /api/image?key=uploads%2Fedge%2Fphoto.png \"an &quot;original&quot; title\"\n",
        );
        let (out, refs) = rewrite(body, None, &library()).unwrap();
        assert!(out.starts_with("> *Unchanged* and !["));
        assert!(out.contains(") after.\n> Another ![second]("));
        assert!(out.contains(
            ") here.\n\nOrdinary [unknown] and `![ignored](https://outside.example/a.png)`."
        ));
        assert!(out.ends_with(
            "[pic]: /api/image?key=uploads%2Fedge%2Fphoto.png \"an &quot;original&quot; title\"\n"
        ));
        assert_eq!(refs, BTreeSet::from([PNG.to_owned(), JPEG.to_owned()]));
        let images = parsed_images(&out);
        assert_eq!(
            images[0],
            MarkdownImage {
                url: format!("/studio/media/{PNG}.png"),
                alt: "a bold & code".into(),
                title: "an \"original\" title".into(),
            }
        );
        assert_eq!(images[1].url, format!("/studio/media/{JPEG}"));
    }

    #[test]
    fn maps_authored_html_family_to_verified_original_and_preserves_accessible_alt() {
        let body = concat!(
            "上文\r\n\r\n",
            "<img src=\"https://legacy.example/images/uploads/edge/photo.png.w1280.webp\" alt=\"雪 [图] &amp; &lt;春&gt; &#x1F642;\" ",
            "width=\"2048\" height=\"1024\" srcset=\"/images/uploads/edge/photo.png.w640.webp 640w, /images/uploads/edge/photo.png.w1280.webp 1280w, /images/uploads/edge/photo.png 2048w\" ",
            "sizes=\"(max-width: 759px) calc(100vw - 44px), 720px\" data-full-src=\"/api/image?key=uploads%2Fedge%2Fphoto.png\">\r\n\r\n",
            "后文内嵌 <img src=\"/images/uploads/vectorized.webp\" alt=\"原图\"> 保持本句。\r\n",
        );
        let (out, refs) = rewrite(body, Some("https://legacy.example"), &library()).unwrap();
        assert!(out.starts_with("上文\r\n\r\n!["));
        assert!(out.contains(")\r\n\r\n后文内嵌 !["));
        assert!(out.ends_with(") 保持本句。\r\n"));
        assert!(!out.contains("srcset=") && !out.contains("<img") && !out.contains(".w1280"));
        assert_eq!(refs, BTreeSet::from([PNG.to_owned(), AV.to_owned()]));
        let images = parsed_images(&out);
        assert_eq!(images[0].alt, "雪 [图] & <春> 🙂");
        assert_eq!(images[0].url, format!("/studio/media/{PNG}.png"));
        assert_eq!(images[1].url, format!("/studio/media/{AV}"));
    }

    #[test]
    fn rejects_missing_origins_ambiguous_references_and_unsafe_markup() {
        let lib = library();
        assert_eq!(
            rewrite("![test][missing]", None, &lib),
            Err(ISSUE_UNRESOLVED)
        );
        assert_eq!(
            rewrite(
                "![text](https://evil.example/images/uploads/edge/photo.png)",
                Some("https://legacy.example"),
                &lib
            ),
            Err(ISSUE_ORIGIN)
        );
        assert_eq!(
            rewrite(
                "![text](https://legacy.example/images/uploads/edge/photo.png)",
                None,
                &lib
            ),
            Err(ISSUE_ORIGIN)
        );
        assert_eq!(
            rewrite(
                "![text](/images/uploads/edge/photo.png)",
                Some("https://legacy.example/"),
                &lib
            ),
            Err(ISSUE_ORIGIN)
        );
        assert_eq!(
            rewrite(
                "![text](/api/image?key=uploads%252Fedge%252Fphoto.png)",
                None,
                &lib
            ),
            Err(ISSUE_UNSAFE)
        );
        assert_eq!(
            rewrite(
                "![text](/api/image?key=uploads%2Fedge%2Fphoto.png&key=x)",
                None,
                &lib
            ),
            Err(ISSUE_UNSAFE)
        );
        assert_eq!(
            rewrite(
                "![text](/images/uploads/edge/photo.png.w1280.webp)",
                None,
                &BTreeMap::from([(
                    "uploads/edge/photo.png.w1280.webp".to_owned(),
                    AV.to_owned()
                )])
            ),
            Err(ISSUE_ORIGINAL)
        );
        assert_eq!(
            rewrite(
                "![text](/images/uploads/edge/photo.png)",
                None,
                &BTreeMap::from([("uploads/edge/photo.png".to_owned(), format!("{PNG}.png"))])
            ),
            Err(ISSUE_WIRE)
        );
        assert_eq!(
            rewrite(
                "<img src=\"/images/uploads/edge/photo.png.w640.webp\" data-full-src=\"/images/uploads/another.jpeg\">",
                None,
                &lib
            ),
            Err("media_image_family_mismatch")
        );
        assert_eq!(
            rewrite(
                "<img src=\"/images/uploads/edge/photo.png\" srcset=\"/images/uploads/edge/photo.png.w640.webp 1280w\">",
                None,
                &lib
            ),
            Err("media_image_family_mismatch")
        );
        assert_eq!(
            rewrite(
                "<img src=\"/images/uploads/edge/photo.png\" onerror=\"ignored\">",
                None,
                &lib
            ),
            Err("unsupported_cloudink_image_html")
        );
        assert_eq!(
            rewrite(
                "<img src=\"/images/uploads/edge/photo.png\"><script>ignored</script>",
                None,
                &lib
            ),
            Err("raw_html_not_mapped")
        );
        assert_eq!(
            rewrite(
                "![outer ![nested](/images/uploads/another.jpeg)](/images/uploads/edge/photo.png)",
                None,
                &lib
            ),
            Err("ambiguous_nested_markdown_image")
        );
    }

    #[test]
    fn ignores_code_tracks_unique_grants_and_bounds_replacements() {
        let body = "`![literal][unknown]`\n\n```html\n<img src=\"ignored\">\n```\n";
        assert_eq!(
            rewrite(body, None, &BTreeMap::new()).unwrap(),
            (body.to_owned(), BTreeSet::new())
        );
        let twouses = "![same](/images/uploads/edge/photo.png.w640.webp) ![again](/images/uploads/edge/photo.png)";
        let (out, grants) = rewrite(twouses, None, &library()).unwrap();
        assert_eq!(grants, BTreeSet::from([PNG.to_owned()]));
        assert_eq!(parsed_images(&out).len(), 2);
        let excessive = "![text](/images/uploads/edge/photo.png)\n\n".repeat(MAX_REFS + 1);
        assert_eq!(
            rewrite(&excessive, None, &library()),
            Err("media_scan_limit")
        );
    }

    #[test]
    fn legacy_png_normalizes_url_forms_and_grants_original_not_derivative() {
        let body = concat!(
            "![引用][src] ![直接](/images/uploads/edge/photo.png)\n\n",
            "<img src=\"https://legacy.example/images/uploads/edge/photo.png.w1280.webp\" ",
            "alt=\"图 &amp; 雪\" srcset=\"/images/uploads/edge/photo.png.w640.webp 640w, ",
            "/images/uploads/edge/photo.png 2048w\" ",
            "sizes=\"(max-width: 759px) calc(100vw - 44px), 720px\" ",
            "data-full-src=\"/api/image?key=uploads%2Fedge%2Fphoto.png\">\n\n",
            "[src]: /api/image?key=uploads%2fedge%2fphoto.png \"图片标题\"\n",
        );
        let (output, grants) = rewrite_legacy_raster(body, Some("https://legacy.example")).unwrap();
        let id = "10a433cb2f9ea1ee240a671d87f8a9c3";
        assert_eq!(
            grants,
            BTreeMap::from([(
                id.to_owned(),
                LegacyGrant {
                    key: "uploads/edge/photo.png".to_owned(),
                    format: ImageFormat::Png,
                }
            )])
        );
        assert_eq!(parsed_images(&output).len(), 3);
        assert!(
            parsed_images(&output)
                .iter()
                .all(|image| { image.url == format!("/studio/media/{id}.png") })
        );
        assert_eq!(parsed_images(&output)[0].title, "图片标题");
        assert_eq!(parsed_images(&output)[2].alt, "图 & 雪");
        assert!(!output.contains("<img") && !output.contains(".w1280.webp"));

        let other = "![a](/images/uploads/Edge/photo.png)";
        let (_, other_grants) = rewrite_legacy_raster(other, None).unwrap();
        assert!(
            !other_grants.contains_key(id),
            "R2 key case must not be folded"
        );
        assert_eq!(
            other_grants.values().next().unwrap().key,
            "uploads/Edge/photo.png"
        );
    }

    #[test]
    fn legacy_raster_rejects_unsafe_unsupported_and_ambiguous_references() {
        let hash = "1".repeat(64);
        let wrong_hash = "A".repeat(64);
        for key in [
            format!("uploads/sha256/{hash}.png"),
            format!("uploads/icons/{hash}.png"),
            "uploads/legacy-2024/old_name.png".into(),
        ] {
            assert_eq!(legacy_raster_format(&key), Some(ImageFormat::Png), "{key}");
        }
        for key in [
            format!("uploads/sha256/{wrong_hash}.png"),
            format!("uploads/icons/{hash}-180.png"),
            format!("uploads/sha256/{hash}.avif"),
            "uploads/legacy/photo.svg".into(),
            "uploads/legacy/photo.png.w640.webp".into(),
            "uploads/legacy/../photo.png".into(),
            "uploads/legacy//photo.png".into(),
        ] {
            assert_eq!(legacy_raster_format(&key), None, "{key}");
        }
        for bad in [
            "![missing][not-defined]",
            "![x](//legacy.example/images/uploads/edge/photo.png)",
            "![x](https://other.example/images/uploads/edge/photo.png)",
            "![x](/api/image?key=uploads%252Fedge%252Fphoto.png)",
            "![x](/api/image?key=uploads%2Fedge%2F%2E%2E%2Fphoto.png)",
            "![x](/api/image?key=uploads%2Fedge%2Fphoto.png&key=duplicate)",
            "![x](/images/uploads/sha256/not-a-hash.png)",
            "![x](/images/uploads/old/photo.avif.w1280.webp)",
            "![x](/images/uploads/old/photo.png.w640.webp.w1280.webp)",
            "![x ![nested](/images/uploads/b.png)](/images/uploads/a.png)",
            "![x <img src='/images/uploads/b.png'>](/images/uploads/a.png)",
            "<img src='/images/uploads/a.png' onclick='bogus()'>",
            "<img src='/images/uploads/a.png.w640.webp' data-full-src='/images/uploads/b.png'>",
            "<img src='/images/uploads/a.png' srcset='/images/uploads/a.png.w640.webp 1280w'>",
            "<img src='/images/uploads/a.png'><div>other markup</div>",
        ] {
            assert!(
                rewrite_legacy_raster(bad, Some("https://legacy.example")).is_err(),
                "{bad}"
            );
        }
    }

    #[test]
    fn legacy_raster_caps_distinct_grants_and_label_expansion() {
        let bodies = |count| {
            (0..count)
                .map(|n| format!("![image](/images/uploads/legacy/{n}.png)\n\n"))
                .collect::<String>()
        };
        let at_limit = bodies(MAX_LEGACY_GRANTS);
        let mut duplicated = at_limit.clone();
        duplicated.push_str("![preview](/images/uploads/legacy/0.png.w640.webp)");
        assert_eq!(
            rewrite_legacy_raster(&duplicated, None).unwrap().1.len(),
            12
        );
        assert_eq!(
            rewrite_legacy_raster(&bodies(MAX_LEGACY_GRANTS + 1), None),
            Err("cloudink_media_grant_limit")
        );
        let large_title = format!(
            "![label][media]\n\n[media]: /images/uploads/a.png \"{}\"\n",
            "?".repeat(4_096)
        );
        assert_eq!(
            rewrite_legacy_raster(&large_title, None),
            Err("cloudink_media_label_limit")
        );
        let huge = "x".repeat(3_000_003);
        assert_eq!(
            rewrite_legacy_raster(&huge, None),
            Err("cloudink_media_body_limit")
        );
    }

    #[test]
    fn legacy_raster_rewrites_all_supported_originals_to_canonical_extensions() {
        let body = concat!(
            "![JPG](/images/uploads/old/original.jpeg.w1280.webp) ",
            "![WebP](/images/uploads/old/static.webp.w640.webp) ",
            "![GIF](/images/uploads/old/loop.gif)",
        );
        let (output, grants) = rewrite_legacy_raster(body, None).unwrap();
        assert_eq!(grants.len(), 3);
        for (image, (format, key)) in parsed_images(&output).iter().zip([
            (ImageFormat::Jpeg, "uploads/old/original.jpeg"),
            (ImageFormat::Webp, "uploads/old/static.webp"),
            (ImageFormat::Gif, "uploads/old/loop.gif"),
        ]) {
            let suffix = format!(".{}", format.ext());
            let id = image
                .url
                .strip_prefix("/studio/media/")
                .unwrap()
                .strip_suffix(&suffix)
                .unwrap();
            assert_eq!(id.len(), 32);
            assert_eq!(
                grants.get(id),
                Some(&LegacyGrant {
                    key: key.into(),
                    format
                })
            );
        }
    }

    #[test]
    fn legacy_raster_checks_format_mime_digest_size_and_full_object_shape() {
        use sha2::{Digest, Sha256};

        const GIF: &[u8] = b"GIF89a\x01\0\x01\0\x80\0\0\0\0\0\xff\xff\xff\x2c\0\0\0\0\x01\0\x01\0\0\x02\x02\x44\x01\0\x3b";
        let hash = format!("{:x}", Sha256::digest(GIF));
        let grant = LegacyGrant {
            key: format!("uploads/sha256/{hash}.gif"),
            format: ImageFormat::Gif,
        };
        assert_eq!(
            inspect_legacy_raster(&grant, "image/gif", GIF),
            Some(ImageFormat::Gif)
        );
        assert_eq!(
            inspect_legacy_raster(&grant, "application/octet-stream", GIF),
            Some(ImageFormat::Gif)
        );
        assert_eq!(inspect_legacy_raster(&grant, "image/jpeg", GIF), None);
        assert_eq!(
            inspect_legacy_raster(&grant, "", &GIF[..GIF.len() - 1]),
            None
        );
        assert_eq!(
            inspect_legacy_raster(&grant, "", &vec![0; image_format::MAX_FILE + 1]),
            None
        );
        let wrong_digest = LegacyGrant {
            key: format!("uploads/sha256/{}.gif", "a".repeat(64)),
            ..grant
        };
        assert_eq!(inspect_legacy_raster(&wrong_digest, "image/gif", GIF), None);
        let wrong_fmt = LegacyGrant {
            key: format!("uploads/icons/{hash}.webp"),
            format: ImageFormat::Webp,
        };
        assert_eq!(inspect_legacy_raster(&wrong_fmt, "image/webp", GIF), None);
    }
}
