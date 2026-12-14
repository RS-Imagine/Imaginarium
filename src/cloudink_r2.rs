//! Read-only key and envelope contracts from CloudInk 7823bfa. No bucket I/O.
use serde::{
    Deserialize, Deserializer,
    de::{Error, IgnoredAny, MapAccess, SeqAccess, Visitor},
};
use serde_json::{Map, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    ops::Deref,
};

pub(crate) const PUBLISHED_KEY: &str = "state/published.json";
// A published pointer can include up to 2,000 redirects and 750 page entries.
pub(crate) const MAX_POINTER_BYTES: usize = 1024 * 1024;
// CloudInk caps the serialized release at 16,000,000 bytes before writing it.
pub(crate) const MAX_RELEASE_BYTES: usize = 16_000_000;
// Above the possible published count per kind under the pinned 750-page limit.
const MAX_RELEASE_ITEMS_PER_KIND: usize = 3_000;

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct PublishedPointer {
    pub(crate) id: String,
    pub(crate) published_at: Option<String>,
    post_redirects: Option<BTreeMap<String, String>>,
}

impl PublishedPointer {
    pub(crate) fn release_key(&self) -> String {
        format!("releases/{}.json", self.id)
    }
}

pub(crate) fn parse_pointer(bytes: &[u8]) -> Result<Option<PublishedPointer>, &'static str> {
    #[derive(Deserialize)]
    struct Wire {
        id: Value,
        // The bootstrap pointer has no published_at.
        published_at: Option<String>,
        #[serde(rename = "postRedirects", default, deserialize_with = "redirect_map")]
        post_redirects: Option<BTreeMap<String, String>>,
    }

    if bytes.len() > MAX_POINTER_BYTES {
        return Err("CloudInk publication pointer is too large");
    }
    let wire: Wire =
        serde_json::from_slice(bytes).map_err(|_| "Invalid CloudInk publication pointer")?;
    let id = match wire.id {
        Value::String(id) if valid_release_id(&id) => id,
        // A null pointer id never authorizes any candidate, including publishing.
        Value::Null => return Ok(None),
        _ => return Err("Invalid CloudInk active release ID"),
    };
    if wire
        .published_at
        .as_deref()
        .is_some_and(|date| !timestamp(date))
    {
        return Err("Invalid CloudInk publication timestamp");
    }
    Ok(Some(PublishedPointer {
        id,
        published_at: wire.published_at,
        post_redirects: wire.post_redirects,
    }))
}

fn redirect_map<'de, D: Deserializer<'de>>(
    de: D,
) -> Result<Option<BTreeMap<String, String>>, D::Error> {
    struct Redirects;
    impl<'de> Visitor<'de> for Redirects {
        type Value = Option<BTreeMap<String, String>>;

        fn expecting(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
            out.write_str("CloudInk published post redirects")
        }

        fn visit_map<A: MapAccess<'de>>(self, mut fields: A) -> Result<Self::Value, A::Error> {
            let mut result = BTreeMap::new();
            while let Some((old, new)) = fields.next_entry::<String, String>()? {
                if result.len() >= 2_000
                    || old == new
                    || !valid_slug(&old)
                    || !valid_slug(&new)
                    || result.insert(old, new).is_some()
                {
                    return Err(A::Error::custom("invalid CloudInk post redirect"));
                }
            }
            Ok(Some(result))
        }
    }
    de.deserialize_map(Redirects)
}

#[derive(Debug, Deserialize)]
pub(crate) struct Release {
    schema_version: u32,
    pub(crate) id: String,
    pub(crate) created_at: String,
    // Active settings are opaque here; draft-site.json is a different object.
    pub(crate) site: PublishedSite,
    // Envelopes only: before rendering, verify front matter agrees with each key
    // and do not show sources with draft=true, as in CloudInk's release renderer.
    #[serde(deserialize_with = "markdown_map")]
    pub(crate) markdown_posts: BTreeMap<String, String>,
    #[serde(default, deserialize_with = "markdown_map")]
    pub(crate) markdown_shorts: BTreeMap<String, String>,
    pub(crate) about_markdown: Option<String>,
    // Set only by parse_release from the active pointer, never from its payload.
    #[serde(skip)]
    pub(crate) post_redirects: Option<BTreeMap<String, String>>,
}

