use crate::studio_identifiers::MediaRef;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use subtle::ConstantTimeEq;
use worker::{Bucket, Conditional, Date, Error, Include, Object, Result};

use super::super::dates::Dates;
use super::super::model::{Draft, Fields, Kind, MARKDOWN_LIMIT, valid_id};
use super::{
    media_usage::{self, Commit},
    random_hex,
};

const PREFIX: &str = "studio/v1";
pub(super) const IMAGE_PREFIX: &str = "studio/v1/media/";
pub(super) const IMAGE_LAYOUT: &str = "layout_size";
const SESSION: &str = "studio/v1/control/session.json";
pub(super) const DRAFT_PAGE_SIZE: u32 = 20;
const RECORD_LIMIT: u64 = 16 * 1024;
pub(super) const SESSION_SECONDS: u64 = 8 * 3600;

pub(super) struct Repository(pub(super) Bucket);

pub(super) struct Grant {
    pub(super) csrf: String,
    pub(super) expires_at: u64,
    etag: String,
}

#[derive(Serialize, Deserialize)]
struct Session {
    token_hash: String,
    csrf: String,
    expires_at: u64,
}

#[derive(Serialize, Deserialize)]
struct LoginAttempts {
    minute: u64,
    in_minute: u8,
    day: u64,
    in_day: u8,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct DraftHeader {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    updated: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) slug: Option<String>,
    pub(super) revision: u64,
    pub(super) updated_at: i64,
    body_id: String,
    pub(super) title: String,
    pub(super) summary: String,
    pub(super) authors: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) author_names: Option<Vec<String>>,
}

impl DraftHeader {
    pub(super) fn dates(&self) -> Dates {
        Dates {
            date: self.date.clone(),
            updated: self.updated.clone(),
        }
    }
}

pub(super) enum Save {
    Saved { revision: u64, at: i64 },
    Revoked,
    Conflict,
    Missing,
    Image(&'static str),
}

pub(super) fn now_millis() -> u64 {
    Date::now().as_millis()
}

impl Repository {
    /// Reserve one attempt before verifying credentials, or return the delay for a retry.
    pub(super) async fn reserve_login_attempt(&self, bucket: u8) -> Result<Option<u64>> {
        let key = format!("{PREFIX}/control/login/{bucket:02}.json");
        for _ in 0..3 {
            let current = self.record::<LoginAttempts>(&key).await?;
            let seconds = now_millis() / 1000;
            let minute = seconds / 60;
            let day = seconds / 86_400;
            let (condition, mut attempts) = match current {
                Some((etag, data)) => (matching(etag), data),
                None => (
                    absent(),
                    LoginAttempts {
                        minute,
                        in_minute: 0,
                        day,
                        in_day: 0,
                    },
                ),
            };
            if attempts.day < day {
                attempts.day = day;
                attempts.in_day = 0;
            }
            if attempts.minute < minute {
                attempts.minute = minute;
                attempts.in_minute = 0;
            }
            if attempts.in_day >= 36 {
                return Ok(Some(86_400 - seconds % 86_400));
            }
            if attempts.in_minute >= 6 {
                return Ok(Some(60 - seconds % 60));
            }
            attempts.in_day += 1;
            attempts.in_minute += 1;
            if self
                .0
                .put(&key, encode(&attempts)?)
                .only_if(condition)
                .execute()
                .await?
                .is_some()
            {
                return Ok(None);
            }
        }
        Ok(Some(1))
    }

    pub(super) async fn start_session(&self, token_hash: &str, csrf: &str) -> Result<()> {
        let session = Session {
            token_hash: token_hash.to_owned(),
            csrf: csrf.to_owned(),
            expires_at: now_millis() / 1000 + SESSION_SECONDS,
        };
        self.0.put(SESSION, encode(&session)?).execute().await?;
        Ok(())
    }

