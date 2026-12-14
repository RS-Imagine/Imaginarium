//! CloudInk compatibility boundary: this adapter can only read a separately
//! configured legacy bucket. No arbitrary object key comes from the browser.
use dioxus::prelude::*;
use serde::Serialize;
use sha2::{Digest, Sha256};
use worker::{Bucket, Conditional, Env, Include, Object, Response, Result};

use crate::{
    cloudink_media::{self, LegacyGrant},
    cloudink_r2::{self, MAX_POINTER_BYTES, MAX_RELEASE_BYTES, PUBLISHED_KEY, UploadKind},
};

use super::{
    Studio,
    cloudink_attested::{Envelope, Row, digest_bytes_match},
    repository::Grant,
    screen_at,
};

pub(super) const PAGE: &str = "/studio/settings/cloudink-source";
const BINDING: &str = "CLOUDINK_SOURCE";
const ORIGIN_VAR: &str = "IMAGINARIUM_CLOUDINK_SOURCE_ORIGIN";
const MAX_DRAFT: u64 = 2 * 1024 * 1024;
const MAX_IMAGE: u64 = 10 * 1024 * 1024;
const PAGE_LIMIT: u32 = 256;
const PAGES: usize = 12;

pub(super) struct Source(Bucket, Option<String>);

pub(super) enum Failure {
    Uninitialized,
    Incomplete,
    Changed,
    TooLarge,
    Format,
    Storage,
}

impl From<worker::Error> for Failure {
    fn from(_: worker::Error) -> Self {
        Self::Storage
    }
}

pub(super) type ReadResult<T> = std::result::Result<T, Failure>;

pub(super) struct CapturedPublication {
    pub(super) active: cloudink_r2::Release,
    pub(super) pointer: Envelope,
    pub(super) release: Envelope,
}

#[derive(Serialize, PartialEq, Eq)]
pub(super) struct CapturedIdentity {
    pub(super) etag: String,
    pub(super) version: String,
    pub(super) length: u64,
}

#[derive(Default)]
struct Inventory {
    items: usize,
    skipped: usize,
    sample: Option<(String, String)>,
    complete: bool,
}

struct Audit {
    posts: usize,
    notes: usize,
    has_about: bool,
    post_drafts: Inventory,
    note_drafts: Inventory,
    images: Inventory,
    checked_draft: bool,
    checked_image: bool,
}

impl Source {
    pub(super) fn configured(env: &Env) -> Option<Self> {
        let origin = env
            .var(ORIGIN_VAR)
            .ok()
            .map(|value| value.to_string())
            .filter(|value| cloudink_media::valid_origin(value));
        env.bucket(BINDING).ok().map(|bucket| Self(bucket, origin))
    }

    pub(super) fn at_origin(env: &Env, origin: &str) -> Option<Self> {
        if !cloudink_media::valid_origin(origin) {
            return None;
        }
        env.bucket(BINDING)
            .ok()
            .map(|bucket| Self(bucket, Some(origin.to_owned())))
    }

    pub(super) fn origin(&self) -> Option<&str> {
        self.1.as_deref()
    }

    async fn object(&self, key: &str, limit: u64) -> ReadResult<Option<(String, Vec<u8>)>> {
        let Some(object) = self.0.get(key).execute().await? else {
            return Ok(None);
        };
        let etag = object.etag();
        let bytes = Self::object_bytes(&object, limit).await?;
        Ok(Some((etag, bytes)))
    }

    async fn object_bytes(object: &Object, limit: u64) -> ReadResult<Vec<u8>> {
        if object.size() > limit {
            return Err(Failure::TooLarge);
        }
        let bytes = object.body().ok_or(Failure::Storage)?.bytes().await?;
        if bytes.len() as u64 != object.size() {
            return Err(Failure::Incomplete);
        }
        Ok(bytes)
    }