/// Site metadata remains opaque to the ordinary reader. Keep enough
/// provenance for the media scope to reject settings that JSON's usual
/// last-one-wins map would otherwise make ambiguous.
#[derive(Debug)]
pub(crate) struct PublishedSite {
    fields: Value,
    avatars_ambiguous: bool,
    icon_ambiguous: bool,
}

impl Deref for PublishedSite {
    type Target = Value;

    fn deref(&self) -> &Self::Target {
        &self.fields
    }
}

impl PublishedSite {
    pub(crate) fn avatar_settings(&self) -> Option<&Map<String, Value>> {
        if self.avatars_ambiguous {
            return None;
        }
        self.get("authorAvatars")?.as_object()
    }

    pub(crate) fn icon_settings(&self) -> Option<(&str, Option<u64>)> {
        if self.icon_ambiguous {
            return None;
        }
        let key = self.get("siteIcon")?.as_str()?;
        let length = match self.get("siteIconSize") {
            None | Some(Value::Null) => None,
            Some(size) => Some(size.as_u64()?),
        };
        Some((key, length))
    }
}

impl<'de> Deserialize<'de> for PublishedSite {
    fn deserialize<D: Deserializer<'de>>(source: D) -> Result<Self, D::Error> {
        struct Settings;
        impl<'de> Visitor<'de> for Settings {
            type Value = PublishedSite;

            fn expecting(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
                out.write_str("an object of active CloudInk site settings")
            }

            fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Self::Value, M::Error> {
                let mut fields = Map::new();
                let mut avatars_ambiguous = false;
                let mut icon_ambiguous = false;
                while let Some(name) = map.next_key::<String>()? {
                    let value = if name == "authorAvatars" {
                        map.next_value::<AuthorAvatarMap>()?.0
                    } else {
                        map.next_value::<Value>()?
                    };
                    if fields.contains_key(&name) {
                        match name.as_str() {
                            "authorAvatars" | "author" => avatars_ambiguous = true,
                            "siteIcon" | "siteIconSize" => icon_ambiguous = true,
                            _ => {}
                        }
                    }
                    fields.insert(name, value);
                }
                Ok(PublishedSite {
                    fields: Value::Object(fields),
                    avatars_ambiguous,
                    icon_ambiguous,
                })
            }
        }
        source.deserialize_map(Settings)
    }
}

// Cap the settings inventory independently of the 16 MB release envelope.
// Duplicated exact identities are removed, not resolved by JSON order.
struct AuthorAvatarMap(Value);
impl<'de> Deserialize<'de> for AuthorAvatarMap {
    fn deserialize<D: Deserializer<'de>>(source: D) -> Result<Self, D::Error> {
        struct Avatars;
        impl<'de> Visitor<'de> for Avatars {
            type Value = AuthorAvatarMap;

            fn expecting(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
                out.write_str("an object of CloudInk author avatars")
            }

            fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Self::Value, M::Error> {
                let mut settings = Map::new();
                let mut ambiguous = BTreeSet::new();
                let mut count = 0;
                while let Some(name) = map.next_key::<String>()? {
                    count += 1;
                    if count > 750 {
                        map.next_value::<IgnoredAny>()?;
                        while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                        return Ok(AuthorAvatarMap(Value::Null));
                    }
                    let value = map.next_value::<Value>()?;
                    if !ambiguous.contains(&name) && settings.insert(name.clone(), value).is_some()
                    {
                        settings.remove(&name);
                        ambiguous.insert(name);
                    }
                }
                Ok(AuthorAvatarMap(Value::Object(settings)))
            }

            fn visit_seq<S: SeqAccess<'de>>(self, mut seq: S) -> Result<Self::Value, S::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(AuthorAvatarMap(Value::Null))
            }
            fn visit_unit<E: Error>(self) -> Result<Self::Value, E> {
                Ok(AuthorAvatarMap(Value::Null))
            }
            fn visit_bool<E: Error>(self, _: bool) -> Result<Self::Value, E> {
                self.visit_unit()
            }
            fn visit_str<E: Error>(self, _: &str) -> Result<Self::Value, E> {
                self.visit_unit()
            }
            fn visit_u64<E: Error>(self, _: u64) -> Result<Self::Value, E> {
                self.visit_unit()
            }
            fn visit_i64<E: Error>(self, _: i64) -> Result<Self::Value, E> {
                self.visit_unit()
            }
            fn visit_f64<E: Error>(self, _: f64) -> Result<Self::Value, E> {
                self.visit_unit()
            }
        }
        source.deserialize_any(Avatars)
    }
}

