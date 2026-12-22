//! Owner-only, pull-driven backup. No staging objects or writes to R2.
use std::collections::{BTreeMap, BTreeSet};

use dioxus::prelude::*;
use futures_util::{StreamExt, TryStreamExt, stream};
use serde::Deserialize;
use serde_json::Value;
use worker::{Bucket, Object, Request, Response, Result};

use crate::imaginarium_backup::{Archive, Volume, is_record_path, record_limit};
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

// Budget each request, not the entire site. A sweep uses at most 64 lists
// and two site HEADs. A volume contains <=80 roots and <=90 revision keys
// (one per draft/gate or five per site record). Two sweeps + pointer reads
// + revision HEADs twice + GET/session per entry + 3 session reads <=735.
// Always put the site pair first so shared icons export once.
const MAX_LISTS: usize = 64;
const ROOTS_PER_PART: usize = 80;
const ROOT_BYTES_PER_PART: usize = 32 * 1024 * 1024;

type VersionSet = BTreeMap<String, String>;

#[derive(Deserialize)]
struct ExportForm {
    csrf: String,
    set_id: Option<String>,
    part: Option<usize>,
}

enum ExportError {
    Budget,
    TooLarge,
    Changed,
    Storage,
}

impl ExportError {
    fn message(&self) -> &'static str {
        match self {
            Self::Budget => "目录超出单次核对预算。请暂停编辑，改用离线 R2 备份。",
            Self::TooLarge => "有记录超出该类型允许的大小，未导出。请检查原始数据。",
            Self::Changed => "备份内容已变化或不完整，请暂停编辑，重新准备并下载全部分卷。",
            Self::Storage => "暂时无法完整核对备份数据，请稍后重试。",
        }
    }

    fn response(self) -> Result<Response> {
        let status = match self {
            Self::Budget | Self::TooLarge => 413,
            Self::Changed => 409,
            Self::Storage => 503,
        };
        problem(status, self.message())
    }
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

struct Plan {
    set_id: String,
    total: usize,
    roots: VersionSet,
}

