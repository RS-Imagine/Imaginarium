//! R2 publication state. A conditional write of one gate controls both list and detail visibility.
use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use worker::{Include, Result};

use super::super::dates::{Dates, Original, PublishedDates};
use super::super::model::{Draft, Fields, Kind, valid_id};
use super::super::routes::{valid_legacy_slug, valid_slug};
use super::super::search_text::SearchText;
use super::aliases::AddressClaim;
use super::{
    random_hex,
    repository::{Repository, absent, encode, invalid_object, matching, now_millis},
};

const PREFIX: &str = "studio/v1/publication";
const LIST_PAGE_SIZE: u32 = 20;
// Control characters in bounded Markdown can expand to six bytes in JSON.
const SNAPSHOT_LIMIT: u64 = 6 * crate::markdown::MARKDOWN_LIMIT as u64 + 16 * 1024;

#[derive(Default, Deserialize, Serialize)]
pub(super) struct Publication {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) original: Option<Original>,
    // Older publications can have an ID instead of a slug.
    #[serde(default)]
    pub(super) slug: Option<String>,
    pub(super) generation: u64,
    pub(super) visible: Option<Visible>,
}

#[derive(Deserialize, Serialize)]
pub(super) struct Visible {
    snapshot: String,
    pub(super) revision: u64,
}

#[derive(Deserialize, Serialize)]
pub(super) struct Snapshot {
    pub(super) revision: u64,
    // Auditable release time. It is NOT the logical publication date.
    published_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    first_published_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) searchable: Option<SearchText>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) images: Vec<String>,
    pub(super) fields: Fields,
}

impl Snapshot {
    pub(super) fn characters(&self) -> usize {
        self.searchable.as_ref().map_or_else(
            || SearchText::from_public_markdown(&self.fields.markdown).characters(),
            SearchText::characters,
        )
    }

    fn encode(mut self) -> Result<Vec<u8>> {
        let mut bytes = encode(&self)?;
        // The search cache duplicates the body. Omit it when it would
        // overflow a backup record; search already derives missing caches.
        if bytes.len() > crate::imaginarium_backup::MAX_RECORD_BYTES
            && self.searchable.take().is_some()
        {
            bytes = encode(&self)?;
        }
        // Never advance a publication gate to an unreadable snapshot.
        if bytes.len() as u64 > SNAPSHOT_LIMIT {
            return Err(invalid_object());
        }
        Ok(bytes)
    }

    pub(super) fn dates(&self, kind: Kind) -> Result<PublishedDates> {
        self.fields
            .dates
            .resolve(
                kind == Kind::Short,
                self.first_published_at.unwrap_or(self.published_at),
                self.published_at,
            )
            .map_err(|_| invalid_object())
    }
}

pub(super) struct PublishedEntry {
    pub(super) id: String,
    pub(super) key: String,
    pub(super) title: String,
    pub(super) summary: String,
    pub(super) dates: PublishedDates,
    pub(super) characters: Option<usize>,
    /// Older releases omitted byline metadata. Their published snapshots are still readable.
    pub(super) authors: Option<Vec<String>>,
}

pub(super) enum Transition {
    Committed,
    Conflict,
    Revoked,
    Taken,
}

impl Repository {
    pub(super) async fn publication(&self, kind: Kind, id: &str) -> Result<Publication> {
        let found = self.record::<Publication>(&state_key(kind, id)).await?;
        Ok(found.map_or_else(Publication::default, |(_, state)| state))
    }

