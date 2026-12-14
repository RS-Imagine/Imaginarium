//! Native private backup v1. A Stored ZIP of explicit Studio records.
//! Verification checks the envelope, paths, and byte integrity; it neither
//! authenticates an archive's source nor treats it as safe to restore.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fmt,
    io::{self, Cursor, Read, Seek, SeekFrom, Write},
};
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

#[path = "imaginarium_backup_graph.rs"]
mod graph;
pub use graph::{GraphCounts, GraphNotice, GraphReport};

pub const MAX_BACKUP_BYTES: usize = 8 * 1024 * 1024;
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
            Self::Zip(_) => f.write_str("ZIP 无效或使用了不支持的结构。"),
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

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    format: String,
    schema_version: u32,
    records: Vec<Record>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Record {
    path: String,
    size: usize,
    sha256: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    custom_metadata: BTreeMap<String, String>,
}

/// The verification report intentionally omits document text and R2 metadata values.
#[derive(Debug, Serialize)]
pub struct VerifiedBackup {
    pub format: &'static str,
    pub schema_version: u32,
    pub archive_bytes: usize,
    pub payload_bytes: usize,
    pub records: Vec<RecordDigest>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub graph: Option<GraphReport>,
}

#[derive(Debug, Serialize)]
pub struct RecordDigest {
    pub path: String,
    pub size: usize,
    pub sha256: String,
    /// Internal comparison data. Never serialize draft metadata in a report.
    #[serde(skip_serializing)]
    pub custom_metadata: BTreeMap<String, String>,
}

#[derive(Clone, Copy)]
enum RecordKind {
    Draft,
    Gate,
    Media,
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
                id(key) && matches!(ext, "png" | "jpg" | "webp" | "gif")
            }) =>
        {
            Some(RecordKind::Media)
        }
        ["author-avatar", key] if encoded_id(key, ".json") => Some(RecordKind::Other),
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

fn valid_metadata(kind: RecordKind, fields: &BTreeMap<String, String>) -> bool {
    fields.iter().all(|(key, _)| match kind {
        RecordKind::Draft => matches!(key.as_str(), "title" | "summary" | "updated"),
        RecordKind::Gate => matches!(
            key.as_str(),
            "visible"
                | "title"
                | "summary"
                | "slug"
                | "authors"
                | "published_at"
                | "first_published_at"
                | "date"
                | "updated"
        ),
        RecordKind::Media => key == "filename",
        RecordKind::Other => false,
    }) && fields.iter().fold(0usize, |size, (key, text)| {
        size.saturating_add(key.len()).saturating_add(text.len())
    }) <= MAX_RECORD_METADATA
}

fn check_records(records: &[Record]) -> Result<usize, BackupError> {
    if records.len() > MAX_RECORDS {
        return Err(BackupError::Invalid("备份条目超出数量上限。"));
    }
    let mut total = 0usize;
    let mut previous = None;
    for record in records {
        let kind = classify(&record.path).ok_or(BackupError::Invalid("备份含有未允许的路径。"))?;
        if previous.is_some_and(|path: &str| path >= record.path.as_str()) {
            return Err(BackupError::Invalid("备份条目重复或未按规范顺序排列。"));
        }
        previous = Some(record.path.as_str());
        if !valid_metadata(kind, &record.custom_metadata) {
            return Err(BackupError::Invalid("备份含有未允许的对象元数据。"));
        }
        if record.sha256.len() != 64
            || !record
                .sha256
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err(BackupError::Invalid("备份含有无效的 SHA-256。"));
        }
        total = total.saturating_add(record.size);
        if record.size > MAX_RECORD_BYTES || total > MAX_BACKUP_BYTES {
            return Err(BackupError::Invalid("备份超出文件或总载荷上限。"));
        }
    }
    Ok(total)
}

/// Encode logical Studio keys and immutable byte payloads in sorted order.
pub fn encode(records: BTreeMap<String, Vec<u8>>) -> Result<Vec<u8>, BackupError> {
    encode_with_metadata(records, BTreeMap::new())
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
        payload = payload.saturating_add(raw.len());
        if raw.len() > MAX_RECORD_BYTES || payload > MAX_BACKUP_BYTES {
            return Err(BackupError::Invalid("备份超出文件或总载荷上限。"));
        }
        descriptors.push(Record {
            path: path.clone(),
            size: raw.len(),
            sha256: format!("{:x}", Sha256::digest(raw)),
            custom_metadata: metadata.remove(path).unwrap_or_default(),
        });
    }
    if !metadata.is_empty() {
        return Err(BackupError::Invalid("元数据指向了未备份的对象。"));
    }
    check_records(&descriptors)?;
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

const BAD_ZIP: BackupError = BackupError::Invalid("不是规范的无压缩 Imaginarium ZIP。");