    async fn inventory(&self, prefix: &str, draft: bool) -> ReadResult<Inventory> {
        let mut rows = Inventory::default();
        let mut cursor = None;
        for _ in 0..PAGES {
            let mut query = self.0.list().prefix(prefix).limit(PAGE_LIMIT);
            if draft {
                query = query.include(vec![Include::CustomMetadata]);
            }
            if let Some(cursor) = &cursor {
                query = query.cursor(cursor);
            }
            let batch = query.execute().await?;
            for object in batch.objects() {
                let key = object.key();
                let eligible = if draft {
                    if cloudink_r2::draft_key(&key).is_none() {
                        continue;
                    }
                    let metadata = object.custom_metadata()?;
                    !cloudink_r2::is_tombstone(metadata.get("deleted").map(String::as_str))
                } else {
                    match cloudink_r2::upload_key(&key) {
                        Some(UploadKind::Original) => true,
                        Some(UploadKind::Derivative) => false,
                        None => continue,
                    }
                };
                if !eligible {
                    rows.skipped += 1;
                    continue;
                }
                rows.items += 1;
                let max = if draft { MAX_DRAFT } else { MAX_IMAGE };
                if rows.sample.is_none() && (1..=max).contains(&object.size()) {
                    rows.sample = Some((key, object.etag()));
                }
            }
            if !batch.truncated() {
                rows.complete = true;
                break;
            }
            let next = batch.cursor().ok_or(Failure::Storage)?;
            if cursor.as_ref() == Some(&next) {
                return Err(Failure::Storage);
            }
            cursor = Some(next);
        }
        Ok(rows)
    }

    async fn check_sample(&self, row: Option<&(String, String)>, draft: bool) -> ReadResult<bool> {
        let Some((key, etag)) = row else {
            return Ok(false);
        };
        let max = if draft { MAX_DRAFT } else { MAX_IMAGE };
        let (read_etag, bytes) = self.object(key, max).await?.ok_or(Failure::Changed)?;
        if &read_etag != etag {
            return Err(Failure::Changed);
        }
        if draft {
            let source = std::str::from_utf8(&bytes).map_err(|_| Failure::Format)?;
            let source = source.strip_prefix('\u{feff}').unwrap_or(source);
            let mut lines = source.lines();
            if lines.next() != Some("+++") || !lines.any(|line| line == "+++") {
                return Err(Failure::Format);
            }
        }
        Ok(!bytes.is_empty())
    }

    async fn release_with_etag(&self) -> ReadResult<(String, cloudink_r2::Release)> {
        let (pointer_etag, pointer) = self
            .object(PUBLISHED_KEY, MAX_POINTER_BYTES as u64)
            .await?
            .ok_or(Failure::Uninitialized)?;
        let pointer = cloudink_r2::parse_pointer(&pointer)
            .map_err(|_| Failure::Format)?
            .ok_or(Failure::Uninitialized)?;
        let (_, source) = self
            .object(&pointer.release_key(), MAX_RELEASE_BYTES as u64)
            .await?
            .ok_or(Failure::Incomplete)?;
        let release = cloudink_r2::parse_release(&source, &pointer).map_err(|_| Failure::Format)?;
        Ok((pointer_etag, release))
    }

    async fn check_pointer(&self, pointer_etag: &str) -> ReadResult<()> {
        if self
            .0
            .head(PUBLISHED_KEY)
            .await?
            .as_ref()
            .map(Object::etag)
            .as_deref()
            != Some(pointer_etag)
        {
            return Err(Failure::Changed);
        }
        Ok(())
    }

    pub(super) async fn active_release(&self) -> ReadResult<cloudink_r2::Release> {
        let (etag, release) = self.release_with_etag().await?;
        self.check_pointer(&etag).await?;
        Ok(release)
    }

    pub(super) async fn capture_current(&self) -> ReadResult<CapturedPublication> {
        let (pointer, bytes) = self
            .capture_envelope(PUBLISHED_KEY, MAX_POINTER_BYTES as u64)
            .await?;
        let active = cloudink_r2::parse_pointer(&bytes)
            .map_err(|_| Failure::Format)?
            .ok_or(Failure::Uninitialized)?;
        let release_key = active.release_key();
        let (release, bytes) = self
            .capture_envelope(&release_key, MAX_RELEASE_BYTES as u64)
            .await?;
        let active = cloudink_r2::parse_release(&bytes, &active).map_err(|_| Failure::Format)?;
        self.check_attested_pointer(&pointer).await?;
        Ok(CapturedPublication {
            active,
            pointer,
            release,
        })
    }