    pub(super) async fn change_publication(
        &self,
        kind: Kind,
        id: &str,
        expected: u64,
        draft: Option<(Draft, Vec<String>)>,
        requested_slug: Option<String>,
        token_hash: &str,
    ) -> Result<Transition> {
        let key = state_key(kind, id);
        let (condition, prior) = self.record::<Publication>(&key).await?.map_or_else(
            || (absent(), Publication::default()),
            |(etag, state)| (matching(etag), state),
        );
        let revision = draft.as_ref().map(|(draft, _)| draft.revision);
        let current = prior.visible.as_ref().map(|visible| visible.revision);
        if expected != prior.generation || current == revision {
            return Ok(Transition::Conflict);
        }
        if let Some(slug) = &requested_slug
            && prior.slug.as_ref() != Some(slug)
        {
            if kind != Kind::Article || draft.is_none() || !valid_slug(slug) {
                return Ok(Transition::Conflict);
            }
            // An address is only a lookup hint. Readers also check the state
            // under the owner's id, so a failed or racing write cannot publish.
            let claim = slug_key(kind, slug);
            if self
                .0
                .put(&claim, encode(&id.to_owned())?)
                .only_if(absent())
                .execute()
                .await?
                .is_none()
                && self
                    .record::<AddressClaim>(&claim)
                    .await?
                    .is_none_or(|(_, owner)| owner.owner() != id)
            {
                return Ok(Transition::Taken);
            }
            // Only a previously *committed* canonical address can become an
            // alias. Before a failed/racing gate write it still identifies the
            // same owner. A losing new claim never satisfies published().
            if let Some(previous) = &prior.slug
                && !self.retain_address(kind, previous, id).await?
            {
                return Ok(Transition::Conflict);
            }
        }
        let old_key = prior
            .visible
            .as_ref()
            .map(|visible| snapshot_key(kind, id, &visible.snapshot))
            .transpose()?;
        // Upgrade a pre-date gate lazily. Capture its last known release before
        // withdrawing the snapshot; a previously withdrawn legacy gate has no date.
        let mut original = prior.original;
        if original.is_none() && old_key.is_some() {
            let Some(head) = self.0.head(&key).await? else {
                return Ok(Transition::Conflict);
            };
            let meta = head.custom_metadata()?;
            if meta.get("visible").map(String::as_str) != Some("1") {
                return Ok(Transition::Conflict);
            }
            original = Some(Original {
                date: meta.get("date").cloned(),
                first_at: metadata_times(&meta)?.0,
            });
        }
        let mut next = Publication {
            original,
            slug: requested_slug.or(prior.slug),
            generation: expected.checked_add(1).ok_or_else(invalid_object)?,
            visible: None,
        };
        let mut metadata = HashMap::from([("visible".to_owned(), "0".to_owned())]);
        let mut staged = None;
        if let Some((draft, images)) = draft {
            let released_at = now_millis() as i64;
            // Article dates are editorial metadata. Keep the actual first
            // release timestamp (and the immutable short-note time) intact.
            if kind == Kind::Article
                && let Some(original) = next.original.as_mut()
            {
                original.date.clone_from(&draft.fields.dates.date);
            }
            let Some(original) = draft
                .fields
                .dates
                .original(next.original.take(), released_at)
            else {
                return Ok(Transition::Conflict);
            };
            let reference = Visible {
                snapshot: random_hex::<16>()?,
                revision: draft.revision,
            };
            let snapshot = Snapshot {
                revision: draft.revision,
                published_at: released_at,
                first_published_at: Some(original.first_at),
                searchable: (kind == Kind::Article)
                    .then(|| SearchText::from_public_markdown(&draft.fields.markdown)),
                images,
                fields: draft.fields,
            };
            snapshot.dates(kind)?;
            let body_key = snapshot_key(kind, id, &reference.snapshot)?;
            metadata = HashMap::from([
                ("visible".to_owned(), "1".to_owned()),
                (
                    "title".to_owned(),
                    snapshot.fields.display_title(kind).to_owned(),
                ),
                (
                    "summary".to_owned(),
                    snapshot.fields.summary.chars().take(144).collect(),
                ),
                ("published_at".to_owned(), snapshot.published_at.to_string()),
                (
                    "first_published_at".to_owned(),
                    original.first_at.to_string(),
                ),
            ]);
            if kind == Kind::Article {
                metadata.insert("characters".into(), snapshot.characters().to_string());
            }
            if let Some(value) = &original.date {
                metadata.insert("date".to_owned(), value.clone());
            }
            if let Some(value) = &snapshot.fields.dates.updated {
                metadata.insert("updated".to_owned(), value.clone());
            }
            next.original = Some(original);
            let authors = snapshot.fields.byline();
            // Keep an explicit empty array so an empty new byline isn't mistaken for legacy.
            let byline = serde_json::to_string(&authors).map_err(|_| invalid_object())?;
            metadata.insert("authors".to_owned(), byline);
            if let Some(slug) = &next.slug {
                metadata.insert("slug".to_owned(), slug.clone());
            }
            if kind == Kind::Short {
                let excerpt = short_excerpt(&snapshot.fields.markdown);
                metadata.insert("summary".to_owned(), excerpt);
            }
            super::media_usage::index(&mut metadata, &snapshot.images);
            self.0
                .put(&body_key, snapshot.encode()?)
                .only_if(absent())
                .execute()
                .await?
                .ok_or_else(invalid_object)?;
            next.visible = Some(reference);
            staged = Some(body_key);
        }

        let ready = self
            .check_publication_input(kind, id, revision, token_hash)
            .await;
        if !matches!(ready, Ok(None)) {
            self.discard_publication_copy(staged).await;
            return ready.map(|result| result.expect("the input check rejected this transition"));
        }

        // Leave the staged copy in place if the outcome of the state write is uncertain.
        if self
            .0
            .put(&key, encode(&next)?)
            .custom_metadata(metadata)
            .only_if(condition)
            .execute()
            .await?
            .is_none()
        {
            self.discard_publication_copy(staged).await;
            return Ok(Transition::Conflict);
        }
        self.discard_publication_copy(old_key).await;
        Ok(Transition::Committed)
    }