    pub(super) async fn session(&self, token_hash: &str) -> Result<Option<Grant>> {
        let Some((etag, Some(session))) = self.record::<Option<Session>>(SESSION).await? else {
            return Ok(None);
        };
        if session.expires_at <= now_millis() / 1000
            || !bool::from(session.token_hash.as_bytes().ct_eq(token_hash.as_bytes()))
        {
            return Ok(None);
        }
        Ok(Some(Grant {
            csrf: session.csrf,
            expires_at: session.expires_at,
            etag,
        }))
    }

    pub(super) async fn logout(&self, grant: &Grant) -> Result<()> {
        // A login that replaced this session in the meantime keeps its own cookie valid.
        self.0
            .put(SESSION, "null".to_owned())
            .only_if(matching(grant.etag.clone()))
            .execute()
            .await?;
        Ok(())
    }

    pub(super) async fn list(
        &self,
        kind: Kind,
        cursor: Option<String>,
    ) -> Result<(Vec<Draft>, Option<String>)> {
        self.list_page(kind, cursor, DRAFT_PAGE_SIZE).await
    }

    pub(super) async fn list_page(
        &self,
        kind: Kind,
        cursor: Option<String>,
        limit: u32,
    ) -> Result<(Vec<Draft>, Option<String>)> {
        let prefix = draft_prefix(kind);
        let mut list = self
            .0
            .list()
            .prefix(&prefix)
            .include(vec![Include::CustomMetadata])
            .limit(limit);
        if let Some(cursor) = cursor {
            list = list.cursor(cursor);
        }
        let page = list.execute().await?;
        let next = if page.truncated() {
            Some(
                page.cursor()
                    .filter(|cursor| !cursor.is_empty())
                    .ok_or_else(invalid_object)?,
            )
        } else {
            None
        };
        let mut drafts = Vec::new();
        for object in page.objects() {
            let key = object.key();
            let Some(id) = key.strip_prefix(&prefix).filter(|id| valid_id(id)) else {
                continue;
            };
            let mut metadata = object.custom_metadata()?;
            drafts.push(Draft {
                id: id.to_owned(),
                revision: metadata
                    .remove("revision")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or_default(),
                updated_at: metadata
                    .get("updated")
                    .and_then(|value| value.parse().ok())
                    .ok_or_else(invalid_object)?,
                fields: Fields {
                    title: metadata.remove("title").unwrap_or_default(),
                    summary: metadata.remove("summary").unwrap_or_default(),
                    dates: Dates {
                        date: metadata.remove("date"),
                        updated: None,
                    },
                    author_names: metadata
                        .remove("authors")
                        .map(|v| serde_json::from_str(&v).map_err(|_| invalid_object()))
                        .transpose()?,
                    ..Fields::default()
                },
            });
        }
        Ok((drafts, next))
    }

    pub(super) async fn get(&self, kind: Kind, id: &str) -> Result<Option<Draft>> {
        if !valid_id(id) {
            return Ok(None);
        }
        // A competing save may retire the body between these reads. Re-read the pointer once.
        for _ in 0..2 {
            let Some(header) = self.draft_header(kind, id).await? else {
                return Ok(None);
            };
            let Some(markdown) = self.markdown(kind, id, &header).await? else {
                continue;
            };
            return Ok(Some(Draft {
                id: id.to_owned(),
                revision: header.revision,
                updated_at: header.updated_at,
                fields: Fields {
                    dates: Dates {
                        date: header.date,
                        updated: header.updated,
                    },
                    slug: header.slug,
                    title: header.title,
                    summary: header.summary,
                    authors: header.authors,
                    author_names: header.author_names,
                    markdown,
                },
            }));
        }
        Err(invalid_object())
    }

    pub(super) async fn draft_header(&self, kind: Kind, id: &str) -> Result<Option<DraftHeader>> {
        if !valid_id(id) {
            return Ok(None);
        }
        Ok(self
            .record::<DraftHeader>(&format!("{}{id}", draft_prefix(kind)))
            .await?
            .map(|(_, header)| header))
    }

