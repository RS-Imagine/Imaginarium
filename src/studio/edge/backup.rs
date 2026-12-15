//! A bounded owner-only backup, built in memory and never written to R2.
use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;
use serde_json::Value;
use worker::{Request, Response, Result};

use crate::imaginarium_backup::{
    MAX_BACKUP_BYTES, MAX_RECORDS, encode_with_metadata, is_record_path, record_limit,
};
use crate::studio_identifiers::valid_id;

use super::{
    Studio, accepts_csrf, invalid_form, problem, read_form, repository::Grant, unauthorized,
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
type Metadata = BTreeMap<String, BTreeMap<String, String>>;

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

#[derive(Default)]
struct Backup {
    bytes: usize,
    records: BTreeMap<String, Vec<u8>>,
    metadata: Metadata,
}

impl Backup {
    async fn read(
        &mut self,
        studio: &Studio,
        key: &str,
        expected: Option<&str>,
    ) -> ExportResult<()> {
        if self.records.contains_key(key) {
            return Ok(());
        }
        if !is_record_path(key) {
            return Err(ExportError::Storage);
        }
        if self.records.len() >= MAX_RECORDS {
            return Err(ExportError::TooLarge);
        }
        let object = studio
            .data
            .0
            .get(key.to_owned())
            .execute()
            .await?
            .ok_or(ExportError::Changed)?;
        if expected.is_some_and(|version| object.version() != version) {
            return Err(ExportError::Changed);
        }
        let size = usize::try_from(object.size()).map_err(|_| ExportError::TooLarge)?;
        if size > record_limit(key) || self.bytes.saturating_add(size) > MAX_BACKUP_BYTES {
            return Err(ExportError::TooLarge);
        }
        let selected = backup_metadata(key, object.custom_metadata()?);
        if !selected.is_empty() {
            self.metadata.insert(key.to_owned(), selected);
        }
        let data = object.body().ok_or(ExportError::Storage)?.bytes().await?;
        if data.len() != size {
            return Err(ExportError::Storage);
        }
        self.bytes += size;
        self.records.insert(key.to_owned(), data);
        Ok(())
    }
}

fn backup_metadata(
    key: &str,
    metadata: std::collections::HashMap<String, String>,
) -> BTreeMap<String, String> {
    let allowed: &[&str] = if key.starts_with("studio/v1/drafts/") {
        &["title", "summary", "updated", "revision", "date", "authors"]
    } else if key.starts_with("studio/v1/publication/state/") {
        &[
            "visible",
            "characters",
            "title",
            "summary",
            "published_at",
            "first_published_at",
            "date",
            "updated",
            "authors",
            "slug",
        ]
    } else if key.starts_with("studio/v1/author-avatar/") {
        &["profile"]
    } else if key.starts_with("studio/v1/media/") {
        &["filename", "width", "height"]
    } else {
        &[]
    };
    metadata
        .into_iter()
        .filter(|(name, _)| allowed.contains(&name.as_str()))
        .collect()
}

async fn roots(studio: &Studio) -> ExportResult<VersionSet> {
    let mut roots = BTreeMap::new();
    for &prefix in PREFIXES {
        let listing = studio
            .data
            .0
            .list()
            .prefix(prefix.to_owned())
            .limit((MAX_RECORDS + 1) as u32)
            .execute()
            .await?;
        if listing.truncated() {
            return Err(ExportError::TooLarge);
        }
        for object in listing.objects() {
            let key = object.key();
            if !is_record_path(&key) {
                return Err(ExportError::Storage);
            }
            roots.insert(key, object.version());
            if roots.len() > MAX_RECORDS {
                return Err(ExportError::TooLarge);
            }
        }
    }
    for &key in SITE_RECORDS {
        if let Some(object) = studio.data.0.head(key).await? {
            roots.insert(key.to_owned(), object.version());
        }
    }
    Ok(roots)
}

fn linked(backup: &Backup) -> ExportResult<BTreeSet<String>> {
    let mut links = BTreeSet::new();
    let json =
        |data: &[u8]| serde_json::from_slice::<Value>(data).map_err(|_| ExportError::Storage);
    for (key, data) in &backup.records {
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
        } else if SITE_RECORDS.contains(&key.as_str()) {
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
    }
    Ok(links)
}

async fn collect(studio: &Studio) -> ExportResult<Backup> {
    let before = roots(studio).await?;
    let mut backup = Backup::default();
    for (key, version) in &before {
        backup.read(studio, key, Some(version)).await?;
    }
    for path in linked(&backup)? {
        backup.read(studio, &path, None).await?;
    }
    if before != roots(studio).await? {
        return Err(ExportError::Changed);
    }
    Ok(backup)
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
    let Some(_transfer) = super::media::Transfer::begin() else {
        return problem(429, "另一张图片或备份正在处理，请稍后重试。");
    };
    let backup = match collect(studio).await {
        Ok(archive) => archive,
        Err(ExportError::TooLarge) => {
            return problem(
                413,
                "完整站点数据超过本次导出的 24 MiB 或 192 个记录限制。没有生成不完整的备份。",
            );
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
    let Ok(archive) = encode_with_metadata(backup.records, backup.metadata) else {
        return problem(503, "备份内容未通过清单校验，没有生成文件。");
    };
    let mut response = Response::from_bytes(archive)?;
    let headers = response.headers_mut();
    headers.set("content-type", "application/zip")?;
    headers.set(
        "content-disposition",
        "attachment; filename=\"imaginarium-private-backup.zip\"",
    )?;
    Ok(response)
}