    async fn check_publication_input(
        &self,
        kind: Kind,
        id: &str,
        revision: Option<u64>,
        token_hash: &str,
    ) -> Result<Option<Transition>> {
        if self.session(token_hash).await?.is_none() {
            return Ok(Some(Transition::Revoked));
        }
        if let Some(revision) = revision
            && self
                .draft_header(kind, id)
                .await?
                .map(|header| header.revision)
                != Some(revision)
        {
            return Ok(Some(Transition::Conflict));
        }
        Ok(None)
    }

    async fn discard_publication_copy(&self, key: Option<String>) {
        if let Some(key) = key {
            let _ = self.0.delete(key).await;
        }
    }

    pub(super) async fn published(
        &self,
        kind: Kind,
        address: &str,
    ) -> Result<Option<(String, Snapshot)>> {
        self.published_at_generation(kind, address, None).await
    }

    pub(super) async fn published_at_generation(
        &self,
        kind: Kind,
        address: &str,
        generation: Option<u64>,
    ) -> Result<Option<(String, Snapshot)>> {
        let owner;
        let mut is_alias = false;
        let id = if valid_id(address) {
            address
        } else {
            if !valid_legacy_slug(address) {
                return Ok(None);
            }
            let Some((_, found)) = self
                .record::<AddressClaim>(&slug_key(kind, address))
                .await?
            else {
                return Ok(None);
            };
            if !valid_id(found.owner()) {
                return Err(invalid_object());
            }
            is_alias = found.legacy();
            if !is_alias && !valid_slug(address) {
                return Ok(None);
            }
            owner = found;
            owner.owner()
        };
        let key = state_key(kind, id);
        for _ in 0..2 {
            let Some((etag, state)) = self.record::<Publication>(&key).await? else {
                return Ok(None);
            };
            if generation.is_some_and(|expected| state.generation != expected) {
                return Ok(None);
            }
            let canonical = state.slug.as_deref().unwrap_or(id);
            if !is_alias && address != id && address != canonical {
                return Ok(None);
            }
            let Some(visible) = state.visible else {
                return Ok(None);
            };
            let snapshot = self
                .record_at_most::<Snapshot>(
                    &snapshot_key(kind, id, &visible.snapshot)?,
                    SNAPSHOT_LIMIT,
                )
                .await;
            // A withdrawal or a replacement may have happened during the snapshot read.
            if self
                .0
                .head(&key)
                .await?
                .is_none_or(|head| head.etag() != etag)
            {
                continue;
            }
            let (_, snapshot) = snapshot?.ok_or_else(invalid_object)?;
            if snapshot.revision != visible.revision || snapshot.fields.validate(kind).is_err() {
                return Err(invalid_object());
            }
            return Ok(Some((canonical.to_owned(), snapshot)));
        }
        Err(invalid_object())
    }

