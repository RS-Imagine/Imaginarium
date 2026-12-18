//! R2 publication state. A conditional write of one gate controls both list and detail visibility.
use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap, VecDeque},
    future::Future,
    pin::Pin,
    task::Context,
};

use futures_util::future::{MaybeDone, maybe_done};
use serde::{Deserialize, Serialize};
use worker::{Include, Result};

use super::super::dates::{Dates, Original, PublishedDates};
use super::super::model::{Draft, Fields, Kind, valid_id};
use super::super::routes::{valid_legacy_slug, valid_slug};
use super::super::search_text::SearchText;
use super::aliases::AddressClaim;
use super::{
    media_usage::Commit,
    random_hex,
    repository::{Repository, absent, encode, invalid_object, matching, now_millis},
};

const PREFIX: &str = "studio/v1/publication";
const LIST_PAGE_SIZE: u32 = 20;
const SEARCH_CACHE_THRESHOLD: usize = 2 * 1024 * 1024;
// Written atomically with the short's gate, never on a draft or withdrawn entry.
const SHORT_BODY: &str = "short_body";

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

#[derive(Clone, Deserialize, Serialize)]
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
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) image_sizes: BTreeMap<String, (u32, u32)>,
    pub(super) fields: Fields,
}

impl Snapshot {
    pub(super) fn words(&self) -> usize {
        self.searchable.as_ref().map_or_else(
            || crate::word_count::from_markdown(&self.fields.markdown),
            SearchText::words,
        )
    }

    fn encode(mut self) -> Result<Vec<u8>> {
        let mut bytes = encode(&self)?;
        // The search cache duplicates the body. Omit it when it would
        // inflate large snapshots; search already derives missing caches.
        if bytes.len() > SEARCH_CACHE_THRESHOLD && self.searchable.take().is_some() {
            bytes = encode(&self)?;
        }
        if bytes.len() > crate::studio::SNAPSHOT_LIMIT && !self.image_sizes.is_empty() {
            self.image_sizes.clear();
            bytes = encode(&self)?;
        }
        // Never advance a publication gate to an unreadable snapshot.
        if bytes.len() > crate::studio::SNAPSHOT_LIMIT {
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
    pub(super) words: Option<usize>,
    // A preview hint only. The public download still verifies its live gate.
    pub(super) cover: Option<String>,
    gate_version: String,
    /// Older releases omitted byline metadata. Their published snapshots are still readable.
    pub(super) authors: Option<Vec<String>>,
    short_snapshot: Option<ListedSnapshot>,
}

#[derive(Clone)]
struct ListedSnapshot {
    visible: Visible,
}

impl ListedSnapshot {
    fn from_metadata(key: &str) -> Option<Self> {
        let (snapshot, revision) = key.split_once(':')?;
        valid_id(snapshot).then_some(Self {
            visible: Visible {
                snapshot: snapshot.to_owned(),
                revision: revision.parse().ok()?,
            },
        })
    }
}

pub(super) enum Transition {
    Committed,
    Conflict,
    Revoked,
    Taken,
    Image(&'static str),
}

// These are small, in-isolate routing hints from public reads. No draft,
// session, publication decision, body, or HTML is retained. A fresh claim
// must still identify the owner; a fresh gate version is required for every
// response. A miss (including an isolate restart) costs the original reads.
const READ_HINTS_LIMIT: usize = 64;

struct AddressHint {
    kind: Kind,
    address: String,
    id: String,
}

#[derive(Clone)]
struct SnapshotHint {
    kind: Kind,
    id: String,
    key: String,
    version: String,
    pointer: ListedSnapshot,
}

type ShortBodyRead<'a> = Pin<Box<dyn Future<Output = Option<Snapshot>> + 'a>>;

// Held only during the next request; body bytes never enter the memo.
pub(super) struct WarmShort<'a> {
    hint: SnapshotHint,
    body: Pin<Box<MaybeDone<ShortBodyRead<'a>>>>,
}

impl WarmShort<'_> {
    pub(super) fn advance(&mut self, cx: &mut Context<'_>) {
        let _ = self.body.as_mut().poll(cx);
    }

    pub(super) fn matches(&self, listed: &PublishedEntry) -> bool {
        warm_matches(listed, &self.hint)
    }
}

struct VerifiedSnapshot {
    key: String,
    version: String,
    snapshot: Snapshot,
}

impl VerifiedSnapshot {
    fn into_public(self) -> (String, Snapshot) {
        (self.key, self.snapshot)
    }
}

thread_local! {
    static ADDRESS_HINTS: RefCell<VecDeque<AddressHint>> = const { RefCell::new(VecDeque::new()) };
    static SNAPSHOT_HINTS: RefCell<VecDeque<SnapshotHint>> = const { RefCell::new(VecDeque::new()) };
    static FIRST_SHORT_HINTS: RefCell<Vec<SnapshotHint>> = const { RefCell::new(Vec::new()) };
    // The old word-count memo holds numbers only and uses the exact R2 upload version.
    static LEGACY_WORDS: RefCell<VecDeque<(String, usize)>> = const { RefCell::new(VecDeque::new()) };
}

fn remember<T>(items: &mut VecDeque<T>, value: T) {
    if items.len() >= READ_HINTS_LIMIT {
        items.pop_front();
    }
    items.push_back(value);
}

impl Repository {
    pub(super) async fn fill_article_words(&self, entry: &mut PublishedEntry) -> Result<()> {
        let Some(found) = self
            .published_list_snapshot(Kind::Article, entry, None)
            .await?
        else {
            return Ok(());
        };
        if entry.gate_version.is_empty()
            || found.version != entry.gate_version
            || found.key != entry.key
        {
            return Ok(());
        }
        let count = found.snapshot.words();
        entry.words = Some(count);
        if entry.authors.is_none() {
            entry.authors = Some(
                found
                    .snapshot
                    .fields
                    .byline()
                    .into_iter()
                    .map(str::to_owned)
                    .collect(),
            );
        }
        LEGACY_WORDS.with(|cache| {
            remember(&mut cache.borrow_mut(), (found.version, count));
        });
        Ok(())
    }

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
        let mut refs = Vec::new();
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
                image_sizes: super::media::published_image_sizes(self, &images).await,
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
                metadata.insert("words".into(), snapshot.words().to_string());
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
            refs.clone_from(&snapshot.images);
            super::media_usage::index(&mut metadata, &refs);
            if kind == Kind::Short {
                let pointer = format!("{}:{}", reference.snapshot, reference.revision);
                let used: usize = metadata
                    .iter()
                    .map(|(key, value)| key.len() + value.len())
                    .sum();
                if used + SHORT_BODY.len() + pointer.len()
                    <= super::media_usage::INDEX_METADATA_BUDGET
                {
                    metadata.insert(SHORT_BODY.to_owned(), pointer);
                }
            }
            self.0
                .put(&body_key, snapshot.encode()?)
                .only_if(absent())
                .execute()
                .await?
                .ok_or_else(invalid_object)?;
            next.visible = Some(reference);
            staged = Some(body_key);
        }

