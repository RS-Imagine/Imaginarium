//! Owner-only, pull-driven backup. No staging objects or writes to R2.
use std::collections::{BTreeMap, BTreeSet};

use futures_util::{TryStreamExt, stream};
use serde::Deserialize;
use serde_json::Value;
use worker::{Bucket, Object, Request, Response, Result};

use crate::imaginarium_backup::{Archive, is_record_path, record_limit};
use crate::studio_identifiers::valid_id;

use super::{
    Studio, accepts_csrf, invalid_form,
    media::Transfer,
    problem, read_form,
    repository::{Grant, Repository, now_millis},
    unauthorized,
};

pub(super) const EXPORT: &str = "/studio/settings/backup.zip";

// Only these roots are enumerated. Credentials, session state, login logs,
// inactive body/snapshot objects and unrelated storage are never queried.
const PREFIXES: &[&str] = &[
    "studio/v1/drafts/",
    "studio/v1/publication/state/",
    "studio/v1/publication/names/",
    "studio/v1/media/",
    "studio/v1/author-avatar/",
];
const SITE_RECORDS: &[&str] = &["studio/v1/site/draft.json", "studio/v1/site/current.json"];

type VersionSet = BTreeMap<String, String>;

#[derive(Deserialize)]
struct ExportForm {
    csrf: String,
}

enum ExportError {
    TooLarge,
    Changed,
    Storage,
}

impl From<worker::Error> for ExportError {
    fn from(_: worker::Error) -> Self {
        Self::Storage
    }
}

type ExportResult<T> = std::result::Result<T, ExportError>;

impl From<std::io::Error> for ExportError {
    fn from(_: std::io::Error) -> Self {
        Self::Storage
    }
}

fn check_size(object: &Object, path: &str) -> ExportResult<usize> {
    let size = usize::try_from(object.size()).map_err(|_| ExportError::TooLarge)?;
    if size > record_limit(path) {
        return Err(ExportError::TooLarge);
    }
    Ok(size)
}

async fn roots(bucket: &Bucket) -> ExportResult<VersionSet> {
    let mut roots = BTreeMap::new();
    for &prefix in PREFIXES {
        let mut cursor: Option<String> = None;
        loop {
            let mut query = bucket.list().prefix(prefix.to_owned());
            if let Some(value) = cursor.as_ref() {
                query = query.cursor(value.clone());
            }
            let listing = query.execute().await?;
            for object in listing.objects() {
                let key = object.key();
                if !key.starts_with(prefix) || !is_record_path(&key) {
                    return Err(ExportError::Storage);
                }
                check_size(&object, &key)?;
                if roots.insert(key, object.version()).is_some() {
                    return Err(ExportError::Changed);
                }
            }
            if !listing.truncated() {
                break;
            }
            let next = listing
                .cursor()
                .filter(|s| !s.is_empty())
                .ok_or(ExportError::Storage)?;
            if cursor.as_ref() == Some(&next) {
                return Err(ExportError::Storage);
            }
            cursor = Some(next);
        }
    }
    for &key in SITE_RECORDS {
        if let Some(object) = bucket.head(key).await? {
            check_size(&object, key)?;
            roots.insert(key.to_owned(), object.version());
        }
    }
    Ok(roots)
}

fn linked(key: &str, data: &[u8], links: &mut BTreeSet<String>) -> ExportResult<()> {
    let json =
        |data: &[u8]| serde_json::from_slice::<Value>(data).map_err(|_| ExportError::Storage);
    if let Some(relative) = key.strip_prefix("studio/v1/drafts/") {
        let (kind, id) = relative.split_once('/').ok_or(ExportError::Storage)?;
        let raw = json(data)?;
        let body = raw
            .get("body_id")
            .and_then(Value::as_str)
            .filter(|id| valid_id(id))
            .ok_or(ExportError::Storage)?;
        links.insert(format!("studio/v1/bodies/{kind}/{id}/{body}.md"));
    } else if let Some(relative) = key.strip_prefix("studio/v1/publication/state/") {
        let (kind, name) = relative.split_once('/').ok_or(ExportError::Storage)?;
        let id = name.strip_suffix(".json").ok_or(ExportError::Storage)?;
        let raw = json(data)?;
        match raw.get("visible") {
            Some(Value::Null) => {}
            Some(visible) => {
                let version = visible
                    .get("snapshot")
                    .and_then(Value::as_str)
                    .filter(|id| valid_id(id))
                    .ok_or(ExportError::Storage)?;
                links.insert(format!(
                    "studio/v1/publication/snapshots/{kind}/{id}/{version}.json"
                ));
            }
            None => return Err(ExportError::Storage),
        }
    } else if SITE_RECORDS.contains(&key) {
        let raw = json(data)?;
        let site = raw
            .get("settings")
            .and_then(Value::as_object)
            .ok_or(ExportError::Storage)?;
        match site.get("icon_id") {
            None | Some(Value::Null) => {}
            Some(value) => {
                let id = value
                    .as_str()
                    .filter(|id| valid_id(id))
                    .ok_or(ExportError::Storage)?;
                for file in ["original.png", "32.png", "180.png", "192.png", "512.png"] {
                    links.insert(format!("studio/v1/site/icons/{id}/{file}"));
                }
            }
        }
    }

    Ok(())
}