    // R2 DELETE cannot test an ETag. Coordinate the two pointer writes
    // (save and publication) with deletion, just as for gallery images.
    // Writers can still race one another using their existing conditional PUTs.
    pub(super) async fn draft_write(
        &self,
        kind: Kind,
        id: &str,
        write: impl Future<Output = Result<Commit>>,
    ) -> Result<Commit> {
        let prefix = format!("{PREFIX}/control/draft/{}/{id}/", kind.segment());
        let key = media_usage::register(self, &format!("{prefix}write/"), vec![]).await?;
        let result = match media_usage::pending(self, &format!("{prefix}delete/")).await {
            // An ambiguous PUT must keep its guard against deletion.
            Ok(keys) if keys.is_empty() => Ok(write.await?),
            Ok(_) => Ok(Commit::Conflict),
            Err(error) => Err(error),
        };
        media_usage::release(self, &key).await;
        result
    }

    pub(super) async fn delete_draft(
        &self,
        kind: Kind,
        id: &str,
        revision: u64,
        generation: u64,
        token_hash: &str,
    ) -> Result<Commit> {
        let prefix = format!("{PREFIX}/control/draft/{}/{id}/", kind.segment());
        let guard = media_usage::register(self, &format!("{prefix}delete/"), vec![]).await?;
        let mut deleting = false;
        let result = async {
            let pending = media_usage::pending(self, &prefix).await?;
            if pending.len() != 1 || pending[0] != guard {
                return Ok(Commit::Conflict);
            }
            let (header, state) =
                futures_util::try_join!(self.draft_header(kind, id), self.publication(kind, id))?;
            let Some(header) = header.filter(|h| h.revision == revision) else {
                return Ok(Commit::Conflict);
            };
            if state.visible.is_some() || state.generation != generation {
                return Ok(Commit::Conflict);
            }
            let body = body_key(kind, id, &header.body_id)?;
            if self.session(token_hash).await?.is_none() {
                return Ok(Commit::Revoked);
            }

            // Never touch withdrawn gates, address claims or gallery images.
            // Only the immutable, revision-specific body is safe to retry.
            deleting = true;
            self.0.delete(format!("{}{id}", draft_prefix(kind))).await?;
            deleting = false;
            if self.0.delete(&body).await.is_err() {
                self.0.delete(&body).await?;
            }
            Ok(Commit::Saved)
        }
        .await;
        // An unacknowledged pointer DELETE could still arrive at R2.
        if !deleting {
            media_usage::release(self, &guard).await;
        }
        result
    }