pub(crate) fn parse_release(
    bytes: &[u8],
    pointer: &PublishedPointer,
) -> Result<Release, &'static str> {
    if bytes.len() > MAX_RELEASE_BYTES {
        return Err("CloudInk active release is too large");
    }
    let mut release: Release =
        serde_json::from_slice(bytes).map_err(|_| "Invalid CloudInk active release")?;
    if release.schema_version != 1 {
        return Err("Unsupported CloudInk release schema");
    }
    if release.id != pointer.id || !valid_release_id(&release.id) {
        return Err("CloudInk release does not match the active pointer");
    }
    if !timestamp(&release.created_at) || !release.site.is_object() {
        return Err("Invalid CloudInk active release metadata");
    }
    release.post_redirects = pointer.post_redirects.clone();
    Ok(release)
}

pub(crate) fn valid_release_id(id: &str) -> bool {
    // The pinned writer uses Crypto.randomUUID(). Require a canonical
    // lowercase UUID shape without assuming a version for older UUIDs.
    id.len() == 36
        && id.bytes().enumerate().all(|(at, byte)| {
            if matches!(at, 8 | 13 | 18 | 23) {
                byte == b'-'
            } else {
                byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)
            }
        })
}

fn timestamp(value: &str) -> bool {
    value.len() <= 35 && chrono::DateTime::parse_from_rfc3339(value).is_ok()
}

fn markdown_map<'de, D: Deserializer<'de>>(de: D) -> Result<BTreeMap<String, String>, D::Error> {
    struct Sources;
    impl<'de> Visitor<'de> for Sources {
        type Value = BTreeMap<String, String>;

        fn expecting(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
            out.write_str("a bounded object of CloudInk slugs and Markdown sources")
        }

        fn visit_map<A: MapAccess<'de>>(self, mut fields: A) -> Result<Self::Value, A::Error> {
            let mut result = BTreeMap::new();
            while let Some(slug) = fields.next_key::<String>()? {
                if result.len() >= MAX_RELEASE_ITEMS_PER_KIND || !valid_slug(&slug) {
                    return Err(A::Error::custom("invalid CloudInk Markdown source key"));
                }
                if result.contains_key(&slug) {
                    return Err(A::Error::custom("duplicate CloudInk Markdown source key"));
                }
                result.insert(slug, fields.next_value::<String>()?);
            }
            Ok(result)
        }
    }
    de.deserialize_map(Sources)
}

fn valid_slug(slug: &str) -> bool {
    (1..=100).contains(&slug.len())
        && slug
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DraftKind {
    Post,
    Short,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DraftKey<'a> {
    pub(crate) kind: DraftKind,
    pub(crate) slug: &'a str,
}

pub(crate) fn draft_key(key: &str) -> Option<DraftKey<'_>> {
    let (prefix, rest) = key.split_once('/')?;
    let kind = match prefix {
        "drafts" => DraftKind::Post,
        "shorts" => DraftKind::Short,
        _ => return None,
    };
    let slug = rest.strip_suffix(".md")?;
    valid_slug(slug).then_some(DraftKey { kind, slug })
}

