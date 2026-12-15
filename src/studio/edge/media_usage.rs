//! One private reference graph per request, not a query per image. Current
//! pointers only: an abandoned body or an old snapshot is not a live link.
use std::collections::{BTreeMap, BTreeSet, HashMap};

use futures_util::{future::try_join_all, try_join};
use pulldown_cmark::{Event, Tag};
use worker::{Include, Result};

use super::{Studio, authors::Avatar, repository::invalid_object, site, site_icons};
use crate::{
    markdown,
    studio::model::Kind,
    studio_identifiers::{MediaRef, private_media, valid_id},
};

const DRAFTS: &str = "studio/v1/drafts/";
const GATES: &str = "studio/v1/publication/state/";
const AUTHORS: &str = "studio/v1/author-avatar/";

type Metadata = HashMap<String, String>;
pub(super) type Usage = BTreeMap<&'static str, usize>;
type Versions = BTreeMap<String, String>;

fn draft_images(text: &str) -> Result<Vec<String>> {
    if !text.contains("media") && !text.contains(['%', '&']) {
        return Ok(Vec::new());
    }
    markdown::check_source(text).map_err(|_| invalid_object())?;
    let mut images = BTreeSet::new();
    // Match the renderer (including reference definitions and entities).
    // A private path in an absolute URL also survives a change of site origin.
    for event in markdown::parser(text) {
        let Event::Start(Tag::Image { dest_url, .. } | Tag::Link { dest_url, .. }) = event else {
            continue;
        };
        let path = dest_url.split(['?', '#']).next().unwrap_or_default();
        let decoded = path
            .contains('%')
            .then(|| worker::js_sys::decode_uri_component(path).ok()?.as_string())
            .flatten();
        let path = decoded.as_deref().unwrap_or(path);
        if let Some((_, file)) = path.rsplit_once("/media/")
            && let Some(image) = MediaRef::parse(file)
        {
            images.insert(image.snapshot_key());
        }
    }
    Ok(images.into_iter().collect())
}

// The metadata travels in the same conditional PUT as its pointer. Explicit
// empty lists distinguish "no references" from an older or over-budget index.
pub(super) fn index(metadata: &mut Metadata, images: &[String]) {
    let used: usize = metadata.iter().map(|(k, v)| k.len() + v.len()).sum();
    if images.len() <= 32
        && let Ok(value) = serde_json::to_string(images)
        && used + value.len() + "image_refs".len() <= 1900
    {
        metadata.insert("image_refs".into(), value);
    }
}

pub(super) fn index_draft(metadata: &mut Metadata, text: &str) {
    if let Ok(images) = draft_images(text) {
        index(metadata, &images);
    }
}

#[derive(Default)]
pub(super) struct Scan {
    versions: Versions,
    files: HashMap<String, Usage>,
}

impl Scan {
    fn add(&mut self, label: &'static str, keys: &[String]) -> Result<()> {
        for key in keys {
            let file = MediaRef::from_snapshot_key(key)
                .ok_or_else(invalid_object)?
                .filename();
            *self
                .files
                .entry(file)
                .or_default()
                .entry(label)
                .or_default() += 1;
            if self.files.len() > 16384 {
                return Err(invalid_object());
            }
        }
        Ok(())
    }

    pub(super) fn usage(&self, file: &str) -> Usage {
        self.files.get(file).cloned().unwrap_or_default()
    }

    pub(super) fn used(&self, file: &str) -> bool {
        self.files.contains_key(file)
    }

    // A save in another tab can change the graph without touching this file.
    // Only rescan references on drift. Require the same roots on both reads;
    // a second concurrent change or any incomplete scan fails closed.
    pub(super) async fn still_free(&self, studio: &Studio, file: &str) -> Result<bool> {
        let latest = scan(studio, false).await?;
        if latest.versions == self.versions {
            return Ok(!self.used(file));
        }
        let current = read(studio).await?;
        if current.versions != latest.versions {
            return Err(invalid_object());
        }
        Ok(!current.used(file))
    }
}

pub(super) async fn read(studio: &Studio) -> Result<Scan> {
    scan(studio, true).await
}