    pub(super) async fn save(
        &self,
        kind: Kind,
        id: &str,
        revision: Option<u64>,
        fields: &Fields,
        token_hash: &str,
    ) -> Result<Save> {
        if !valid_id(id) {
            return Err(invalid_object());
        }
        let key = format!("{}{id}", draft_prefix(kind));
        let current = self.record::<DraftHeader>(&key).await?;
        let (condition, previous_body) = match (revision, current) {
            (Some(revision), Some((etag, header))) if revision == header.revision => {
                (matching(etag), Some(body_key(kind, id, &header.body_id)?))
            }
            (Some(_), Some(_)) => return Ok(Save::Conflict),
            (Some(_), None) => return Ok(Save::Missing),
            (None, Some(_)) => {
                return self.check_create_retry(kind, id, fields, token_hash).await;
            }
            (None, None) => (absent(), None),
        };
        let header = DraftHeader {
            slug: fields.slug.clone(),
            date: fields.dates.date.clone(),
            updated: fields.dates.updated.clone(),
            revision: revision.unwrap_or(0) + 1,
            updated_at: now_millis() as i64,
            body_id: random_hex::<16>()?,
            title: fields.title.clone(),
            summary: fields.summary.clone(),
            authors: fields.authors.clone(),
            author_names: fields.author_names.clone(),
        };
        let content = body_key(kind, id, &header.body_id)?;
        let encoded = encode(&header)?;
        if encoded.len() as u64 > RECORD_LIMIT {
            return Err(invalid_object());
        }
        let mut metadata = std::collections::HashMap::from([(
            "updated".to_owned(),
            header.updated_at.to_string(),
        )]);
        // The list can show the exact revision, byline and date without opening
        // every draft body. Pre-index headers are still resolved on demand.
        metadata.insert("revision".into(), header.revision.to_string());
        metadata.insert(
            "authors".into(),
            serde_json::to_string(&fields.byline()).map_err(|_| invalid_object())?,
        );
        if let Some(date) = &fields.dates.date {
            metadata.insert("date".into(), date.clone());
        }
        if kind == Kind::Short {
            metadata.insert(
                "summary".into(),
                super::publications::short_excerpt(&fields.markdown),
            );
        } else {
            metadata.insert("title".into(), fields.title.clone());
            metadata.insert("summary".into(), fields.summary.chars().take(144).collect());
        }
        let refs = media_usage::images(&fields.markdown)?;
        media_usage::index(&mut metadata, &refs.all);
        if self
            .0
            .put(&content, fields.markdown.as_bytes().to_vec())
            .only_if(absent())
            .execute()
            .await?
            .is_none()
        {
            return Err(invalid_object());
        }
        // Retain the staging object if the pointer PUT is ambiguous.
        let put = self
            .0
            .put(&key, encoded)
            .custom_metadata(metadata)
            .only_if(condition)
            .execute();
        let result = self
            .draft_write(
                kind,
                id,
                self.commit_media(&refs, token_hash, async { Ok(true) }, put),
            )
            .await?;
        if !matches!(result, Commit::Saved) {
            let _ = self.0.delete(&content).await;
            return match result {
                Commit::Image(reason) => Ok(Save::Image(reason)),
                Commit::Revoked => Ok(Save::Revoked),
                Commit::Conflict if revision.is_none() => {
                    self.check_create_retry(kind, id, fields, token_hash).await
                }
                _ => Ok(Save::Conflict),
            };
        }
        if let Some(previous) = previous_body {
            let _ = self.0.delete(previous).await;
        }
        Ok(Save::Saved {
            revision: header.revision,
            at: header.updated_at,
        })
    }

    async fn check_create_retry(
        &self,
        kind: Kind,
        id: &str,
        fields: &Fields,
        token_hash: &str,
    ) -> Result<Save> {
        if self.session(token_hash).await?.is_none() {
            return Ok(Save::Revoked);
        }
        match self.get(kind, id).await? {
            Some(draft) if &draft.fields == fields => Ok(Save::Saved {
                revision: draft.revision,
                at: draft.updated_at,
            }),
            _ => Ok(Save::Conflict),
        }
    }

    pub(super) async fn markdown(
        &self,
        kind: Kind,
        id: &str,
        header: &DraftHeader,
    ) -> Result<Option<String>> {
        let Some(object) = self
            .0
            .get(body_key(kind, id, &header.body_id)?)
            .execute()
            .await?
        else {
            return Ok(None);
        };
        if object.size() > MARKDOWN_LIMIT as u64 {
            return Err(invalid_object());
        }
        body(&object)?.text().await.map(Some)
    }

    pub(super) async fn record<T: DeserializeOwned>(
        &self,
        key: &str,
    ) -> Result<Option<(String, T)>> {
        self.record_at_most(key, RECORD_LIMIT).await
    }

    pub(super) async fn record_at_most<T: DeserializeOwned>(
        &self,
        key: &str,
        limit: u64,
    ) -> Result<Option<(String, T)>> {
        Ok(self
            .read_record(key, limit)
            .await?
            .map(|(object, data)| (object.etag(), data)))
    }