struct Download {
    // Keep the per-isolate transfer guard through streaming and cancellation.
    _transfer: Transfer,
    data: Repository,
    token: String,
    checked_at: u64,
    archive: Archive,
    before: VersionSet,
    pending: std::vec::IntoIter<String>,
    links: BTreeSet<String>,
    linked_versions: VersionSet,
}

impl Download {
    async fn check_session(&mut self) -> ExportResult<()> {
        if self.data.session(&self.token).await?.is_none() {
            return Err(ExportError::Changed);
        }
        self.checked_at = now_millis();
        Ok(())
    }

    async fn next(mut self) -> ExportResult<(Vec<u8>, Option<Self>)> {
        if let Some(key) = self.archive.path() {
            let object = self
                .data
                .0
                .get(key)
                .execute()
                .await?
                .ok_or(ExportError::Changed)?;
            let size = check_size(&object, key)?;
            let version = object.version();
            let metadata = object.custom_metadata()?;
            if let Some(expected) = self.before.get(key) {
                if &version != expected {
                    return Err(ExportError::Changed);
                }
            } else {
                self.linked_versions.insert(key.to_owned(), version);
            }
            let bytes = object.body().ok_or(ExportError::Storage)?.bytes().await?;
            if bytes.len() != size {
                return Err(ExportError::Storage);
            }
            linked(key, &bytes, &mut self.links)?;
            let next = self.pending.next().or_else(|| self.links.pop_first());
            if now_millis().saturating_sub(self.checked_at) >= 1000 {
                self.check_session().await?;
            }
            let chunk = self.archive.append(&bytes, metadata, next)?;
            return Ok((chunk, Some(self)));
        }

        // Never release manifest or central directory on a changed source.
        // Linked bodies, snapshots and icons are immutable revision keys, but
        // recheck even their upload versions to catch replacements/deletions.
        for (key, version) in &self.linked_versions {
            let head = self.data.0.head(key).await?.ok_or(ExportError::Changed)?;
            if &head.version() != version {
                return Err(ExportError::Changed);
            }
        }
        if self.before != roots(&self.data.0).await? {
            return Err(ExportError::Changed);
        }
        self.check_session().await?;
        Ok((self.archive.finish()?, None))
    }
}

pub(super) async fn export(
    studio: &Studio,
    grant: &Grant,
    token: &str,
    request: &mut Request,
) -> Result<Response> {
    let form: ExportForm = match read_form(request, 4096).await {
        Ok(form) => form,
        Err(rejection) => return rejection.response(),
    };
    if !accepts_csrf(grant, &form.csrf) {
        return invalid_form();
    }
    let Some(transfer) = Transfer::begin() else {
        return problem(429, "另一张图片或备份正在处理，请稍后重试。");
    };
    let before = match roots(&studio.data.0).await {
        Ok(versions) => versions,
        Err(ExportError::TooLarge) => {
            return problem(413, "发现超出单个文件大小限制的记录，无法导出完整备份。");
        }
        Err(ExportError::Changed) => {
            return problem(
                409,
                "导出期间资料发生变化，未生成备份。请在停止编辑后重试。",
            );
        }
        Err(ExportError::Storage) => {
            return problem(503, "暂时无法完整读取备份所需的数据，没有生成备份。");
        }
    };
    if studio.data.session(token).await?.is_none() {
        return unauthorized(false);
    }

    let mut pending = before.keys().cloned().collect::<Vec<_>>().into_iter();
    let download = Download {
        _transfer: transfer,
        data: Repository(studio.data.0.clone()),
        token: token.to_owned(),
        checked_at: now_millis(),
        archive: Archive::new(pending.next())?,
        before,
        pending,
        links: BTreeSet::new(),
        linked_versions: VersionSet::new(),
    };
    // After response headers are sent, propagate an actual stream error rather
    // than EOF on a failed read, changed record or revoked session.
    let body = stream::try_unfold(Some(download), |state| async move {
        match state {
            Some(download) => download.next().await.map(Some),
            None => Ok(None),
        }
    })
    .map_err(|_| worker::Error::RustError("备份中断，请停止编辑后重试。".into()));
    let mut response = Response::from_stream(body)?;
    let headers = response.headers_mut();
    headers.set("content-type", "application/zip")?;
    headers.set(
        "content-disposition",
        "attachment; filename=\"imaginarium-private-backup.zip\"",
    )?;
    Ok(response)
}
