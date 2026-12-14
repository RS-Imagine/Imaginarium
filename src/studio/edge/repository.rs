use crate::{image_format::ImageFormat, studio_identifiers::MediaRef};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use subtle::ConstantTimeEq;
use worker::{Bucket, Conditional, Date, Error, Include, Object, Result};

use super::super::dates::Dates;
use super::super::model::{Draft, Fields, Kind, MARKDOWN_LIMIT, valid_id};
use super::cloudink_adopt::{LegacyOrigin, reserved_draft_id};
use super::random_hex;

const PREFIX: &str = "studio/v1";
pub(super) const IMAGE_PREFIX: &str = "studio/v1/media/";
const SESSION: &str = "studio/v1/control/session.json";
pub(super) const DRAFT_PAGE_SIZE: u32 = 20;
const RECORD_LIMIT: u64 = 16 * 1024;
pub(super) const SESSION_SECONDS: u64 = 8 * 3600;

pub(super) struct Repository(pub(super) Bucket);

pub(super) struct Grant {
    pub(super) csrf: String,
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
pub(super) struct DraftHeader {
    #[serde(flatten)]
    pub(super) dates: Dates,
    pub(super) revision: u64,
    pub(super) updated_at: i64,
    body_id: String,
    pub(super) title: String,
    pub(super) summary: String,
    pub(super) authors: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) author_names: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) adoption: Option<LegacyOrigin>,
}

struct StoredDraft {
    key: String,
    etag: String,
    header: DraftHeader,
}