    pub(super) async fn versioned_record<T: DeserializeOwned>(
        &self,
        key: &str,
    ) -> Result<Option<(String, String, T)>> {
        Ok(self
            .read_record(key, RECORD_LIMIT)
            .await?
            .map(|(object, data)| (object.etag(), object.version(), data)))
    }

    async fn read_record<T: DeserializeOwned>(
        &self,
        key: &str,
        limit: u64,
    ) -> Result<Option<(Object, T)>> {
        let Some(object) = self.0.get(key).execute().await? else {
            return Ok(None);
        };
        if object.size() > limit {
            return Err(invalid_object());
        }
        let bytes = body(&object)?.bytes().await?;
        let record = serde_json::from_slice(&bytes).map_err(|_| invalid_object())?;
        Ok(Some((object, record)))
    }

    pub(super) async fn put_image(
        &self,
        file: MediaRef<'_>,
        name: String,
        size: Option<(u32, u32)>,
        layout: Option<(u32, u32)>,
        media_type: &str,
        bytes: worker::web_sys::ReadableStream,
    ) -> Result<String> {
        let mut metadata = std::collections::HashMap::from([("filename".to_owned(), name)]);
        if file.format == crate::image_format::ImageFormat::Other {
            metadata.insert("media_type".into(), media_type.to_owned());
        }
        if let Some((w, h)) = size {
            metadata.insert("width".into(), w.to_string());
            metadata.insert("height".into(), h.to_string());
        }
        if let Some((width, height)) = layout {
            metadata.insert(IMAGE_LAYOUT.to_owned(), format!("{width}:{height}"));
        }
        let object = self
            .0
            .put(image_key(file), bytes)
            .custom_metadata(metadata)
            .only_if(absent())
            .execute()
            .await?
            .ok_or_else(invalid_object)?;
        Ok(object.version())
    }

    pub(super) async fn jpeg_layout(
        &self,
        file: MediaRef<'_>,
        etag: String,
        size: (u32, u32),
    ) -> Option<(u32, u32)> {
        use crate::image_format::{JPEG_LAYOUT_PREFIX, layout_size};
        let image = self
            .0
            .get(image_key(file))
            .only_if(matching(etag))
            .range(worker::Range::Prefix {
                length: JPEG_LAYOUT_PREFIX,
            })
            .execute()
            .await
            .ok()??;
        let bytes = image.body()?.bytes().await.ok()?;
        layout_size(file.format, size, &bytes)
    }

    pub(super) async fn media(&self, file: MediaRef<'_>, head: bool) -> Result<Option<Object>> {
        let key = image_key(file);
        if head {
            self.0.head(&key).await
        } else {
            self.0.get(key).execute().await
        }
    }
}

pub(super) fn encode<T: Serialize>(value: &T) -> Result<Vec<u8>> {
    serde_json::to_vec(value).map_err(|_| invalid_object())
}

fn draft_prefix(kind: Kind) -> String {
    format!("{PREFIX}/drafts/{}/", kind.segment())
}

fn body_key(kind: Kind, id: &str, version: &str) -> Result<String> {
    if !valid_id(version) {
        return Err(invalid_object());
    }
    Ok(format!(
        "{PREFIX}/bodies/{}/{id}/{version}.md",
        kind.segment()
    ))
}

fn image_key(file: MediaRef<'_>) -> String {
    format!("{IMAGE_PREFIX}{}", file.filename())
}

fn body(object: &Object) -> Result<worker::ObjectBody<'_>> {
    object.body().ok_or_else(invalid_object)
}

pub(super) fn matching(etag: String) -> Conditional {
    Conditional {
        etag_matches: Some(etag),
        ..Conditional::default()
    }
}

pub(super) fn absent() -> Conditional {
    Conditional {
        etag_does_not_match: Some("*".to_owned()),
        ..Conditional::default()
    }
}

pub(super) fn invalid_object() -> Error {
    Error::RustError("unexpected Studio R2 object".to_owned())
}