pub(crate) fn is_tombstone(deleted: Option<&str>) -> bool {
    // The writer emits "true"; the original R2 reader treats any nonempty
    // customMetadata.deleted string as deleted. Do not infer from Markdown.
    deleted.is_some_and(|value| !value.is_empty())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum UploadKind {
    Original,
    Derivative,
}

/// Classify keys, not bytes, ownership, or public visibility. Never use this
/// alone to authorize reads of a CloudInk media object on a public route.
pub(crate) fn upload_key(key: &str) -> Option<UploadKind> {
    let path = key.strip_prefix("uploads/")?;
    if key.len() > 1024 {
        return None;
    }
    if let Some(name) = path.strip_prefix("icons/") {
        if let Some((hash, name)) = name.split_once('-') {
            return (digest(hash)
                && matches!(
                    name,
                    "180.png" | "192.png" | "512.png" | "512-maskable.png" | "favicon.ico"
                ))
            .then_some(UploadKind::Derivative);
        }
        let (hash, ext) = name.split_once('.')?;
        return (digest(hash) && (raster_ext(ext) || matches!(ext, "svg" | "ico")))
            .then_some(UploadKind::Original);
    }
    if let Some(parent) = image_derivative_parent(path).filter(|p| raster_original(p)) {
        // The optimizer cannot generate another variant from a variant.
        return (!image_derivative_parent(parent).is_some_and(raster_original))
            .then_some(UploadKind::Derivative);
    }
    // Legacy names with an optimized suffix but no valid parent remain
    // originals, matching CloudInk's parent_key behavior.
    raster_original(path).then_some(UploadKind::Original)
}

fn image_derivative_parent(path: &str) -> Option<&str> {
    [".w640.webp", ".w1280.webp", ".w1920.webp"]
        .into_iter()
        .find_map(|suffix| path.strip_suffix(suffix))
}

fn raster_original(path: &str) -> bool {
    let Some((stem, ext)) = path.rsplit_once('.') else {
        return false;
    };
    raster_ext(ext)
        && if let Some(hash) = stem.strip_prefix("sha256/") {
            digest(hash)
        } else {
            !stem.is_empty()
                && !path.split('/').any(|p| matches!(p, "" | "." | ".."))
                && stem
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'/' | b'-'))
        }
}

fn raster_ext(ext: &str) -> bool {
    matches!(ext, "jpg" | "jpeg" | "png" | "webp" | "gif" | "avif")
}