fn word(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn dword(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

// Our writer emits a single-disk Stored ZIP32 with no extra fields,
// comments, or trailing payload. Check the raw envelope as well as the ZIP
// reader: a ZIP reader may collapse duplicate central-directory names.
fn frame(bytes: &[u8]) -> Result<(usize, usize, usize), BackupError> {
    let eocd = bytes.len().checked_sub(22).ok_or(BAD_ZIP)?;
    let end = &bytes[eocd..];
    let count = usize::from(word(end, 10).ok_or(BAD_ZIP)?);
    let central = dword(end, 16).ok_or(BAD_ZIP)? as usize;
    let central_size = dword(end, 12).ok_or(BAD_ZIP)? as usize;
    if !end.starts_with(b"PK\x05\x06")
        || end.get(4..8) != Some(&[0; 4])
        || word(end, 8) != word(end, 10)
        || end.get(20..) != Some(&[0; 2])
        || !(1..=MAX_RECORDS + 1).contains(&count)
        || central.checked_add(central_size) != Some(eocd)
    {
        return Err(BAD_ZIP);
    }
    Ok((count, central, eocd))
}

fn ensure_entry(
    bytes: &[u8],
    file: &zip::read::ZipFile<'_, Cursor<&[u8]>>,
    local: usize,
    central: usize,
    boundary: usize,
) -> Result<(usize, usize), BackupError> {
    let name = file.name().as_bytes();
    let limit = if name == MANIFEST_PATH.as_bytes() {
        MAX_MANIFEST_BYTES
    } else {
        MAX_RECORD_BYTES
    };
    if file.name_raw() != name
        || file.header_start() != local as u64
        || file.central_header_start() != central as u64
        || file.size() > limit as u64
        || file.size() != file.compressed_size()
        || file.encrypted()
        || !file.is_file()
        || file
            .unix_mode()
            .is_some_and(|mode| mode & 0o170000 != 0o100000)
        || file.compression() != CompressionMethod::Stored
    {
        return Err(BAD_ZIP);
    }
    let local_header = bytes.get(local..local + 30).ok_or(BAD_ZIP)?;
    let central_header = bytes.get(central..central + 46).ok_or(BAD_ZIP)?;
    let flags = word(local_header, 6).ok_or(BAD_ZIP)?;
    let payload = local + 30 + name.len();
    if !local_header.starts_with(b"PK\x03\x04")
        || !central_header.starts_with(b"PK\x01\x02")
        || flags & !(1 << 11) != 0
        || word(central_header, 8) != Some(flags)
        || word(local_header, 8) != Some(0)
        || word(central_header, 10) != Some(0)
        || dword(local_header, 14) != Some(file.crc32())
        || dword(local_header, 18) != Some(file.size() as u32)
        || dword(local_header, 22) != Some(file.size() as u32)
        || word(local_header, 26) != Some(name.len() as u16)
        || word(local_header, 28) != Some(0)
        || word(central_header, 28) != Some(name.len() as u16)
        || central_header.get(30..36) != Some(&[0; 6])
        || bytes.get(local + 30..payload) != Some(name)
        || bytes.get(central + 46..central + 46 + name.len()) != Some(name)
        || file.data_start() != payload as u64
    {
        return Err(BAD_ZIP);
    }
    let next = payload + file.size() as usize;
    if next > boundary {
        return Err(BAD_ZIP);
    }
    Ok((next, central + 46 + name.len()))
}

/// Verify native Stored ZIP v1 without extracting any entry or changing storage.
pub fn verify<R: Read + Seek>(source: R) -> Result<VerifiedBackup, BackupError> {
    check(source, false)
}

/// Inspect a native ZIP's record graph after verifying every archived byte.
/// This does not verify provenance, inspect a destination, extract or restore.
pub fn preview<R: Read + Seek>(source: R) -> Result<VerifiedBackup, BackupError> {
    check(source, true)
}

fn check<R: Read + Seek>(
    mut source: R,
    inspect_graph: bool,
) -> Result<VerifiedBackup, BackupError> {
    let length = source.seek(SeekFrom::End(0))?;
    if length > MAX_ARCHIVE_BYTES as u64 {
        return Err(BackupError::Invalid("ZIP 超出归档大小上限。"));
    }
    source.seek(SeekFrom::Start(0))?;
    let mut bytes = Vec::with_capacity(length as usize);
    source
        .take(MAX_ARCHIVE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 != length {
        return Err(BAD_ZIP);
    }

    let (count, boundary, end) = frame(&bytes)?;
    let mut archive = ZipArchive::new(Cursor::new(bytes.as_slice()))?;
    if archive.len() != count || archive.offset() != 0 || !archive.comment().is_empty() {
        return Err(BAD_ZIP);
    }
    let (mut local, mut central) = (0, boundary);
    let mut spans = Vec::with_capacity(if inspect_graph { count - 1 } else { 0 });
    for index in 0..count {
        let file = archive.by_index_raw(index)?;
        let path_ok = if index == 0 {
            file.name() == MANIFEST_PATH
        } else {
            file.name()
                .strip_prefix(RECORDS_PREFIX)
                .is_some_and(is_record_path)
        };
        if !path_ok {
            return Err(BackupError::Invalid("备份含有未允许的 ZIP 路径。"));
        }
        (local, central) = ensure_entry(&bytes, &file, local, central, boundary)?;
        if inspect_graph && index != 0 {
            spans.push(file.data_start() as usize..local);
        }
    }
    if local != boundary || central != end {
        return Err(BAD_ZIP);
    }

    let mut manifest = Vec::new();
    archive.by_index(0)?.read_to_end(&mut manifest)?;
    let parsed: Manifest = serde_json::from_slice(&manifest)
        .map_err(|_| BackupError::Invalid("无法读取 Imaginarium 备份清单。"))?;
    if parsed.format != FORMAT || parsed.schema_version != VERSION {
        return Err(BackupError::Invalid(
            "不支持此 Imaginarium 备份格式或版本。",
        ));
    }
    // Canonical JSON rejects duplicate keys even inside a metadata map.
    if serde_json::to_vec(&parsed).ok().as_ref() != Some(&manifest) {
        return Err(BackupError::Invalid("备份清单未按规范编码或含有重复字段。"));
    }
    let payload_bytes = check_records(&parsed.records)?;
    if parsed.records.len() + 1 != count {
        return Err(BackupError::Invalid("备份文件与清单数量不符。"));
    }
    for (index, record) in parsed.records.iter().enumerate() {
        let mut file = archive.by_index(index + 1)?;
        if file.name().strip_prefix(RECORDS_PREFIX) != Some(&record.path)
            || file.size() != record.size as u64
        {
            return Err(BackupError::Invalid("备份文件与清单路径或大小不符。"));
        }
        let mut hasher = Sha256::new();
        let mut buf = [0u8; 8192];
        let mut read = 0usize;
        loop {
            let len = file.read(&mut buf)?;
            if len == 0 {
                break;
            }
            read += len;
            hasher.update(&buf[..len]);
        }
        if read != record.size || format!("{:x}", hasher.finalize()) != record.sha256 {
            return Err(BackupError::Invalid("备份条目的 SHA-256 或大小不符。"));
        }
    }
    let graph = inspect_graph.then(|| {
        graph::analyze(
            parsed
                .records
                .iter()
                .zip(spans.iter())
                .map(|(entry, span)| (entry, &bytes[span.clone()])),
        )
    });
    let digests = parsed
        .records
        .into_iter()
        .map(|record| RecordDigest {
            path: record.path,
            size: record.size,
            sha256: record.sha256,
            custom_metadata: record.custom_metadata,
        })
        .collect();
    Ok(VerifiedBackup {
        format: FORMAT,
        schema_version: VERSION,
        archive_bytes: bytes.len(),
        payload_bytes,
        records: digests,
        graph,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "0123456789abcdef0123456789abcdef";

    fn path(relative: &str) -> String {
        format!("studio/v1/{relative}")
    }

    #[test]
    fn roundtrip_with_original_paths_metadata_empty_body_and_no_secrets() {
        let content = path(&format!("drafts/articles/{ID}"));
        let body = path(&format!("bodies/articles/{ID}/{ID}.md"));
        let media = path(&format!("media/{ID}.gif"));
        let raw = BTreeMap::from([
            (content.clone(), b"{\"untouched\":true}".to_vec()),
            (body.clone(), Vec::new()),
            (media.clone(), b"synthetic GIF fixture bytes".to_vec()),
        ]);
        let metadata = BTreeMap::from([
            (
                content.clone(),
                BTreeMap::from([("title".into(), "private fixture".into())]),
            ),
            (
                media.clone(),
                BTreeMap::from([("filename".into(), "a.gif".into())]),
            ),
        ]);
        let bytes = encode_with_metadata(raw.clone(), metadata.clone()).unwrap();
        assert_eq!(bytes, encode_with_metadata(raw, metadata).unwrap());
        let result = verify(Cursor::new(&bytes)).unwrap();
        assert_eq!(result.records.len(), 3);
        assert_eq!(result.records[0].path, body);
        assert_eq!(result.records[0].size, 0);
        assert_eq!(result.records[1].path, content);
        assert_eq!(result.records[2].path, media);
        let report = serde_json::to_string(&result).unwrap();
        assert!(!report.contains("private fixture"));
        assert!(!report.contains("a.gif"));
        let mut zip = ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut manifest = String::new();
        zip.by_name(MANIFEST_PATH)
            .unwrap()
            .read_to_string(&mut manifest)
            .unwrap();
        assert!(manifest.contains("private fixture") && manifest.contains("a.gif"));
    }

    #[test]
    fn path_allowlist_accepts_current_kinds_and_blocks_credentials_and_traversal() {
        for relative in [
            format!("drafts/shorts/{ID}"),
            format!("bodies/shorts/{ID}/{ID}.md"),
            format!("publication/state/articles/{ID}.json"),
            format!("publication/snapshots/articles/{ID}/{ID}.json"),
            "publication/names/shorts/Old_Link-2.json".into(),
            format!("author-avatar/{ID}.json"),
            format!("site/icons/{ID}/180.png"),
            "site/current.json".into(),
            format!("media/{ID}.jpg"),
            format!("media/{ID}.webp"),
        ] {
            assert!(is_record_path(&path(&relative)), "{relative}");
        }
        for relative in [
            "control/session.json".into(),
            "control/login/02.json".into(),
            "credentials.json".into(),
            "site/.dev.vars".into(),
            format!("drafts/articles/{ID}.json"),
            format!("media/{ID}.html"),
            format!("site/icons/{ID}/../../control/session.json"),
            "publication/names/articles/%2e%2e.json".into(),
            "publication/names/articles/calendar.json".into(),
        ] {
            let key = path(&relative);
            assert!(!is_record_path(&key), "{relative}");
            assert!(encode(BTreeMap::from([(key, Vec::new())])).is_err());
        }
        let key = path("site/current.json");
        let meta = BTreeMap::from([(
            key.clone(),
            BTreeMap::from([("authorization".into(), "hidden".into())]),
        )]);
        assert!(encode_with_metadata(BTreeMap::from([(key, Vec::new())]), meta).is_err());
        assert!(
            encode(BTreeMap::from([(
                path("site/current.json"),
                vec![0; MAX_RECORD_BYTES + 1]
            )]))
            .is_err()
        );
    }

    #[test]
    fn rejects_corruption_duplicates_extras_and_wrong_digest() {
        let key = path("site/current.json");
        let valid = encode(BTreeMap::from([(key.clone(), b"original".to_vec())])).unwrap();
        let mut appended = valid.clone();
        appended.extend_from_slice(b"trailing");
        assert!(verify(Cursor::new(appended)).is_err());

        let mut corrupt = valid;
        let location = corrupt
            .windows(b"original".len())
            .position(|v| v == b"original")
            .unwrap();
        corrupt[location] ^= 0x42;
        assert!(verify(Cursor::new(corrupt)).is_err());

        let forged = Manifest {
            format: FORMAT.into(),
            schema_version: VERSION,
            records: vec![Record {
                path: key.clone(),
                size: 8,
                sha256: "0".repeat(64),
                custom_metadata: BTreeMap::new(),
            }],
        };
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file(MANIFEST_PATH, opts).unwrap();
        zip.write_all(&serde_json::to_vec(&forged).unwrap())
            .unwrap();
        zip.start_file(format!("{RECORDS_PREFIX}{key}"), opts)
            .unwrap();
        zip.write_all(b"original").unwrap();
        assert!(
            matches!(verify(zip.finish().unwrap()), Err(BackupError::Invalid(reason)) if reason.contains("SHA-256"))
        );

        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file(MANIFEST_PATH, opts).unwrap();
        zip.write_all(b"{}").unwrap();
        zip.start_file("records/studio/v1/control/session.json", opts)
            .unwrap();
        assert!(verify(zip.finish().unwrap()).is_err());

        let old = path("publication/names/articles/FirstA.json");
        let new = path("publication/names/articles/FirstB.json");
        let mut duplicate = encode(BTreeMap::from([
            (old.clone(), Vec::new()),
            (new.clone(), Vec::new()),
        ]))
        .unwrap();
        let from = format!("{RECORDS_PREFIX}{new}");
        let to = format!("{RECORDS_PREFIX}{old}");
        let mut replacements = 0;
        for idx in 0..=duplicate.len() - from.len() {
            if &duplicate[idx..idx + from.len()] == from.as_bytes() {
                duplicate[idx..idx + from.len()].copy_from_slice(to.as_bytes());
                replacements += 1;
            }
        }
        assert_eq!(
            replacements, 2,
            "both the local and central ZIP name are duplicated"
        );
        assert!(verify(Cursor::new(duplicate)).is_err());
    }

    #[test]
    fn empty_backup_is_valid_and_carries_no_data() {
        let bytes = encode(BTreeMap::new()).unwrap();
        let report = verify(Cursor::new(bytes)).unwrap();
        assert_eq!(report.payload_bytes, 0);
        assert!(report.records.is_empty());
    }
}