    async fn capture_envelope(&self, key: &str, limit: u64) -> ReadResult<(Envelope, Vec<u8>)> {
        let object = self
            .0
            .get(key)
            .execute()
            .await?
            .ok_or(Failure::Incomplete)?;
        let identity = capture_identity(&object, key, limit)?;
        let bytes = Self::object_bytes(&object, limit).await?;
        let envelope = Envelope {
            key: key.to_owned(),
            etag: identity.etag,
            version: identity.version,
            length: identity.length,
            sha256: format!("{:x}", Sha256::digest(&bytes)),
        };
        Ok((envelope, bytes))
    }

    /// Metadata only. The caller re-derived this exact normalized original
    /// from a canonical document in the current captured publication.
    pub(super) async fn capture_original(
        &self,
        grant: &LegacyGrant,
    ) -> ReadResult<(CapturedIdentity, String)> {
        let key = &grant.key;
        if cloudink_r2::upload_key(key) != Some(UploadKind::Original)
            || cloudink_media::legacy_raster_format(key) != Some(grant.format)
        {
            return Err(Failure::Format);
        }
        let limit = if grant.format == crate::image_format::ImageFormat::Gif {
            crate::image_format::MAX_FILE as u64
        } else {
            MAX_IMAGE
        };
        let object = self.0.head(key).await?.ok_or(Failure::Incomplete)?;
        let identity = capture_identity(&object, key, limit)?;
        let mime = object.http_metadata().content_type.unwrap_or_default();
        if !grant.format.accepts(&mime) {
            return Err(Failure::Format);
        }
        Ok((identity, mime))
    }

    pub(super) async fn capture_exact_envelope(
        &self,
        captured: &CapturedPublication,
        pointer: bool,
    ) -> ReadResult<Vec<u8>> {
        if pointer {
            self.attested_envelope(PUBLISHED_KEY, &captured.pointer, MAX_POINTER_BYTES)
                .await
        } else {
            let key = format!("releases/{}.json", captured.active.id);
            self.attested_envelope(&key, &captured.release, MAX_RELEASE_BYTES)
                .await
        }
    }

    pub(super) async fn capture_exact_original(
        &self,
        grant: &LegacyGrant,
        observed: &CapturedIdentity,
        mime: &str,
    ) -> ReadResult<Object> {
        let key = &grant.key;
        if cloudink_r2::upload_key(key) != Some(UploadKind::Original)
            || cloudink_media::legacy_raster_format(key) != Some(grant.format)
        {
            return Err(Failure::Format);
        }
        let limit = if grant.format == crate::image_format::ImageFormat::Gif {
            crate::image_format::MAX_FILE as u64
        } else {
            MAX_IMAGE
        };
        let object = self
            .0
            .get(key)
            .only_if(only_etag(&observed.etag))
            .execute()
            .await?
            .ok_or(Failure::Changed)?;
        if capture_identity(&object, key, limit)? != *observed
            || object.body().is_none()
            || object
                .http_metadata()
                .content_type
                .as_deref()
                .unwrap_or_default()
                != mime
        {
            return Err(Failure::Changed);
        }
        Ok(object)
    }

    pub(super) async fn finish_capture(&self, captured: &CapturedPublication) -> ReadResult<()> {
        // Both objects must be the versions actually read above. Check the
        // authoritative pointer last; do not substitute a newer release.
        if !self
            .0
            .head(&captured.release.key)
            .await?
            .is_some_and(|object| captured.release.matches(&object))
        {
            return Err(Failure::Changed);
        }
        self.check_attested_pointer(&captured.pointer).await
    }

    // Used only by the separately configured attested reader. Neither an
    // unpinned object nor a report-supplied arbitrary R2 path is a fallback.
    pub(super) async fn attested_release(
        &self,
        expected_id: &str,
        pointer: &Envelope,
        release: &Envelope,
    ) -> ReadResult<cloudink_r2::Release> {
        if pointer.key != PUBLISHED_KEY {
            return Err(Failure::Format);
        }
        let bytes = self
            .attested_envelope(PUBLISHED_KEY, pointer, MAX_POINTER_BYTES)
            .await?;
        let active = cloudink_r2::parse_pointer(&bytes)
            .map_err(|_| Failure::Format)?
            .ok_or(Failure::Changed)?;
        if active.id != expected_id {
            return Err(Failure::Changed);
        }
        let key = active.release_key();
        if release.key != key {
            return Err(Failure::Format);
        }
        let bytes = self
            .attested_envelope(&key, release, MAX_RELEASE_BYTES)
            .await?;
        let release = cloudink_r2::parse_release(&bytes, &active).map_err(|_| Failure::Format)?;
        self.check_attested_pointer(pointer).await?;
        Ok(release)
    }