fn digest(input: &str) -> bool {
    input.len() == 64
        && input
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const ID: &str = "c2ce8a86-a40a-443c-b27f-598a9dac5275";
    const OTHER_ID: &str = "9c79d4b2-dd8c-4e1d-9496-0c7cdf4d5f30";
    const AT: &str = "2026-12-14T11:20:31.000Z";

    #[test]
    fn pointer_follows_only_active_uuid() {
        assert_eq!(PUBLISHED_KEY, "state/published.json");
        let boot = json!({"id": ID, "siteIcon": "", "clarityId": ""});
        let pointer = parse_pointer(boot.to_string().as_bytes()).unwrap().unwrap();
        assert_eq!(pointer.release_key(), format!("releases/{ID}.json"));
        assert_eq!(pointer.published_at, None);
        let live = json!({
            "id": ID, "publishing": OTHER_ID, "previous_ids": [OTHER_ID],
            "published_at": AT, "pages": {"index.html": "ignored"},
            "postRedirects": {"Old_POST": "new-post"},
        });
        let pointer = parse_pointer(live.to_string().as_bytes()).unwrap().unwrap();
        assert_eq!(pointer.id, ID);
        assert_eq!(pointer.published_at.as_deref(), Some(AT));
        assert_eq!(pointer.post_redirects.unwrap()["Old_POST"], "new-post");
        assert_eq!(
            parse_pointer(
                json!({"id": null, "publishing": OTHER_ID})
                    .to_string()
                    .as_bytes()
            ),
            Ok(None)
        );
        assert!(parse_pointer(br#"{"publishing":"other"}"#).is_err());
        assert!(parse_pointer(br#"{"id":"../../drafts/secret.md"}"#).is_err());
        assert!(parse_pointer(br#"{"id":null,"id":null}"#).is_err());
        assert!(parse_pointer(&vec![b' '; MAX_POINTER_BYTES + 1]).is_err());
        for redirects in [
            r#"{"old":"new","old":"other"}"#,
            r#"{"old":"../drafts/hidden"}"#,
            r#"{"old":"old"}"#,
            r#"{"old":1}"#,
        ] {
            assert!(
                parse_pointer(format!(r#"{{"id":"{ID}","postRedirects":{redirects}}}"#).as_bytes())
                    .is_err()
            );
        }
    }

    #[test]
    fn release_accepts_bootstrap_and_exact_active_content() {
        let pointer = parse_pointer(json!({"id": ID}).to_string().as_bytes())
            .unwrap()
            .unwrap();
        let mut body = json!({
            "schema_version": 1, "id": ID, "created_at": AT,
            "site": {"title": "Synthetic site"}, "markdown_posts": {},
        });
        let parse = |body: &Value| parse_release(body.to_string().as_bytes(), &pointer);
        let boot = parse(&body).unwrap();
        assert!(boot.markdown_shorts.is_empty());
        assert_eq!(boot.about_markdown, None);

        body["markdown_posts"] = json!({"Post_1": "Article\r\n正文"});
        body["markdown_shorts"] = json!({"minute": "2025-06-07 00:02"});
        body["about_markdown"] = json!("About\n");
        let live = parse(&body).unwrap();
        assert_eq!(live.id, ID);
        assert_eq!(live.created_at, AT);
        assert_eq!(live.site["title"], "Synthetic site");
        assert_eq!(live.markdown_posts["Post_1"], "Article\r\n正文");
        assert_eq!(live.markdown_shorts["minute"], "2025-06-07 00:02");
        assert_eq!(live.about_markdown.as_deref(), Some("About\n"));
        body["id"] = json!(OTHER_ID);
        assert!(parse(&body).is_err());
        body["id"] = json!(ID);
        body["schema_version"] = json!(2);
        assert!(parse(&body).is_err());
        body["schema_version"] = json!(1);
        for invalid in [json!({"../private": "x"}), json!({"valid": {}}), json!([])] {
            body["markdown_posts"] = invalid;
            assert!(parse(&body).is_err());
        }
        let too_many: BTreeMap<_, _> = (0..=MAX_RELEASE_ITEMS_PER_KIND)
            .map(|id| (id.to_string(), "x"))
            .collect();
        body["markdown_posts"] = json!(too_many);
        assert!(parse(&body).is_err());
        let duplicate = format!(
            r#"{{"schema_version":1,"id":"{ID}","created_at":"{AT}","site":{{}},"markdown_posts":{{"x":"a","x":"b"}}}}"#
        );
        assert!(parse_release(duplicate.as_bytes(), &pointer).is_err());
        assert!(parse_release(&vec![b' '; MAX_RELEASE_BYTES + 1], &pointer).is_err());
    }

    #[test]
    fn only_top_level_markdown_keys_and_native_tombstone_semantics() {
        assert_eq!(
            draft_key("drafts/Article_1.md"),
            Some(DraftKey {
                kind: DraftKind::Post,
                slug: "Article_1"
            })
        );
        assert_eq!(
            draft_key("shorts/2024-05-03.md"),
            Some(DraftKey {
                kind: DraftKind::Short,
                slug: "2024-05-03"
            })
        );
        for bad in [
            "draft-site.json",
            "drafts/a/b.md",
            "drafts/.md",
            "drafts/../secret.md",
            "drafts/x.MD",
            "drafts/文.md",
            "shorts/x.md.bak",
            "releases/article.md",
        ] {
            assert_eq!(draft_key(bad), None, "{bad}");
        }
        assert!(is_tombstone(Some("true")));
        assert!(is_tombstone(Some("false")));
        assert!(!is_tombstone(Some("")));
        assert!(!is_tombstone(None));
    }

    #[test]
    fn classify_legacy_content_addressed_and_icon_objects() {
        let hash = "ab".repeat(32);
        for key in [
            "uploads/legacy/folder/old.photo.JPEG.jpeg".to_owned(),
            format!("uploads/sha256/{hash}.avif"),
            format!("uploads/icons/{hash}.svg"),
            format!("uploads/icons/{hash}.ico"),
        ] {
            assert_eq!(upload_key(&key), Some(UploadKind::Original), "{key}");
        }
        for key in [
            "uploads/legacy/folder/original.jpeg.w640.webp".to_owned(),
            format!("uploads/sha256/{hash}.webp.w1280.webp"),
            format!("uploads/sha256/{hash}.png.w1920.webp"),
            format!("uploads/icons/{hash}-512-maskable.png"),
            format!("uploads/icons/{hash}-favicon.ico"),
        ] {
            assert_eq!(upload_key(&key), Some(UploadKind::Derivative), "{key}");
        }
        for key in [
            "uploads/legacy/../x.png".to_owned(),
            "uploads//x.png".to_owned(),
            "uploads/legacy/a.png.w640.webp.w1280.webp".to_owned(),
            "uploads/x.png?key=y.png".to_owned(),
            "uploads/site.svg".to_owned(),
            "uploads/sha256/fake.png".to_owned(),
            "uploads/icons/not-a-hash.svg".to_owned(),
            format!("uploads/sha256/{hash}.png.w720.webp"),
            format!("uploads/icons/{hash}-300.png"),
        ] {
            assert_eq!(upload_key(&key), None, "{key}");
        }
    }
}