    pub(super) async fn published_list(
        &self,
        kind: Kind,
        cursor: Option<String>,
    ) -> Result<(Vec<PublishedEntry>, Option<String>)> {
        self.published_page(kind, cursor, LIST_PAGE_SIZE).await
    }

    pub(super) async fn published_page(
        &self,
        kind: Kind,
        cursor: Option<String>,
        limit: u32,
    ) -> Result<(Vec<PublishedEntry>, Option<String>)> {
        let prefix = state_prefix(kind);
        let mut query = self
            .0
            .list()
            .prefix(&prefix)
            .include(vec![Include::CustomMetadata])
            .limit(limit);
        if let Some(cursor) = cursor {
            query = query.cursor(cursor);
        }
        let page = query.execute().await?;
        let mut entries = Vec::new();
        for object in page.objects() {
            let key = object.key();
            let Some(id) = key
                .strip_prefix(&prefix)
                .and_then(|path| path.strip_suffix(".json"))
                .filter(|id| valid_id(id))
            else {
                continue;
            };
            let mut meta = object.custom_metadata()?;
            match meta.get("visible").map(String::as_str) {
                Some("0") => continue,
                Some("1") => {}
                _ => return Err(invalid_object()),
            }
            let (first_at, released_at) = metadata_times(&meta)?;
            let dates = Dates {
                date: meta.remove("date"),
                updated: meta.remove("updated"),
            }
            .resolve(kind == Kind::Short, first_at, released_at)
            .map_err(|_| invalid_object())?;
            entries.push(PublishedEntry {
                id: id.to_owned(),
                key: match meta.remove("slug") {
                    Some(name) if valid_slug(&name) => name,
                    None => id.to_owned(),
                    _ => return Err(invalid_object()),
                },
                characters: meta.remove("characters").and_then(|n| n.parse().ok()),
                authors: meta
                    .remove("authors")
                    .map(|value| serde_json::from_str(&value).map_err(|_| invalid_object()))
                    .transpose()?,
                title: meta.remove("title").ok_or_else(invalid_object)?,
                summary: meta.remove("summary").ok_or_else(invalid_object)?,
                dates,
            });
        }
        entries.sort_by(|a, b| b.dates.at.cmp(&a.dates.at).then_with(|| b.key.cmp(&a.key)));
        // Never report complete calendar coverage for a truncated response.
        let next = if page.truncated() {
            Some(
                page.cursor()
                    .filter(|value| !value.is_empty())
                    .ok_or_else(invalid_object)?,
            )
        } else {
            None
        };
        Ok((entries, next))
    }
}

fn metadata_times(meta: &HashMap<String, String>) -> Result<(i64, i64)> {
    let release = meta
        .get("published_at")
        .and_then(|value| value.parse().ok())
        .ok_or_else(invalid_object)?;
    let first = meta
        .get("first_published_at")
        .map(|value| value.parse().map_err(|_| invalid_object()))
        .transpose()?
        .unwrap_or(release);
    Ok((first, release))
}

pub(super) fn slug_key(kind: Kind, slug: &str) -> String {
    format!("{PREFIX}/names/{}/{slug}.json", kind.segment())
}

fn state_prefix(kind: Kind) -> String {
    format!("{PREFIX}/state/{}/", kind.segment())
}

fn state_key(kind: Kind, id: &str) -> String {
    format!("{}{id}.json", state_prefix(kind))
}

fn snapshot_key(kind: Kind, id: &str, snapshot: &str) -> Result<String> {
    if !valid_id(snapshot) {
        return Err(invalid_object());
    }
    Ok(format!(
        "{PREFIX}/snapshots/{}/{id}/{snapshot}.json",
        kind.segment()
    ))
}

pub(super) fn short_excerpt(markdown: &str) -> String {
    let mut excerpt = String::new();
    for event in pulldown_cmark::Parser::new(markdown) {
        if let pulldown_cmark::Event::Text(text) | pulldown_cmark::Event::Code(text) = event {
            if !excerpt.is_empty() {
                excerpt.push(' ');
            }
            excerpt.extend(text.chars().take(144 - excerpt.chars().count()));
            if excerpt.chars().count() == 144 {
                break;
            }
        }
    }
    excerpt
}
