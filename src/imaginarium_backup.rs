//! Native private backup: stored entries followed by their manifest.
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    cell::Cell,
    collections::{BTreeMap, HashMap},
    io::{self, Cursor, Read, Seek, SeekFrom, Write},
    rc::Rc,
};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

const MAX_RECORD_BYTES: usize = 2 * 1024 * 1024;
const MAX_RECORD_METADATA: usize = 4096;
const MANIFEST_PATH: &str = "manifest.json";
const RECORDS_PREFIX: &str = "records/";
const FORMAT: &str = "imaginarium-private-backup";
/// A volume is a standalone ZIP, but not a complete backup on its own.
/// Single-file backups retain their original schema and filename.
#[derive(Serialize)]
pub struct Volume {
    pub set_id: String,
    pub number: usize,
    pub total: usize,
}

#[derive(Serialize)]
struct Manifest {
    format: &'static str,
    schema_version: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    volume: Option<Volume>,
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
    Snapshot,
    Media,
    Membership,
    IconOriginal,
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
            Some(RecordKind::Snapshot)
        }
        ["media", key] => {
            let marker = key.strip_suffix(".gallery.json");
            let (id_part, ext) = marker.unwrap_or(key).split_once('.')?;
            if !id(id_part) || crate::image_format::ImageFormat::from_ext(ext).is_none() {
                return None;
            }
            Some(if marker.is_some() {
                RecordKind::Membership
            } else {
                RecordKind::Media
            })
        }
        ["author-avatar", key] if encoded_id(key, ".json") => Some(RecordKind::Author),
        ["site", "draft.json" | "current.json"] => Some(RecordKind::Other),
        ["site", "icons", owner, "original.png"] if id(owner) => Some(RecordKind::IconOriginal),
        [
            "site",
            "icons",
            owner,
            "32.png" | "180.png" | "192.png" | "512.png",
        ] if id(owner) => Some(RecordKind::Other),
        _ => None,
    }
}

/// Whether this is a native Studio content record, never a session or control key.
pub fn is_record_path(path: &str) -> bool {
    classify(path).is_some()
}

pub fn record_limit(path: &str) -> usize {
    match classify(path) {
        Some(RecordKind::Media) => usize::MAX,
        Some(RecordKind::Snapshot) => crate::studio::SNAPSHOT_LIMIT,
        _ => MAX_RECORD_BYTES,
    }
}

fn allowed_field(kind: RecordKind, key: &str) -> bool {
    match kind {
        RecordKind::Draft => matches!(
            key,
            "title" | "summary" | "updated" | "revision" | "date" | "authors" | "image_refs"
        ),
        RecordKind::Gate => matches!(
            key,
            "visible"
                | "image_refs"
                | "characters"
                | "words"
                | "title"
                | "summary"
                | "slug"
                | "authors"
                | "published_at"
                | "first_published_at"
                | "short_body"
                | "date"
                | "updated"
        ),
        RecordKind::Media => matches!(
            key,
            "filename" | "width" | "height" | "layout_size" | "media_type"
        ),
        RecordKind::IconOriginal => key == "source",
        RecordKind::Membership => key == "membership",
        RecordKind::Author => key == "profile",
        RecordKind::Snapshot | RecordKind::Other => false,
    }
}

// ZipWriter backpatches each local header before flushing it. Translate its
// absolute seeks into offsets within just that entry; released bytes are
// never seekable again. zip still owns the CRC, ZIP64 and central directory.
#[derive(Default)]
struct Window {
    offset: u64,
    entry: Cursor<Vec<u8>>,
    ready: Rc<Cell<Option<Vec<u8>>>>,
}

impl Read for Window {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        self.entry.read(bytes)
    }
}

impl Seek for Window {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        let relative = match from {
            SeekFrom::Start(pos) => SeekFrom::Start(
                pos.checked_sub(self.offset)
                    .ok_or(io::ErrorKind::InvalidInput)?,
            ),
            other => other,
        };
        let position = self.entry.seek(relative)?;
        if position > self.entry.get_ref().len() as u64 {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        Ok(self.offset + position)
    }
}

impl Write for Window {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.entry.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        if self.entry.position() != self.entry.get_ref().len() as u64 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        self.offset += self.entry.position();
        let bytes = std::mem::take(&mut self.entry).into_inner();
        if self.ready.replace(Some(bytes)).is_some() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(())
    }
}

pub struct Archive {
    zip: ZipWriter<Window>,
    ready: Rc<Cell<Option<Vec<u8>>>>,
    current: Option<String>,
    manifest: Manifest,
}

impl Archive {
    pub fn new(first: Option<String>, volume: Option<Volume>) -> io::Result<Self> {
        let window = Window::default();
        let mut archive = Self {
            ready: window.ready.clone(),
            zip: ZipWriter::new(window),
            current: None,
            manifest: Manifest {
                format: FORMAT,
                schema_version: if volume.is_some() { 2 } else { 1 },
                volume,
                records: Vec::new(),
            },
        };
        archive.zip.set_flush_on_finish_file(true);
        archive.start(first)?;
        Ok(archive)
    }

    fn start(&mut self, path: Option<String>) -> io::Result<()> {
        let name = match &path {
            Some(key) if is_record_path(key) => format!("{RECORDS_PREFIX}{key}"),
            Some(_) => return Err(io::ErrorKind::InvalidData.into()),
            None => MANIFEST_PATH.to_owned(),
        };
        self.zip.start_file(
            name,
            SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
        )?;
        self.current = path;
        Ok(())
    }

    pub fn path(&self) -> Option<&str> {
        self.current.as_deref()
    }

    /// Starting the next entry seals and releases exactly one previous entry.
    pub fn append(
        &mut self,
        data: &[u8],
        metadata: HashMap<String, String>,
        next: Option<String>,
    ) -> io::Result<Vec<u8>> {
        let path = self.current.take().ok_or(io::ErrorKind::InvalidData)?;
        let kind = classify(&path).ok_or(io::ErrorKind::InvalidData)?;
        let custom_metadata: BTreeMap<_, _> = metadata
            .into_iter()
            .filter(|(name, _)| allowed_field(kind, name))
            .collect();
        let metadata_size = custom_metadata
            .iter()
            .map(|(k, v)| k.len() + v.len())
            .sum::<usize>();
        if metadata_size > MAX_RECORD_METADATA || data.len() > record_limit(&path) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        self.manifest.records.push(Record {
            path,
            size: data.len(),
            sha256: format!("{:x}", Sha256::digest(data)),
            custom_metadata,
        });
        self.zip.write_all(data)?;
        self.start(next)?;
        self.ready
            .take()
            .ok_or_else(|| io::ErrorKind::InvalidData.into())
    }

    /// Only called after the caller verifies all source versions and the session.
    pub fn finish(mut self) -> io::Result<Vec<u8>> {
        if self.current.is_some() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        self.zip.set_flush_on_finish_file(false);
        serde_json::to_writer(&mut self.zip, &self.manifest)?;
        Ok(self.zip.finish()?.entry.into_inner())
    }
}
