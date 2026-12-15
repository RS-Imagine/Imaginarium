//! Native private backup v1. A Stored ZIP of explicit Studio records.
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fmt,
    io::{self, Cursor, Write},
};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

pub const MAX_BACKUP_BYTES: usize = 24 * 1024 * 1024;
pub const MAX_RECORD_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_RECORDS: usize = 192;
pub const MAX_ARCHIVE_BYTES: usize = MAX_BACKUP_BYTES + 1024 * 1024;
const MAX_MANIFEST_BYTES: usize = MAX_ARCHIVE_BYTES - MAX_BACKUP_BYTES - 128 * 1024;
const MAX_RECORD_METADATA: usize = 4096;
const MANIFEST_PATH: &str = "manifest.json";
const RECORDS_PREFIX: &str = "records/";
const FORMAT: &str = "imaginarium-private-backup";
const VERSION: u32 = 1;

#[derive(Debug)]
pub enum BackupError {
    Invalid(&'static str),
    Io(io::Error),
    Zip(zip::result::ZipError),
}

impl fmt::Display for BackupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(message) => f.write_str(message),
            Self::Io(err) => write!(f, "读取或组装备份失败：{err}"),
            Self::Zip(err) => write!(f, "组装 ZIP 失败：{err}"),
        }
    }
}

impl std::error::Error for BackupError {}

impl From<io::Error> for BackupError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<zip::result::ZipError> for BackupError {
    fn from(error: zip::result::ZipError) -> Self {
        Self::Zip(error)
    }
}

#[derive(Serialize)]
struct Manifest {
    format: String,
    schema_version: u32,
    records: Vec<Record>,
}

#[derive(Serialize)]
struct Record {
    path: String,
    size: usize,
    sha256: String,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    custom_metadata: BTreeMap<String, String>,
}

#[derive(Clone, Copy)]
enum RecordKind {
    Draft,
    Gate,
    Media,
    Author,
    Other,
}