async fn scan(studio: &Studio, full: bool) -> Result<Scan> {
    let (mut roots, draft, live) = try_join!(
        try_join_all([DRAFTS, GATES, AUTHORS].map(|prefix| list(studio, prefix, full))),
        site::gallery_settings(studio, false),
        site::gallery_settings(studio, true)
    )?;
    let mut scan = roots.pop().ok_or_else(invalid_object)?;
    for other in roots {
        scan.versions.extend(other.versions);
        for (file, usage) in other.files {
            scan.files.entry(file).or_default().extend(usage);
        }
    }
    let mut icons = HashMap::new();
    for (row, about, icon) in [
        (draft, "关于 · 草稿", "网站图标 · 草稿"),
        (live, "关于 · 已发布", "网站图标 · 已发布"),
    ] {
        let Some((etag, settings)) = row else {
            continue;
        };
        scan.versions.insert(about.into(), etag);
        if !full {
            continue;
        }
        scan.add(about, &draft_images(&settings.about)?)?;
        if let Some(id) = settings.icon_id {
            if !icons.contains_key(&id) {
                let original = studio
                    .data
                    .0
                    .head(site_icons::key(&id, "original.png"))
                    .await?
                    .ok_or_else(invalid_object)?;
                icons.insert(id.clone(), original.custom_metadata()?.remove("source"));
            }
            if let Some(source) = &icons[&id] {
                scan.add(
                    icon,
                    &[private_media(source)
                        .ok_or_else(invalid_object)?
                        .snapshot_key()],
                )?;
            }
        }
    }
    Ok(scan)
}

// Older pointers may lack indexes. Read their authoritative content within
// bounded work; any failed, malformed or partial scan disables removal.
async fn list(studio: &Studio, prefix: &'static str, full: bool) -> Result<Scan> {
    let mut scan = Scan::default();
    let mut cursor: Option<String> = None;
    let mut legacy = 0;
    let mut bytes = 0;
    for _ in 0..16 {
        let mut query = studio.data.0.list().prefix(prefix).limit(256);
        if full {
            query = query.include(vec![Include::CustomMetadata]);
        }
        if let Some(value) = &cursor {
            query = query.cursor(value.clone());
        }
        let page = query.execute().await?;
        for object in page.objects() {
            let key = object.key();
            if scan
                .versions
                .insert(key.clone(), object.version())
                .is_some()
            {
                return Err(invalid_object());
            }
            if !full {
                continue;
            }
            let relative = key.strip_prefix(prefix).ok_or_else(invalid_object)?;
            let mut meta = object.custom_metadata()?;
            if prefix == AUTHORS {
                let profile: Avatar = if let Some(row) = meta.remove("profile") {
                    serde_json::from_str(&row).map_err(|_| invalid_object())?
                } else {
                    legacy += 1;
                    studio
                        .data
                        .record(&key)
                        .await?
                        .ok_or_else(invalid_object)?
                        .1
                };
                // Removed bylines can still serve a historical article's avatar.
                if let Some(image) = profile.image {
                    scan.add("作者头像", &[image])?;
                }
            } else {
                let (segment, raw) = relative.split_once('/').ok_or_else(invalid_object)?;
                let kind = Kind::from_segment(segment).ok_or_else(invalid_object)?;
                let published = prefix == GATES;
                let id = if published {
                    match meta.get("visible").map(String::as_str) {
                        Some("0") => continue,
                        Some("1") => raw.strip_suffix(".json").ok_or_else(invalid_object)?,
                        _ => return Err(invalid_object()),
                    }
                } else {
                    raw
                };
                if !valid_id(id) {
                    return Err(invalid_object());
                }
                let images: Vec<String> = if let Some(json) = meta.remove("image_refs") {
                    serde_json::from_str(&json).map_err(|_| invalid_object())?
                } else {
                    legacy += 1;
                    if published {
                        let (_, snapshot) = studio
                            .data
                            .published(kind, id)
                            .await?
                            .ok_or_else(invalid_object)?;
                        bytes += snapshot.fields.markdown.len();
                        snapshot.images
                    } else {
                        let draft = studio
                            .data
                            .get(kind, id)
                            .await?
                            .ok_or_else(invalid_object)?;
                        bytes += draft.fields.markdown.len();
                        draft_images(&draft.fields.markdown)?
                    }
                };
                let label = match (kind, published) {
                    (Kind::Article, false) => "文章 · 草稿",
                    (Kind::Article, true) => "文章 · 已发布",
                    (Kind::Short, false) => "短记 · 草稿",
                    (Kind::Short, true) => "短记 · 已发布",
                };
                scan.add(label, &images)?;
            }
            if legacy > 96 || bytes > 8 * 1024 * 1024 {
                return Err(invalid_object());
            }
        }
        if !page.truncated() {
            return Ok(scan);
        }
        cursor = Some(
            page.cursor()
                .filter(|s| !s.is_empty() && Some(s) != cursor.as_ref())
                .ok_or_else(invalid_object)?,
        );
    }
    Err(invalid_object())
}