    async fn attested_envelope(
        &self,
        allowed_key: &str,
        envelope: &Envelope,
        limit: usize,
    ) -> ReadResult<Vec<u8>> {
        let object = self
            .0
            .get(allowed_key)
            .only_if(only_etag(&envelope.etag))
            .execute()
            .await?
            .ok_or(Failure::Changed)?;
        if !envelope.matches(&object) || object.body().is_none() {
            return Err(Failure::Changed);
        }
        let bytes = Self::object_bytes(&object, limit as u64).await?;
        if !digest_bytes_match(&Sha256::digest(&bytes), &envelope.sha256) {
            return Err(Failure::Changed);
        }
        Ok(bytes)
    }

    pub(super) async fn attested_original(
        &self,
        row: &Row,
        grant: &LegacyGrant,
    ) -> ReadResult<Object> {
        if !row.grants(grant) {
            return Err(Failure::Format);
        }
        let object = self
            .0
            .get(&grant.key)
            .only_if(only_etag(&row.etag))
            .execute()
            .await?
            .ok_or(Failure::Changed)?;
        // Cloudflare may return a metadata-only object on a failed condition.
        // Compare the actual returned object, including its opaque version:
        // even an overwrite with identical bytes can keep an ETag.
        if !row.matches(&object) || object.body().is_none() {
            return Err(Failure::Changed);
        }
        Ok(object)
    }

    pub(super) async fn check_attested_pointer(&self, pointer: &Envelope) -> ReadResult<()> {
        if pointer.key != PUBLISHED_KEY
            || !self
                .0
                .head(PUBLISHED_KEY)
                .await?
                .is_some_and(|object| pointer.matches(&object))
        {
            return Err(Failure::Changed);
        }
        Ok(())
    }

    pub(super) async fn check_attested_release_version(
        &self,
        active_id: &str,
        release: &Envelope,
    ) -> ReadResult<()> {
        if !cloudink_r2::valid_release_id(active_id) {
            return Err(Failure::Format);
        }
        let key = format!("releases/{active_id}.json");
        if key != release.key
            || !self
                .0
                .head(&key)
                .await?
                .is_some_and(|object| release.matches(&object))
        {
            return Err(Failure::Changed);
        }
        Ok(())
    }

    pub(super) async fn allowed_raster(
        &self,
        observed: &CapturedPublication,
        grant: &LegacyGrant,
    ) -> ReadResult<Vec<u8>> {
        let key = &grant.key;
        if cloudink_r2::upload_key(key) != Some(UploadKind::Original)
            || cloudink_media::legacy_raster_format(key) != Some(grant.format)
        {
            return Err(Failure::Format);
        }
        let object = self
            .0
            .get(key)
            .execute()
            .await?
            .ok_or(Failure::Incomplete)?;
        let metadata = object.http_metadata();
        let bytes = Self::object_bytes(&object, crate::image_format::MAX_FILE as u64).await?;
        let declared = metadata.content_type.as_deref().unwrap_or_default();
        if cloudink_media::inspect_legacy_raster(grant, declared, &bytes) != Some(grant.format) {
            return Err(Failure::Format);
        }
        // A matching release ID alone is insufficient: rewritten source
        // under that ID may have removed the reference. Use the same two
        // exact object versions from which the caller derived this grant.
        self.finish_capture(observed).await?;
        Ok(bytes)
    }

    async fn audit(&self) -> ReadResult<Audit> {
        let (pointer_etag, release) = self.release_with_etag().await?;
        let posts = release.markdown_posts.len();
        let notes = release.markdown_shorts.len();
        let has_about = release
            .about_markdown
            .as_deref()
            .is_some_and(|source| !source.trim().is_empty());
        drop(release);

        let post_drafts = self.inventory("drafts/", true).await?;
        let note_drafts = self.inventory("shorts/", true).await?;
        let images = self.inventory("uploads/", false).await?;
        let article_sample = self.check_sample(post_drafts.sample.as_ref(), true).await?;
        let note_sample = self.check_sample(note_drafts.sample.as_ref(), true).await?;
        let checked_image = self.check_sample(images.sample.as_ref(), false).await?;
        self.check_pointer(&pointer_etag).await?;
        Ok(Audit {
            posts,
            notes,
            has_about,
            post_drafts,
            note_drafts,
            images,
            checked_draft: article_sample || note_sample,
            checked_image,
        })
    }
}