fn id(input: &str) -> bool {
    input.len() == 32
        && input
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn encoded_id(input: &str, suffix: &str) -> bool {
    input.strip_suffix(suffix).is_some_and(id)
}

fn section(input: &str) -> bool {
    matches!(input, "articles" | "shorts")
}

fn address(input: &str) -> bool {
    input.strip_suffix(".json").is_some_and(|slug| {
        (1..=100).contains(&slug.len())
            && !id(slug)
            && slug != "calendar"
            && slug
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    })
}

fn classify(path: &str) -> Option<RecordKind> {
    if path.len() > 150 {
        return None;
    }
    let parts: Vec<_> = path.strip_prefix("studio/v1/")?.split('/').collect();
    match parts.as_slice() {
        ["drafts", kind, key] if section(kind) && id(key) => Some(RecordKind::Draft),
        ["bodies", kind, owner, rev] if section(kind) && id(owner) && encoded_id(rev, ".md") => {
            Some(RecordKind::Other)
        }
        ["publication", "state", kind, key] if section(kind) && encoded_id(key, ".json") => {
            Some(RecordKind::Gate)
        }
        ["publication", "names", kind, key] if section(kind) && address(key) => {
            Some(RecordKind::Other)
        }
        ["publication", "snapshots", kind, owner, rev]
            if section(kind) && id(owner) && encoded_id(rev, ".json") =>
        {
            Some(RecordKind::Other)
        }
        ["media", key]
            if key.split_once('.').is_some_and(|(key, ext)| {
                id(key) && crate::image_format::ImageFormat::from_ext(ext).is_some()
            }) =>
        {
            Some(RecordKind::Media)
        }
        ["author-avatar", key] if encoded_id(key, ".json") => Some(RecordKind::Author),
        ["site", "draft.json" | "current.json"] => Some(RecordKind::Other),
        [
            "site",
            "icons",
            owner,
            "original.png" | "32.png" | "180.png" | "192.png" | "512.png",
        ] if id(owner) => Some(RecordKind::Other),
        _ => None,
    }
}

/// Whether this is a native Studio content record, never a session or control key.
pub fn is_record_path(path: &str) -> bool {
    classify(path).is_some()
}

pub fn record_limit(path: &str) -> usize {
    if matches!(classify(path), Some(RecordKind::Media)) {
        crate::image_format::MAX_FILE
    } else {
        MAX_RECORD_BYTES
    }
}

fn valid_metadata(kind: RecordKind, fields: &BTreeMap<String, String>) -> bool {
    fields.iter().all(|(key, _)| match kind {
        RecordKind::Draft => matches!(
            key.as_str(),
            "title" | "summary" | "updated" | "revision" | "date" | "authors"
        ),
        RecordKind::Gate => matches!(
            key.as_str(),
            "visible"
                | "characters"
                | "title"
                | "summary"
                | "slug"
                | "authors"
                | "published_at"
                | "first_published_at"
                | "date"
                | "updated"
        ),
        RecordKind::Media => matches!(key.as_str(), "filename" | "width" | "height"),
        RecordKind::Author => key == "profile",
        RecordKind::Other => false,
    }) && fields.iter().fold(0usize, |size, (key, text)| {
        size.saturating_add(key.len()).saturating_add(text.len())
    }) <= MAX_RECORD_METADATA
}

/// Include the small allowlisted R2 custom metadata used by native list routes.
/// Do not pass HTTP headers, cookies, authorization tokens, or session records.
pub fn encode_with_metadata(
    records: BTreeMap<String, Vec<u8>>,
    mut metadata: BTreeMap<String, BTreeMap<String, String>>,
) -> Result<Vec<u8>, BackupError> {
    if records.len() > MAX_RECORDS || metadata.len() > MAX_RECORDS {
        return Err(BackupError::Invalid("备份条目超出数量上限。"));
    }
    let mut descriptors = Vec::with_capacity(records.len());
    let mut payload = 0usize;
    for (path, raw) in &records {
        let kind = classify(path).ok_or(BackupError::Invalid("备份含有未允许的路径。"))?;
        let custom_metadata = metadata.remove(path).unwrap_or_default();
        if !valid_metadata(kind, &custom_metadata) {
            return Err(BackupError::Invalid("备份含有未允许的对象元数据。"));
        }
        payload = payload.saturating_add(raw.len());
        if raw.len() > record_limit(path) || payload > MAX_BACKUP_BYTES {
            return Err(BackupError::Invalid("备份超出文件或总载荷上限。"));
        }
        descriptors.push(Record {
            path: path.clone(),
            size: raw.len(),
            sha256: format!("{:x}", Sha256::digest(raw)),
            custom_metadata,
        });
    }
    if !metadata.is_empty() {
        return Err(BackupError::Invalid("元数据指向了未备份的对象。"));
    }
    let manifest = Manifest {
        format: FORMAT.to_owned(),
        schema_version: VERSION,
        records: descriptors,
    };
    let manifest =
        serde_json::to_vec(&manifest).map_err(|_| BackupError::Invalid("无法组装备份清单。"))?;
    if manifest.len() > MAX_MANIFEST_BYTES {
        return Err(BackupError::Invalid("备份清单超出大小上限。"));
    }
    let names_and_headers = records
        .keys()
        .map(|key| 76 + 2 * (RECORDS_PREFIX.len() + key.len()))
        .sum::<usize>();
    let capacity = payload + manifest.len() + names_and_headers + 120;
    if capacity > MAX_ARCHIVE_BYTES {
        return Err(BackupError::Invalid("ZIP 超出归档大小上限。"));
    }
    let mut zip = ZipWriter::new(Cursor::new(Vec::with_capacity(capacity)));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    zip.start_file(MANIFEST_PATH, options)?;
    zip.write_all(&manifest)?;
    for (path, raw) in records {
        zip.start_file(format!("{RECORDS_PREFIX}{path}"), options)?;
        zip.write_all(&raw)?;
    }
    let bytes = zip.finish()?.into_inner();
    if bytes.len() > MAX_ARCHIVE_BYTES {
        return Err(BackupError::Invalid("ZIP 超出归档大小上限。"));
    }
    Ok(bytes)
}