// selected == 0 returns only a fingerprint and volume count.
// Revision keys referenced from these mutable roots are immutable in Studio.
async fn plan(bucket: &Bucket, selected: usize) -> ExportResult<Plan> {
    let mut digest = blake3::Hasher::new();
    digest.update(b"imaginarium-volume-v2");
    let mut total = 1usize;
    let mut count = 0;
    let mut bytes = 0usize;
    let mut roots = VersionSet::new();
    let mut add = |key: String, version: String, size: usize| {
        if count == ROOTS_PER_PART
            || (count > 0 && bytes.saturating_add(size) > ROOT_BYTES_PER_PART)
        {
            total += 1;
            count = 0;
            bytes = 0;
        }
        count += 1;
        bytes += size;
        digest.update(&total.to_le_bytes());
        for field in [&key, &version] {
            digest.update(&field.len().to_le_bytes());
            digest.update(field.as_bytes());
        }
        if total == selected {
            roots.insert(key, version);
        }
    };
    // Fetch independent roots together, but consume them in the original
    // order so fingerprints and volume boundaries stay deterministic.
    // Two HEADs + three LISTs leave one slot for a legacy author lookup.
    let (sites, pages) = futures_util::try_join!(
        futures_util::future::try_join_all(SITE_RECORDS.iter().map(|&key| bucket.head(key))),
        stream::iter(PREFIXES)
            .map(|&prefix| bucket.list().prefix(prefix).execute())
            .buffered(3)
            .try_collect::<Vec<_>>()
    )?;
    for (&key, object) in SITE_RECORDS.iter().zip(sites) {
        if let Some(object) = object {
            add(key.to_owned(), object.version(), check_size(&object, key)?);
        }
    }
    let mut budget = MAX_LISTS - PREFIXES.len();
    for (&prefix, mut listing) in PREFIXES.iter().zip(pages) {
        let mut cursor: Option<String> = None;
        // R2 may return the gallery marker before its original, even across
        // pages. Canonicalize the entire prefix before assigning volumes.
        let mut ordered = BTreeMap::new();
        loop {
            for object in listing.objects() {
                let key = object.key();
                if !key.starts_with(prefix) || !is_record_path(&key) {
                    return Err(ExportError::Storage);
                }
                let size = check_size(&object, &key)?;
                if ordered.insert(key, (object.version(), size)).is_some() {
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
            budget = budget.checked_sub(1).ok_or(ExportError::Budget)?;
            listing = bucket
                .list()
                .prefix(prefix)
                .cursor(next.clone())
                .execute()
                .await?;
            cursor = Some(next);
        }
        for (key, (version, size)) in ordered {
            add(key, version, size);
        }
    }
    Ok(Plan {
        set_id: digest.finalize().to_hex().to_string(),
        total,
        roots,
    })
}

pub(super) async fn controls(studio: &Studio, grant: &Grant, prepare: bool) -> Element {
    let prepare_url = "/studio/settings?status=backup#site-backup";
    if !prepare {
        return rsx! {
            a { class: "studio-button", href: prepare_url, "准备私有备份" }
        };
    }
    let plan = match plan(&studio.data.0, 0).await {
        Ok(plan) => plan,
        Err(error) => {
            return rsx! {
                p { role: "alert", "{error.message()}" }
                a { class: "studio-button", href: prepare_url, "重新核对" }
            };
        }
    };
    let total = plan.total;
    let label = if total == 1 {
        "下载私有备份 ZIP"
    } else {
        "下载本卷 ZIP"
    };
    rsx! {
        form { method: "post", action: EXPORT, class: "studio-setting-actions",
            input { r#type: "hidden", name: "csrf", value: "{grant.csrf}" }
            input { r#type: "hidden", name: "set_id", value: "{plan.set_id}" }
            if total > 1 {
                label { r#for: "backup-part", "请逐卷下载，同一组共 {total} 卷。" }
                if total > 100 {
                    input { id: "backup-part", name: "part", r#type: "number", min: "1", max: "{total}", value: "1", required: true }
                } else {
                    select { id: "backup-part", name: "part",
                        for number in 1..=total {
                            option { value: "{number}", "第 {number} 卷" }
                        }
                    }
                }
            }
            imaginarium_ui::ActionButton { class: "studio-button", submit: true, "{label}" }
        }
        small { class: "studio-muted", "内容有变动时请整组重下。中断或校验失败的 ZIP 不可用。" }
    }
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

// Resolve only the selected volume's small pointers. Check linked sizes and
// versions before sending HTTP 200; the subsequent GET still pins each one.
async fn preflight(bucket: &Bucket, roots: &VersionSet) -> ExportResult<VersionSet> {
    let pointers = roots.iter().filter(|(key, _)| {
        key.starts_with("studio/v1/drafts/")
            || key.starts_with("studio/v1/publication/state/")
            || SITE_RECORDS.contains(&key.as_str())
    });
    let links = stream::iter(pointers)
        .map(|(key, version)| async move {
            let object = bucket
                .get(key)
                .execute()
                .await?
                .ok_or(ExportError::Changed)?;
            if object.version() != *version {
                return Err(ExportError::Changed);
            }
            let bytes = object.body().ok_or(ExportError::Storage)?.bytes().await?;
            let mut found = BTreeSet::new();
            linked(key, &bytes, &mut found)?;
            Ok::<_, ExportError>(found)
        })
        .buffer_unordered(4)
        .try_fold(BTreeSet::new(), |mut all, found| async move {
            all.extend(found);
            Ok(all)
        })
        .await?;
    stream::iter(links)
        .map(|key| async move {
            let object = bucket.head(&key).await?.ok_or(ExportError::Changed)?;
            check_size(&object, &key)?;
            Ok((key, object.version()))
        })
        .buffer_unordered(4)
        .try_collect()
        .await
}

struct Download {
    // Keep the per-isolate transfer guard through streaming and cancellation.
    _transfer: Transfer,
    data: Repository,
    token: String,
    checked_at: u64,
    archive: Archive,
    before: Plan,
    pending: std::vec::IntoIter<String>,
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
            let expected = self
                .before
                .roots
                .get(key)
                .or_else(|| self.linked_versions.get(key));
            if expected != Some(&version) {
                return Err(ExportError::Changed);
            }
            let bytes = object.body().ok_or(ExportError::Storage)?.bytes().await?;
            if bytes.len() != size {
                return Err(ExportError::Storage);
            }
            let next = self.pending.next();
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
        if self.before.set_id != plan(&self.data.0, 0).await?.set_id {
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
        return problem(429, "另一份备份正在处理，请稍后重试。");
    };
    let part = form.part.unwrap_or(1);
    let before = match plan(&studio.data.0, part).await {
        Ok(plan) => plan,
        Err(error) => return error.response(),
    };
    if part == 0
        || part > before.total
        || form.set_id.as_ref().is_some_and(|id| *id != before.set_id)
        || (before.total > 1 && (form.part.is_none() || form.set_id.is_none()))
    {
        return ExportError::Changed.response();
    }
    let linked_versions = match preflight(&studio.data.0, &before.roots).await {
        Ok(versions) => versions,
        Err(error) => return error.response(),
    };
    if studio.data.session(token).await?.is_none() {
        return unauthorized(false);
    }
    let volume = (before.total > 1).then(|| Volume {
        set_id: before.set_id.clone(),
        number: part,
        total: before.total,
    });
    let filename = match &volume {
        Some(v) => format!(
            "imaginarium-{}-part-{:03}-of-{:03}.zip",
            &v.set_id[..12],
            part,
            v.total
        ),
        None => "imaginarium-private-backup.zip".to_owned(),
    };
    let mut pending = before
        .roots
        .keys()
        .chain(linked_versions.keys())
        .cloned()
        .collect::<Vec<_>>()
        .into_iter();
    let download = Download {
        _transfer: transfer,
        data: Repository(studio.data.0.clone()),
        token: token.to_owned(),
        checked_at: now_millis(),
        archive: Archive::new(pending.next(), volume)?,
        before,
        pending,
        linked_versions,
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
        &format!("attachment; filename=\"{filename}\""),
    )?;
    Ok(response)
}
