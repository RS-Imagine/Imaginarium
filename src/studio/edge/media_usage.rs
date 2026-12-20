//! One private reference graph per request, not a query per image. Current
//! pointers only: an abandoned body or an old snapshot is not a live link.
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    rc::Rc,
};

use futures_util::{future::try_join_all, try_join};
use pulldown_cmark::{Event, Tag};
use worker::{Include, Object, Result};

use super::{
    Studio,
    authors::Avatar,
    random_hex,
    repository::{Repository, absent, encode, invalid_object},
    site, site_icons,
};
use crate::{
    markdown,
    studio::model::Kind,
    studio_identifiers::{MediaRef, private_media, valid_id},
};

const DRAFTS: &str = "studio/v1/drafts/";
const GATES: &str = "studio/v1/publication/state/";
const AUTHORS: &str = "studio/v1/author-avatar/";

type Metadata = HashMap<String, String>;
pub(super) const INDEX_METADATA_BUDGET: usize = 1900;
/// Titles are private metadata, shared across an article's references.
#[derive(Clone)]
pub(super) struct ArticleUsage {
    pub(super) id: String,
    pub(super) title: String,
    pub(super) published: bool,
}

#[derive(Clone, Default)]
pub(super) struct Usage {
    pub(super) articles: Vec<Rc<ArticleUsage>>,
    pub(super) other: BTreeMap<&'static str, usize>,
}

impl Usage {
    pub(super) fn count(&self) -> usize {
        self.articles.len() + self.other.values().sum::<usize>()
    }

    pub(super) fn is_empty(&self) -> bool {
        self.articles.is_empty() && self.other.is_empty()
    }
}