fn only_etag(etag: &str) -> Conditional {
    Conditional {
        etag_matches: Some(etag.to_owned()),
        ..Conditional::default()
    }
}

pub(super) fn capture_identity(
    object: &Object,
    key: &str,
    limit: u64,
) -> ReadResult<CapturedIdentity> {
    let etag = object.etag();
    let version = object.version();
    let length = object.size();
    let token = |value: &str| {
        (1..=128).contains(&value.len())
            && value
                .bytes()
                .all(|c| c.is_ascii_graphic() && !matches!(c, b'"' | b'\\' | b','))
    };
    if length > limit {
        return Err(Failure::TooLarge);
    }
    if object.key() != key
        || length == 0
        || !token(&etag)
        || !token(&version)
        || etag == "*"
        || etag.starts_with("W/")
        || etag.starts_with("w/")
        || object.http_etag() != format!("\"{etag}\"")
    {
        return Err(Failure::Format);
    }
    Ok(CapturedIdentity {
        etag,
        version,
        length,
    })
}

pub(super) async fn page(studio: &Studio, grant: &Grant) -> Result<Response> {
    let outcome = match &studio.cloudink_source {
        Some(source) => source.audit().await.map_err(|err| match err {
            Failure::Uninitialized => (
                422,
                "来源没有生效的 CloudInk 发布版本。请核对绑定，未读取待发布内容。",
            ),
            Failure::Incomplete => (422, "当前发布指针对应的版本缺失或不完整。"),
            Failure::Changed => (409, "读取时旧桶正在变化。请重新检查。"),
            Failure::TooLarge => (413, "当前发布版本或样本超过只读检查的大小上限。"),
            Failure::Format => (422, "旧桶记录不符合已支持的 CloudInk 源码格式。"),
            Failure::Storage => (503, "无法读取 CloudInk 来源。请检查 R2 绑定。"),
        }),
        None => Err((
            412,
            "未绑定旧桶。请为当前 Worker 添加名为 CLOUDINK_SOURCE 的 R2 绑定，指向 CloudInk 原桶。不要替换 Studio 正在使用的 STUDIO_BUCKET。",
        )),
    };
    let status = outcome.as_ref().err().map_or(200, |(status, _)| *status);
    screen_at(
        status,
        grant,
        None,
        "CloudInk 旧桶检查",
        rsx! {
            header { class: "studio-page-heading", h1 { "CloudInk 旧桶检查" } }
            section { class: "panel glass-surface studio-editor glass-reading",
                p { class: "studio-muted", "此检查直接读取旧桶，不需要 ZIP。不会写入旧桶，也不会切换读者站点。" }
                match outcome {
                    Ok(data) => rsx! {
                        p { role: "status", "已读到 CloudInk 当前公开版本。" }
                        dl {
                            dt { "发布版本内文章条目" } dd { id: "cloudink-posts", "{data.posts}" }
                            dt { "发布版本内短记条目" } dd { id: "cloudink-notes", "{data.notes}" }
                            dt { "有效文章草稿" } dd { id: "cloudink-post-drafts", "{data.post_drafts.items}" }
                            dt { "有效短记草稿" } dd { id: "cloudink-note-drafts", "{data.note_drafts.items}" }
                            dt { "原图" } dd { id: "cloudink-images", "{data.images.items}" }
                            dt { "派生图" } dd { id: "cloudink-derivatives", "{data.images.skipped}" }
                        }
                        if !data.post_drafts.complete || !data.note_drafts.complete || !data.images.complete {
                            p { role: "alert", "旧桶目录超出本次扫描上限，草稿和图片数字不是全量。" }
                        }
                        if data.checked_draft { p { "已读回原稿样本。" } }
                        if data.checked_image { p { "已读回原图样本的字节。" } }
                        if data.has_about { p { "当前公开版本含「关于」原稿。" } }
                    },
                    Err((_, message)) => rsx! { p { role: "alert", "{message}" } },
                }
                a { class: "studio-button", href: super::site::PAGE, "返回网站设置" }
            }
        },
    )
}