pub(super) enum Save {
    Saved(u64),
    Revoked,
    Conflict,
    Missing,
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
                revision: 0,
                updated_at: metadata
                    .get("updated")
                    .and_then(|value| value.parse().ok())
                    .ok_or_else(invalid_object)?,
                fields: Fields {
                    title: metadata.remove("title").unwrap_or_default(),
                    summary: metadata.remove("summary").unwrap_or_default(),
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
            let Some(StoredDraft { header, .. }) = self.locate_draft(kind, id).await? else {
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
                    dates: header.dates,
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
        Ok(self.locate_draft(kind, id).await?.map(|row| row.header))
    }

    async fn locate_draft(&self, kind: Kind, id: &str) -> Result<Option<StoredDraft>> {
        if !valid_id(id) {
            return Ok(None);
        }
        let normal_key = format!("{}{id}", draft_prefix(kind));
        let normal = self.record::<DraftHeader>(&normal_key).await?;
        if normal
            .as_ref()
            .is_some_and(|(_, row)| row.adoption.is_some())
        {
            return Err(invalid_object());
        }
        if reserved_draft_id(id) {
            let key = adopted_draft_key(kind, id);
            if let Some((etag, header)) = self.record::<DraftHeader>(&key).await? {
                // An older Worker could have independently made an ordinary
                // copy of this ID. Never choose a side or reveal the private fork.
                if normal.is_some()
                    || header
                        .adoption
                        .as_ref()
                        .is_none_or(|origin| !origin.matches(kind, id))
                {
                    return Err(invalid_object());
                }
                return Ok(Some(StoredDraft { key, etag, header }));
            }
        }
        Ok(normal.map(|(etag, header)| StoredDraft {
            key: normal_key,
            etag,
            header,
        }))
    }

    pub(super) async fn save(
        &self,
        kind: Kind,
        id: &str,
        revision: Option<u64>,
        fields: &Fields,
        token_hash: &str,
    ) -> Result<Save> {
        if revision.is_none() && reserved_draft_id(id) {
            return Ok(Save::Conflict);
        }
        self.save_draft(kind, id, revision, fields, token_hash, None)
            .await
    }

    pub(super) async fn adopt(
        &self,
        kind: Kind,
        id: &str,
        fields: &Fields,
        origin: &LegacyOrigin,
        token_hash: &str,
    ) -> Result<Save> {
        if !origin.matches(kind, id) || fields.dates.date.as_deref() != Some(origin.date.as_str()) {
            return Err(invalid_object());
        }
        if self.publication(kind, id).await?.generation != 0 {
            return Ok(Save::Conflict);
        }
        self.save_draft(kind, id, None, fields, token_hash, Some(origin))
            .await
    }

    async fn save_draft(
        &self,
        kind: Kind,
        id: &str,
        revision: Option<u64>,
        fields: &Fields,
        token_hash: &str,
        adoption: Option<&LegacyOrigin>,
    ) -> Result<Save> {
        if !valid_id(id) {
            return Err(invalid_object());
        }
        let current = self.locate_draft(kind, id).await?;
        let (key, condition, previous_body, origin) = match (revision, current) {
            (Some(revision), Some(StoredDraft { key, etag, header }))
                if revision == header.revision =>
            {
                if header.adoption.as_ref().is_some_and(|origin| {
                    fields.dates.date.as_deref() != Some(origin.date.as_str())
                }) {
                    return Ok(Save::Conflict);
                }
                (
                    key,
                    matching(etag),
                    Some(body_key(kind, id, &header.body_id)?),
                    header.adoption,
                )
            }
            (Some(_), Some(_)) => return Ok(Save::Conflict),
            (Some(_), None) => return Ok(Save::Missing),
            (None, Some(_)) => {
                return self
                    .check_create_retry(kind, id, fields, adoption, token_hash)
                    .await;
            }
            (None, None) => {
                let key = if adoption.is_some() {
                    adopted_draft_key(kind, id)
                } else {
                    format!("{}{id}", draft_prefix(kind))
                };
                (key, absent(), None, adoption.cloned())
            }
        };
        let header = DraftHeader {
            dates: fields.dates.clone(),
            revision: revision.unwrap_or(0) + 1,
            updated_at: now_millis() as i64,
            body_id: random_hex::<16>()?,
            title: fields.title.clone(),
            summary: fields.summary.clone(),
            authors: fields.authors.clone(),
            author_names: fields.author_names.clone(),
            adoption: origin,
        };
        let content = body_key(kind, id, &header.body_id)?;
        let encoded = encode(&header)?;
        if encoded.len() as u64 > RECORD_LIMIT {
            return Err(invalid_object());
        }
        let summary: String = fields.summary.chars().take(144).collect();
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
        // Recheck after staging content. R2 cannot transact across the session and draft keys.
        if self.session(token_hash).await?.is_none() {
            let _ = self.0.delete(&content).await;
            return Ok(Save::Revoked);
        }
        // In case of an ambiguous transport failure retain the staged body: it may be referenced.
        if self
            .0
            .put(&key, encoded)
            .custom_metadata([
                ("title".to_owned(), fields.title.clone()),
                ("summary".to_owned(), summary),
                ("updated".to_owned(), header.updated_at.to_string()),
            ])
            .only_if(condition)
            .execute()
            .await?
            .is_none()
        {
            let _ = self.0.delete(&content).await;
            return if revision.is_some() {
                Ok(Save::Conflict)
            } else {
                self.check_create_retry(kind, id, fields, adoption, token_hash)
                    .await
            };
        }
        if let Some(previous) = previous_body {
            let _ = self.0.delete(previous).await;
        }
        Ok(Save::Saved(header.revision))
    }

    async fn check_create_retry(
        &self,
        kind: Kind,
        id: &str,
        fields: &Fields,
        adoption: Option<&LegacyOrigin>,
        token_hash: &str,
    ) -> Result<Save> {
        if self.session(token_hash).await?.is_none() {
            return Ok(Save::Revoked);
        }
        let Some(header) = self.draft_header(kind, id).await? else {
            return Ok(Save::Conflict);
        };
        if header.adoption.as_ref() != adoption {
            return Ok(Save::Conflict);
        }
        match self.get(kind, id).await? {
            // Adoption retries reopen the current private revision, even when
            // it no longer contains the source fields. Never reset it.
            Some(draft) if adoption.is_some() || &draft.fields == fields => {
                Ok(Save::Saved(draft.revision))
            }
            _ => Ok(Save::Conflict),
        }
    }

    async fn markdown(&self, kind: Kind, id: &str, header: &DraftHeader) -> Result<Option<String>> {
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
        let Some(object) = self.0.get(key).execute().await? else {
            return Ok(None);
        };
        if object.size() > limit {
            return Err(invalid_object());
        }
        let bytes = body(&object)?.bytes().await?;
        let record = serde_json::from_slice(&bytes).map_err(|_| invalid_object())?;
        Ok(Some((object.etag(), record)))
    }

    pub(super) async fn put_image(
        &self,
        file: MediaRef<'_>,
        name: String,
        bytes: Vec<u8>,
    ) -> Result<()> {
        self.0
            .put(image_key(file), bytes)
            .custom_metadata(std::collections::HashMap::from([(
                "filename".to_owned(),
                name,
            )]))
            .only_if(absent())
            .execute()
            .await?
            .ok_or_else(invalid_object)?;
        Ok(())
    }

    pub(super) async fn image(&self, id: &str) -> Result<Option<Object>> {
        self.media(
            MediaRef {
                id,
                format: ImageFormat::Png,
            },
            false,
        )
        .await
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

fn adopted_draft_key(kind: Kind, id: &str) -> String {
    format!("{PREFIX}/cloudink-copies/{}/{id}.json", kind.segment())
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