enum Source {
    Article(Rc<ArticleUsage>),
    Other(&'static str),
}

// Coordinate concurrent mutations. The deletion intent stays registered until
// the current references are checked and the removal is acknowledged.
const WRITES: &str = "studio/v1/control/media/write/";
const DELETES: &str = "studio/v1/control/media/delete/";
const BUSY: &str =
    "图片正在变更，暂未提交。请稍后重试；若持续失败，请检查存储中的图片写入保护记录。";
pub(super) enum Commit {
    Saved,
    Conflict,
    Revoked,
    Image(&'static str),
}

pub(super) async fn register(repo: &Repository, prefix: &str, bytes: Vec<u8>) -> Result<String> {
    let key = format!("{prefix}{}", random_hex::<16>()?);
    repo.0
        .put(&key, bytes)
        .only_if(absent())
        .execute()
        .await?
        .ok_or_else(invalid_object)?;
    Ok(key)
}

pub(super) async fn release(repo: &Repository, key: &str) {
    // A lost acknowledgement must not turn a known committed CAS into a
    // failed save. Retrying is safe only for our own single-use nonce.
    if repo.0.delete(key).await.is_err() && repo.0.delete(key).await.is_err() {
        worker::console_warn!("Studio coordination cleanup failed; check studio/v1/control/");
    }
}

pub(super) async fn pending(repo: &Repository, prefix: &str) -> Result<Vec<String>> {
    let page = repo
        .0
        .list()
        .prefix(prefix.to_owned())
        .limit(64)
        .execute()
        .await?;
    if page.truncated() {
        return Err(invalid_object());
    }
    Ok(page.objects().into_iter().map(|row| row.key()).collect())
}

async fn available(repo: &Repository, refs: &References) -> Result<Option<&'static str>> {
    if refs.all.is_empty() {
        return Ok(None);
    }
    for key in pending(repo, DELETES).await? {
        let (id, nonce) = key
            .strip_prefix(DELETES)
            .and_then(|s| s.split_once('/'))
            .ok_or_else(invalid_object)?;
        if !valid_id(nonce) || MediaRef::from_snapshot_key(id).is_none() {
            return Err(invalid_object());
        }
        if refs.all.iter().any(|r| r == id) {
            return Ok(Some(BUSY));
        }
    }
    Ok(None)
}

impl Repository {
    // Called only for the authoritative pointer CAS (or rename), not staging
    // copies. A failed precheck/CAS is safe to unlock. Leave the intent in
    // place on an ambiguous PUT: that request could still commit at R2.
    pub(super) async fn commit_media(
        &self,
        refs: &References,
        token: &str,
        current: impl Future<Output = Result<bool>>,
        put: impl Future<Output = Result<Option<Object>>>,
    ) -> Result<Commit> {
        let intent = if refs.all.is_empty() {
            None
        } else {
            Some(register(self, WRITES, encode(&refs.all)?).await?)
        };
        let check = async {
            if let Some(reason) = available(self, refs).await? {
                return Ok(Some(Commit::Image(reason)));
            }
            let (session, valid) = try_join!(self.session(token), current)?;
            if session.is_none() {
                return Ok(Some(Commit::Revoked));
            }
            Ok((!valid).then_some(Commit::Conflict))
        }
        .await;
        let result = match check {
            Ok(Some(rejection)) => Ok(rejection),
            Err(error) => Err(error),
            Ok(None) => Ok(if put.await?.is_some() {
                Commit::Saved
            } else {
                Commit::Conflict
            }),
        };
        if let Some(key) = intent {
            release(self, &key).await;
        }
        result
    }
}

pub(super) async fn begin_delete(repo: &Repository, id: &str) -> Result<Option<String>> {
    let prefix = format!("{DELETES}{id}/");
    let guard = register(repo, &prefix, id.as_bytes().to_vec()).await?;
    let result = async {
        let guards = pending(repo, &prefix).await?;
        if guards.len() != 1 || guards[0] != guard {
            return Ok(false);
        }
        for key in pending(repo, WRITES).await? {
            if !key.strip_prefix(WRITES).is_some_and(valid_id) {
                return Err(invalid_object());
            }
            if let Some((_, refs)) = repo.record::<Vec<String>>(&key).await? {
                if refs.is_empty()
                    || refs
                        .iter()
                        .any(|r| MediaRef::from_snapshot_key(r).is_none())
                {
                    return Err(invalid_object());
                }
                if refs.iter().any(|r| r == id) {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }
    .await;
    if matches!(result, Ok(true)) {
        return Ok(Some(guard));
    }
    release(repo, &guard).await;
    result.map(|_| None)
}

#[derive(Default)]
pub(super) struct References {
    pub(super) all: Vec<String>,
}

impl References {
    pub(super) fn local(all: Vec<String>) -> Self {
        Self { all }
    }
    pub(super) fn add(&mut self, id: String) {
        if !self.all.contains(&id) {
            self.all.push(id);
        }
    }
}

pub(super) fn images(text: &str) -> Result<References> {
    if !text.contains("media") && !text.contains(['%', '&']) {
        return Ok(References::default());
    }
    markdown::check_source(text).map_err(|_| invalid_object())?;
    let mut all = BTreeSet::new();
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
            all.insert(image.snapshot_key());
        }
    }
    Ok(References {
        all: all.into_iter().collect(),
    })
}

// The metadata travels in the same conditional PUT as its pointer. Explicit
// empty lists distinguish "no references" from an older or over-budget index.
pub(super) fn index(metadata: &mut Metadata, images: &[String]) {
    let used: usize = metadata.iter().map(|(k, v)| k.len() + v.len()).sum();
    if let Ok(value) = serde_json::to_string(images)
        && used + value.len() + "image_refs".len() <= INDEX_METADATA_BUDGET
    {
        metadata.insert("image_refs".into(), value);
    }
}

pub(super) async fn icon_source(repo: &Repository, id: &str) -> Result<Option<String>> {
    let original = repo
        .0
        .head(site_icons::key(id, "original.png"))
        .await?
        .ok_or_else(invalid_object)?;
    original
        .custom_metadata()?
        .remove("source")
        .map(|source| {
            private_media(&source)
                .map(MediaRef::snapshot_key)
                .ok_or_else(invalid_object)
        })
        .transpose()
}

#[derive(Default)]
pub(super) struct Scan {
    files: HashMap<String, Usage>,
    pub(super) brand: site::Branding,
}

impl Scan {
    fn add(&mut self, source: Source, keys: &[String], only: Option<&str>) -> Result<()> {
        for key in keys {
            let image = MediaRef::from_snapshot_key(key).ok_or_else(invalid_object)?;
            // A delete needs definitive emptiness for only one file. Still
            // validate metadata even when it describes a different file.
            if only.is_some_and(|expected| expected != key) {
                continue;
            }
            let usage = self.files.entry(image.filename()).or_default();
            match &source {
                Source::Article(row) => usage.articles.push(row.clone()),
                Source::Other(label) => *usage.other.entry(label).or_default() += 1,
            }
            if self.files.len() > 16384 {
                return Err(invalid_object());
            }
        }
        Ok(())
    }

    pub(super) fn usage(&self, file: &str) -> Usage {
        let mut usage = self.files.get(file).cloned().unwrap_or_default();
        usage.articles.sort_unstable_by(|a, b| {
            a.title
                .cmp(&b.title)
                .then_with(|| a.id.cmp(&b.id))
                .then_with(|| b.published.cmp(&a.published))
        });
        usage
    }

    fn has_references(&self) -> bool {
        self.files.values().any(|usage| !usage.is_empty())
    }
}

pub(super) async fn read(studio: &Studio) -> Result<Scan> {
    scan(studio, None).await
}

pub(super) async fn referenced(studio: &Studio, image: MediaRef<'_>) -> Result<bool> {
    scan(studio, Some(&image.snapshot_key()))
        .await
        .map(|scan| scan.has_references())
}

async fn scan(studio: &Studio, only: Option<&str>) -> Result<Scan> {
    let (mut roots, draft, live) = try_join!(
        try_join_all([DRAFTS, GATES, AUTHORS].map(|prefix| list(studio, prefix, only))),
        site::gallery_settings(studio, false),
        site::gallery_settings(studio, true)
    )?;
    let mut scan = roots.pop().ok_or_else(invalid_object)?;
    scan.brand = site::Branding::from_settings(
        draft.as_ref().map(|(_, s)| s),
        live.as_ref().map(|(_, s)| s),
    );
    for other in roots {
        for (file, usage) in other.files {
            let entry = scan.files.entry(file).or_default();
            entry.articles.extend(usage.articles);
            // Different roots have disjoint source kinds.
            entry.other.extend(usage.other);
        }
    }
    let mut icons = HashMap::new();
    for (row, about, icon) in [
        (draft, "关于 · 草稿", "网站图标 · 草稿"),
        (live, "关于 · 已发布", "网站图标 · 已发布"),
    ] {
        let Some((_, settings)) = row else {
            continue;
        };
        scan.add(Source::Other(about), &images(&settings.about)?.all, only)?;
        if let Some(id) = settings.icon_id {
            if !icons.contains_key(&id) {
                let source = icon_source(&studio.data, &id).await?;
                icons.insert(id.clone(), source);
            }
            if let Some(source) = &icons[&id] {
                scan.add(Source::Other(icon), std::slice::from_ref(source), only)?;
            }
        }
    }
    Ok(scan)
}

// Older pointers may lack indexes. Read their authoritative content within
// bounded work; any failed, malformed or partial scan disables removal.
async fn list(studio: &Studio, prefix: &'static str, only: Option<&str>) -> Result<Scan> {
    let mut scan = Scan::default();
    let mut cursor: Option<String> = None;
    let mut seen = BTreeSet::new();
    let mut legacy = 0;
    let mut bytes = 0;
    for _ in 0..16 {
        let mut query = studio
            .data
            .0
            .list()
            .prefix(prefix)
            .limit(256)
            .include(vec![Include::CustomMetadata]);
        if let Some(value) = &cursor {
            query = query.cursor(value.clone());
        }
        let page = query.execute().await?;
        for object in page.objects() {
            let key = object.key();
            if !seen.insert(key.clone()) {
                return Err(invalid_object());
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
                    scan.add(Source::Other("作者头像"), &[image], only)?;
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
                let mut title = meta.remove("title");
                let refs: Vec<String> = if let Some(json) = meta.remove("image_refs") {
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
                        title = Some(snapshot.fields.title);
                        snapshot.images
                    } else {
                        let draft = studio
                            .data
                            .get(kind, id)
                            .await?
                            .ok_or_else(invalid_object)?;
                        bytes += draft.fields.markdown.len();
                        title = Some(draft.fields.title);
                        images(&draft.fields.markdown)?.all
                    }
                };
                let source = match (kind, published) {
                    (Kind::Article, _) => Source::Article(Rc::new(ArticleUsage {
                        id: id.to_owned(),
                        title: title
                            .filter(|value| !value.trim().is_empty())
                            .unwrap_or_else(|| "未命名文章".to_owned()),
                        published,
                    })),
                    (Kind::Short, false) => Source::Other("短记 · 草稿"),
                    (Kind::Short, true) => Source::Other("短记 · 已发布"),
                };
                scan.add(source, &refs, only)?;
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
