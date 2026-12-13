//! R2 publication state. A conditional write of one gate controls both list and detail visibility.
use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use worker::{Include, Result};

use super::super::model::{Draft, Fields, Kind, valid_id};
use super::super::routes::valid_slug;
use super::{
    random_hex,
    repository::{Repository, absent, encode, invalid_object, matching, now_millis},
};

const PREFIX: &str = "studio/v1/publication";
const LIST_PAGE_SIZE: u32 = 20;
// Control characters in bounded Markdown can expand to six bytes in JSON.
const SNAPSHOT_LIMIT: u64 = 64 * 1024;

#[derive(Default, Deserialize, Serialize)]
pub(super) struct Publication {
    // None on legacy publications. Never change a previously assigned path.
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
    pub(super) published_at: i64,
    pub(super) fields: Fields,
}

pub(super) struct PublishedEntry {
    pub(super) key: String,
    pub(super) title: String,
    pub(super) summary: String,
    pub(super) published_at: i64,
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
        draft: Option<Draft>,
        requested_slug: Option<String>,
        token_hash: &str,
    ) -> Result<Transition> {
        let key = state_key(kind, id);
        let (condition, prior) = self.record::<Publication>(&key).await?.map_or_else(
            || (absent(), Publication::default()),
            |(etag, state)| (matching(etag), state),
        );
        let revision = draft.as_ref().map(|draft| draft.revision);
        let current = prior.visible.as_ref().map(|visible| visible.revision);
        if expected != prior.generation || current == revision {
            return Ok(Transition::Conflict);
        }
        if let Some(slug) = &requested_slug {
            if expected != 0 || draft.is_none() || !valid_slug(slug) {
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
                    .record::<String>(&claim)
                    .await?
                    .is_none_or(|(_, owner)| owner != id)
            {
                return Ok(Transition::Taken);
            }
        }
        let old_key = prior
            .visible
            .as_ref()
            .map(|visible| snapshot_key(kind, id, &visible.snapshot))
            .transpose()?;
        let mut next = Publication {
            slug: prior.slug.or(requested_slug),
            generation: expected.checked_add(1).ok_or_else(invalid_object)?,
            visible: None,
        };
        let mut metadata = HashMap::from([("visible".to_owned(), "0".to_owned())]);
        let mut staged = None;
        if let Some(draft) = draft {
            let reference = Visible {
                snapshot: random_hex::<16>()?,
                revision: draft.revision,
            };
            let snapshot = Snapshot {
                revision: draft.revision,
                published_at: now_millis() as i64,
                fields: draft.fields,
            };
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
            ]);
            if let Some(slug) = &next.slug {
                metadata.insert("slug".to_owned(), slug.clone());
            }
            if kind == Kind::Short {
                let excerpt = short_excerpt(&snapshot.fields.markdown);
                metadata.insert("summary".to_owned(), excerpt);
            }
            self.0
                .put(&body_key, encode(&snapshot)?)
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
            && self.revision(kind, id).await? != Some(revision)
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
        let owner;
        let id = if valid_id(address) {
            address
        } else {
            if !valid_slug(address) {
                return Ok(None);
            }
            let Some((_, found)) = self.record::<String>(&slug_key(kind, address)).await? else {
                return Ok(None);
            };
            if !valid_id(&found) {
                return Err(invalid_object());
            }
            owner = found;
            &owner
        };
        let key = state_key(kind, id);
        for _ in 0..2 {
            let Some((etag, state)) = self.record::<Publication>(&key).await? else {
                return Ok(None);
            };
            let canonical = state.slug.as_deref().unwrap_or(id);
            if address != id && address != canonical {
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
        let prefix = state_prefix(kind);
        let mut query = self
            .0
            .list()
            .prefix(&prefix)
            .include(vec![Include::CustomMetadata])
            .limit(LIST_PAGE_SIZE);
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
            entries.push(PublishedEntry {
                key: match meta.remove("slug") {
                    Some(name) if valid_slug(&name) => name,
                    None => id.to_owned(),
                    _ => return Err(invalid_object()),
                },
                title: meta.remove("title").ok_or_else(invalid_object)?,
                summary: meta.remove("summary").ok_or_else(invalid_object)?,
                published_at: meta
                    .get("published_at")
                    .and_then(|entry| entry.parse().ok())
                    .ok_or_else(invalid_object)?,
            });
        }
        entries.sort_by_key(|entry| std::cmp::Reverse(entry.published_at));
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

fn slug_key(kind: Kind, slug: &str) -> String {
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
    pulldown_cmark::Parser::new(markdown)
        .filter_map(|event| match event {
            pulldown_cmark::Event::Text(text) | pulldown_cmark::Event::Code(text) => Some(text),
            _ => None,
        })
        .map(|text| text.to_string())
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(144)
        .collect()
}