        let current = async {
            match revision {
                Some(version) => Ok(self
                    .draft_header(kind, id)
                    .await?
                    .is_some_and(|header| header.revision == version)),
                None => Ok(true),
            }
        };
        let refs = super::media_usage::References::local(refs);
        // Leave the staged copy in place if the outcome of the state write is uncertain.
        let put = self
            .0
            .put(&key, encode(&next)?)
            .custom_metadata(metadata)
            .only_if(condition)
            .execute();
        let write = self.commit_media(&refs, token_hash, current, put);
        let transition = match self.draft_write(kind, id, write).await? {
            Commit::Saved => {
                self.discard_publication_copy(old_key).await;
                return Ok(Transition::Committed);
            }
            Commit::Conflict => Transition::Conflict,
            Commit::Revoked => Transition::Revoked,
            Commit::Image(reason) => Transition::Image(reason),
        };
        self.discard_publication_copy(staged).await;
        Ok(transition)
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
        Ok(self
            .verified_snapshot(kind, address, generation)
            .await?
            .map(VerifiedSnapshot::into_public))
    }

    async fn verified_snapshot(
        &self,
        kind: Kind,
        address: &str,
        generation: Option<u64>,
    ) -> Result<Option<VerifiedSnapshot>> {
        let owner;
        let mut speculative = None;
        let mut is_alias = false;
        let id = if valid_id(address) {
            address
        } else {
            if !valid_legacy_slug(address) {
                return Ok(None);
            }
            let hint = ADDRESS_HINTS.with(|hints| {
                hints
                    .borrow()
                    .iter()
                    .rev()
                    .find(|hint| hint.kind == kind && hint.address == address)
                    .map(|hint| hint.id.clone())
            });
            let claim = slug_key(kind, address);
            let found = if let Some(hinted_id) = hint {
                let gate = state_key(kind, &hinted_id);
                let (claim, state) = futures_util::join!(
                    self.record::<AddressClaim>(&claim),
                    self.versioned_record::<Publication>(&gate),
                );
                speculative = Some((hinted_id, state));
                claim?
            } else {
                self.record::<AddressClaim>(&claim).await?
            };
            let Some((_, found)) = found else {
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
            // Ignore every speculative result whose owner could not be
            // confirmed by this request's authoritative address claim read.
            let found = match speculative.take() {
                Some((hint, result)) if hint == id => result?,
                _ => self.versioned_record::<Publication>(&key).await?,
            };
            let Some((etag, version, state)) = found else {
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
            if let Some(snapshot) = self
                .current_snapshot(kind, id, &visible, None, |head| {
                    head.etag() == etag && (version.is_empty() || head.version() == version)
                })
                .await?
            {
                if address != id {
                    ADDRESS_HINTS.with(|hints| {
                        let mut hints = hints.borrow_mut();
                        hints.retain(|hint| hint.kind != kind || hint.address != address);
                        remember(
                            &mut hints,
                            AddressHint {
                                kind,
                                address: address.to_owned(),
                                id: id.to_owned(),
                            },
                        );
                    });
                }
                if !version.is_empty() {
                    SNAPSHOT_HINTS.with(|hints| {
                        let mut hints = hints.borrow_mut();
                        hints.retain(|hint| hint.kind != kind || hint.id != id);
                        remember(
                            &mut hints,
                            SnapshotHint {
                                kind,
                                id: id.to_owned(),
                                key: canonical.to_owned(),
                                version: version.clone(),
                                pointer: ListedSnapshot { visible },
                            },
                        );
                    });
                }
                return Ok(Some(VerifiedSnapshot {
                    key: canonical.to_owned(),
                    version,
                    snapshot,
                }));
            }
        }
        Err(invalid_object())
    }

    async fn current_snapshot(
        &self,
        kind: Kind,
        id: &str,
        visible: &Visible,
        prefetched: Option<Snapshot>,
        same_gate: impl FnOnce(&worker::Object) -> bool,
    ) -> Result<Option<Snapshot>> {
        let snapshot = match prefetched {
            Some(snapshot) => Ok(Some(snapshot)),
            None => self
                .record_at_most::<Snapshot>(
                    &snapshot_key(kind, id, &visible.snapshot)?,
                    crate::studio::SNAPSHOT_LIMIT as u64,
                )
                .await
                .map(|record| record.map(|(_, snapshot)| snapshot)),
        };
        // A withdrawal or a replacement may have happened during the snapshot read.
        if !self
            .0
            .head(&state_key(kind, id))
            .await?
            .as_ref()
            .is_some_and(same_gate)
        {
            return Ok(None);
        }
        let snapshot = snapshot?.ok_or_else(invalid_object)?;
        if snapshot.revision != visible.revision || snapshot.fields.validate(kind).is_err() {
            return Err(invalid_object());
        }
        Ok(Some(snapshot))
    }

    // Remember only the first page's previously visible short body addresses.
    // LIST still decides the order, dates, pagination and which entries exist.
    pub(super) fn remember_first_shorts(&self, rows: &[PublishedEntry], limit: usize) {
        let hints = rows
            .iter()
            .take(limit)
            .filter_map(|entry| {
                let pointer = self.listed_pointer(Kind::Short, entry)?;
                Some(SnapshotHint {
                    kind: Kind::Short,
                    id: entry.id.clone(),
                    key: entry.key.clone(),
                    version: entry.gate_version.clone(),
                    pointer,
                })
            })
            .collect();
        FIRST_SHORT_HINTS.with(|recent| recent.replace(hints));
    }

    pub(super) fn warm_first_shorts(&self, enabled: bool) -> Vec<WarmShort<'_>> {
        if !enabled {
            return Vec::new();
        }
        let hints = FIRST_SHORT_HINTS.with(|recent| recent.borrow().clone());
        hints
            .into_iter()
            .filter_map(|hint| {
                let key =
                    snapshot_key(Kind::Short, &hint.id, &hint.pointer.visible.snapshot).ok()?;
                let read: ShortBodyRead<'_> = Box::pin(async move {
                    self.record_at_most::<Snapshot>(&key, crate::studio::SNAPSHOT_LIMIT as u64)
                        .await
                        .ok()
                        .flatten()
                        .map(|(_, snapshot)| snapshot)
                });
                Some(WarmShort {
                    hint,
                    body: Box::pin(maybe_done(read)),
                })
            })
            .collect()
    }

    pub(super) async fn published_short_warm(
        &self,
        listed: &PublishedEntry,
        mut warm: WarmShort<'_>,
    ) -> Result<Option<(String, Snapshot)>> {
        // Only wait for predictions chosen by the fresh LIST. Use the same
        // publication verification and fallback as all other listed reads.
        let snapshot = if warm.matches(listed) {
            warm.body.as_mut().await;
            warm.body.as_mut().take_output().flatten()
        } else {
            None
        };
        Ok(self
            .published_list_snapshot(Kind::Short, listed, snapshot)
            .await?
            .map(VerifiedSnapshot::into_public))
    }

    pub(super) async fn published_listed(
        &self,
        kind: Kind,
        listed: &PublishedEntry,
    ) -> Result<Option<(String, Snapshot)>> {
        Ok(self
            .published_list_snapshot(kind, listed, None)
            .await?
            .map(VerifiedSnapshot::into_public))
    }

    async fn published_list_snapshot(
        &self,
        kind: Kind,
        listed: &PublishedEntry,
        prefetched: Option<Snapshot>,
    ) -> Result<Option<VerifiedSnapshot>> {
        // Reuse document routing, not document bytes. LIST supplies the
        // current upload version, including for old records with no pointer
        // in metadata. HEAD after the body read must still see that upload.
        let version = &listed.gate_version;
        if let Some(hint) = self.listed_pointer(kind, listed)
            && let Ok(Some(snapshot)) = self
                .current_snapshot(kind, &listed.id, &hint.visible, prefetched, |head| {
                    head.version() == *version
                })
                .await
        {
            return Ok(Some(VerifiedSnapshot {
                key: listed.key.clone(),
                version: version.clone(),
                snapshot,
            }));
        }
        // A different gate, a withdrawn note or an unusable hint falls back
        // to a strong state read just as on a cold request.
        self.verified_snapshot(kind, &listed.id, None).await
    }

    fn listed_pointer(&self, kind: Kind, listed: &PublishedEntry) -> Option<ListedSnapshot> {
        if listed.gate_version.is_empty() {
            return None;
        }
        listed.short_snapshot.clone().or_else(|| {
            SNAPSHOT_HINTS.with(|hints| {
                hints
                    .borrow()
                    .iter()
                    .rev()
                    .find(|hint| hint.kind == kind && warm_matches(listed, hint))
                    .map(|hint| hint.pointer.clone())
            })
        })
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
            let key = match meta.remove("slug") {
                Some(name) if valid_slug(&name) => name,
                None => id.to_owned(),
                _ => return Err(invalid_object()),
            };
            let gate_version = object.version();
            let short_snapshot = if kind == Kind::Short && key == id && !gate_version.is_empty() {
                meta.get(SHORT_BODY)
                    .and_then(|key| ListedSnapshot::from_metadata(key))
            } else {
                None
            };
            // Legacy "characters" included punctuation and counted English
            // letters. Never treat it as the current count, even if nonzero.
            let mut words = meta.remove("words").and_then(|n| n.parse().ok());
            if kind == Kind::Article
                && words.is_none()
                && meta.contains_key("authors")
                && !gate_version.is_empty()
            {
                words = LEGACY_WORDS.with(|cache| {
                    cache
                        .borrow()
                        .iter()
                        .rev()
                        .find(|(v, _)| v == &gate_version)
                        .map(|(_, n)| *n)
                });
            }
            // Existing image_refs is a set, not editorial order. Only one image
            // makes a cover unambiguous. Never load snapshots to decorate a list.
            let cover = if kind == Kind::Article {
                meta.get("image_refs")
                    .and_then(|value| serde_json::from_str::<[String; 1]>(value).ok())
                    .and_then(|[key]| {
                        crate::studio_identifiers::MediaRef::from_snapshot_key(&key)
                            .map(|file| file.filename())
                    })
            } else {
                None
            };
            entries.push(PublishedEntry {
                cover,
                id: id.to_owned(),
                key,
                short_snapshot,
                words,
                gate_version,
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

fn warm_matches(listed: &PublishedEntry, hint: &SnapshotHint) -> bool {
    !listed.gate_version.is_empty()
        && hint.id == listed.id
        && hint.key == listed.key
        && hint.version == listed.gate_version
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
