//! Owner-only staging capture for native media preflight. Exact downloads
//! require a separate flag and a recent scoped manifest. No R2 writes.
use serde::Serialize;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use worker::{Env, Method, Request, Response, ResponseBody, Result, Url};

use crate::{
    cloudink_media::{
        self, LegacyGrant,
        site_assets::{SiteAsset, SiteAssets},
    },
    cloudink_r2::Release,
    cloudink_reader,
    studio_identifiers::MediaRef,
};

use super::{
    Studio,
    cloudink_attested::Envelope,
    cloudink_source::{CapturedIdentity, CapturedPublication, Failure, ReadResult, Source},
    is_local_https, missing, problem,
    repository::{Grant, now_millis},
};

#[path = "cloudink_capture_privacy.rs"]
mod privacy;

pub(super) const PREFIX: &str = "/studio/settings/cloudink-capture/";
const ENABLED_VAR: &str = "IMAGINARIUM_CLOUDINK_CAPTURE";
const CAPTURE_ORIGIN_VAR: &str = "IMAGINARIUM_CLOUDINK_CAPTURE_ORIGIN";
const BYTES_VAR: &str = "IMAGINARIUM_CLOUDINK_CAPTURE_BYTES";
const MAX_MANIFEST: usize = 32 * 1024;
const TICKET_SECONDS: u64 = 300;
const MAX_SITE_ORIGINALS: usize = 12;

#[derive(Clone, Copy, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Document<'a> {
    Article { slug: &'a str },
    Short { slug: &'a str },
    About,
    AuthorAvatar { author: &'a str },
    SiteIcon,
}

#[derive(Clone, Copy)]
enum Scope<'a> {
    Document(Document<'a>),
    SiteAssets,
}

#[derive(Serialize)]
struct Capture<'a> {
    capture_schema_version: u16,
    exact_bytes_included: bool,
    active_release_id: &'a str,
    pointer_key: &'a str,
    pointer_sha256: &'a str,
    release_key: &'a str,
    release_sha256: &'a str,
    media_slots: Vec<MediaSlot<'a>>,
    observations: Observations<'a>,
}

#[derive(Serialize)]
struct Observations<'a> {
    schema_version: u16,
    source_origin: Option<&'a str>,
    pointer: EnvelopeIdentity<'a>,
    release: EnvelopeIdentity<'a>,
    objects: Vec<Original<'a>>,
}

#[derive(Serialize)]
struct EnvelopeIdentity<'a> {
    etag: &'a str,
    version: &'a str,
    length: u64,
}

impl<'a> From<&'a Envelope> for EnvelopeIdentity<'a> {
    fn from(value: &'a Envelope) -> Self {
        Self {
            etag: &value.etag,
            version: &value.version,
            length: value.length,
        }
    }
}

#[derive(Serialize)]
struct Original<'a> {
    key: &'a str,
    #[serde(flatten)]
    identity: &'a CapturedIdentity,
    mime: &'a str,
    document: Document<'a>,
}

#[derive(Serialize)]
struct MediaSlot<'a> {
    key: &'a str,
    filename: String,
}

struct Selected {
    id: String,
    grant: LegacyGrant,
    identity: CapturedIdentity,
    mime: String,
}

struct Candidate<'a> {
    id: String,
    grant: LegacyGrant,
    expected_length: Option<u64>,
    witness: Document<'a>,
}

struct Snapshot {
    captured: CapturedPublication,
    originals: Vec<Selected>,
    manifest: Vec<u8>,
}

enum Slot<'a> {
    Manifest,
    Pointer,
    Release,
    Media(MediaRef<'a>),
}

fn setting(env: &Env, name: &str) -> Option<String> {
    env.var(name).ok().map(|value| value.to_string())
}

fn enabled(env: &Env, url: &Url) -> bool {
    let origin = url.origin().ascii_serialization();
    if setting(env, ENABLED_VAR).as_deref() != Some("true")
        || setting(env, CAPTURE_ORIGIN_VAR).as_deref() != Some(origin.as_str())
    {
        return false;
    }
    // Never select by Forwarded/X-Forwarded-Host, and make routable staging
    // explicit even when there is no configured native custom domain.
    let dedicated = cloudink_media::valid_origin(&origin)
        && url
            .host_str()
            .and_then(|host| host.split('.').next())
            .is_some_and(|label| {
                label == "cloudink-capture" || label.starts_with("cloudink-capture-")
            });
    (is_local_https(url) || dedicated)
        && ![
            "IMAGINARIUM_CLOUDINK_SOURCE_ORIGIN",
            "IMAGINARIUM_CLOUDINK_READER_PREVIEW_ORIGIN",
        ]
        .iter()
        .any(|name| setting(env, name).as_deref() == Some(origin.as_str()))
        && setting(env, "IMAGINARIUM_CUSTOM_DOMAIN")
            .is_none_or(|host| Some(host.as_str()) != url.host_str())
}

fn request(path: &str) -> Option<(Scope<'_>, Slot<'_>)> {
    let relative = path.strip_prefix(PREFIX)?;
    let (scope, slot) = match relative.split_once("/bytes/") {
        None => (relative, Slot::Manifest),
        Some((scope, "pointer")) => (scope, Slot::Pointer),
        Some((scope, "release")) => (scope, Slot::Release),
        Some((scope, slot)) => (
            scope,
            Slot::Media(MediaRef::parse(slot.strip_prefix("media/")?)?),
        ),
    };
    let scope = if scope == "site-assets" {
        Scope::SiteAssets
    } else {
        Scope::Document(document(scope)?)
    };
    Some((scope, slot))
}

fn document(relative: &str) -> Option<Document<'_>> {
    if relative == "about" {
        return Some(Document::About);
    }
    let (kind, slug) = relative.split_once('/')?;
    if !(1..=100).contains(&slug.len())
        || !slug
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
    {
        return None;
    }
    match kind {
        "article" => Some(Document::Article { slug }),
        "short" => Some(Document::Short { slug }),
        _ => None,
    }
}

pub(super) async fn run(
    env: &Env,
    studio: &Studio,
    owner: &Grant,
    url: &Url,
    request_info: &Request,
) -> Result<Response> {
    if !enabled(env, url) {
        return missing();
    }
    if request_info.method() != Method::Get {
        let mut response = problem(405, "旧站采集只支持 GET。")?;
        response.headers_mut().set("allow", "GET")?;
        return Ok(response);
    }
    let Some((scope, slot)) = request(url.path()) else {
        return missing();
    };
    if url.query().is_some() {
        return missing();
    }
    let bytes_enabled = setting(env, BYTES_VAR).as_deref() == Some("true");
    let token = if matches!(slot, Slot::Manifest) {
        None
    } else {
        if !bytes_enabled {
            return missing();
        }
        request_info.headers().get("x-cloudink-capture-ticket")?
    };
    let ticket = if matches!(slot, Slot::Manifest) {
        None
    } else {
        let Some(ticket) = token
            .as_deref()
            .and_then(|token| Ticket::check(token, owner))
        else {
            return problem(409, "请重新采集清单，再用新的采集凭据下载。");
        };
        Some(ticket)
    };
    let Some(source) = &studio.cloudink_source else {
        return problem(412, "采集环境未绑定只读 CloudInk 来源。");
    };
    let result = match ticket {
        None => manifest(source, scope, owner, bytes_enabled).await,
        Some(ticket) => download(source, scope, slot, ticket).await,
    };
    match result {
        Ok(response) => Ok(response),
        Err(Failure::Changed) => problem(409, "采集期间旧站发布版本已变化，请重新采集。"),
        Err(Failure::TooLarge) => problem(413, "采集对象或报告超出安全上限。"),
        Err(Failure::Storage) => problem(503, "暂时无法读取旧站元数据。"),
        Err(Failure::Uninitialized | Failure::Incomplete | Failure::Format) => {
            problem(422, "所选版本或原图无法安全采集，未返回源文件。")
        }
    }
}

async fn manifest(
    source: &Source,
    scope: Scope<'_>,
    owner: &Grant,
    bytes_enabled: bool,
) -> ReadResult<Response> {
    let snapshot = capture(source, scope).await?;
    source.finish_capture(&snapshot.captured).await?;
    let ticket = bytes_enabled.then(|| Ticket::issue(&snapshot.manifest, owner));
    let mut response = Response::from_bytes(snapshot.manifest)?;
    attachment(
        &mut response,
        "cloudink-capture.json",
        "application/json; charset=utf-8",
    )?;
    if let Some(ticket) = ticket {
        response
            .headers_mut()
            .set("x-cloudink-capture-ticket", &ticket)?;
    }
    Ok(response)
}

async fn capture(source: &Source, scope: Scope<'_>) -> ReadResult<Snapshot> {
    let captured = source.capture_current().await?;
    let catalog = cloudink_reader::project(&captured.active).map_err(|_| Failure::Format)?;
    let site;
    let mut candidates = match scope {
        Scope::Document(document) => {
            let markdown = canonical_body(&captured.active, &catalog, document)?;
            let (_, grants) = cloudink_media::rewrite_legacy_raster(markdown, source.origin())
                .map_err(|_| Failure::Format)?;
            grants
                .into_iter()
                .map(|(id, grant)| Candidate {
                    id,
                    grant,
                    expected_length: None,
                    witness: document,
                })
                .collect()
        }
        Scope::SiteAssets => {
            site = SiteAssets::project(&captured.active, &catalog);
            site_candidates(&site)?
        }
    };
    if candidates.is_empty() {
        return Err(Failure::Format);
    }
    candidates.sort_unstable_by(|a, b| a.grant.key.cmp(&b.grant.key));
    let mut objects = Vec::with_capacity(candidates.len());
    let mut witnesses = Vec::with_capacity(candidates.len());
    for Candidate {
        id,
        grant,
        expected_length,
        witness,
    } in candidates
    {
        let (identity, mime) = source.capture_original(&grant).await?;
        if expected_length.is_some_and(|length| length != identity.length) {
            return Err(Failure::Format);
        }
        objects.push(Selected {
            id,
            grant,
            identity,
            mime,
        });
        witnesses.push(witness);
    }
    let packet = Capture {
        capture_schema_version: 1,
        exact_bytes_included: false,
        active_release_id: &captured.active.id,
        pointer_key: &captured.pointer.key,
        pointer_sha256: &captured.pointer.sha256,
        release_key: &captured.release.key,
        release_sha256: &captured.release.sha256,
        media_slots: objects
            .iter()
            .map(|object| MediaSlot {
                key: &object.grant.key,
                filename: format!("{}.{}", object.id, object.grant.format.ext()),
            })
            .collect(),
        observations: Observations {
            schema_version: 1,
            source_origin: source.origin(),
            pointer: (&captured.pointer).into(),
            release: (&captured.release).into(),
            objects: objects
                .iter()
                .zip(witnesses)
                .map(|(object, document)| Original {
                    key: &object.grant.key,
                    identity: &object.identity,
                    mime: &object.mime,
                    document,
                })
                .collect(),
        },
    };
    let mut bytes = serde_json::to_vec(&packet).map_err(|_| Failure::Format)?;
    if bytes.len() >= MAX_MANIFEST {
        return Err(Failure::TooLarge);
    }
    bytes.push(b'\n');
    Ok(Snapshot {
        captured,
        originals: objects,
        manifest: bytes,
    })
}

fn site_candidates(site: &SiteAssets) -> ReadResult<Vec<Candidate<'_>>> {
    fn candidate<'a>(asset: &SiteAsset, witness: Document<'a>) -> Candidate<'a> {
        Candidate {
            id: asset.media_id.clone(),
            grant: asset.grant.clone(),
            expected_length: asset.expected_length,
            witness,
        }
    }
    let mut output = Vec::new();
    if let Some(icon) = site.icon() {
        // If a byline uses the same exact key, prefer the icon witness so its
        // published size hint is checked. The other scope must grant it anew.
        output.push(candidate(icon, Document::SiteIcon));
    }
    for (author, asset) in site.avatars() {
        if let Some(previous) = output.iter().find(|row| row.id == asset.media_id) {
            if previous.grant != asset.grant {
                return Err(Failure::Format);
            }
            continue;
        }
        if output.len() >= MAX_SITE_ORIGINALS {
            return Err(Failure::TooLarge);
        }
        output.push(candidate(asset, Document::AuthorAvatar { author }));
    }
    Ok(output)
}

async fn download(
    source: &Source,
    scope: Scope<'_>,
    slot: Slot<'_>,
    ticket: Ticket<'_>,
) -> ReadResult<Response> {
    let snapshot = capture(source, scope).await?;
    if fingerprint(&snapshot.manifest) != ticket.fingerprint {
        return Err(Failure::Changed);
    }
    let (body, filename) = match slot {
        Slot::Pointer => {
            let bytes = source
                .capture_exact_envelope(&snapshot.captured, true)
                .await?;
            privacy::check_pointer(&bytes, &snapshot.captured.active)?;
            (ResponseBody::Body(bytes), "published.json".to_owned())
        }
        Slot::Release => {
            let bytes = source
                .capture_exact_envelope(&snapshot.captured, false)
                .await?;
            privacy::check_release(&bytes, &snapshot.captured.active, source.origin())?;
            (
                ResponseBody::Body(bytes),
                format!("{}.json", snapshot.captured.active.id),
            )
        }
        Slot::Media(media) => {
            let selected = snapshot
                .originals
                .iter()
                .find(|item| item.id == media.id && item.grant.format == media.format)
                .ok_or(Failure::Format)?;
            let object = source
                .capture_exact_original(&selected.grant, &selected.identity, &selected.mime)
                .await?;
            let body = object.body().ok_or(Failure::Changed)?.response_body()?;
            (body, media.filename())
        }
        Slot::Manifest => return Err(Failure::Format),
    };
    source.finish_capture(&snapshot.captured).await?;
    if !Ticket::recent(ticket.issued) {
        return Err(Failure::Changed);
    }
    let mut response = Response::from_body(body)?;
    attachment(&mut response, &filename, "application/octet-stream")?;
    Ok(response)
}

fn attachment(response: &mut Response, filename: &str, mime: &str) -> Result<()> {
    response.headers_mut().set("content-type", mime)?;
    response.headers_mut().set(
        "content-disposition",
        &format!("attachment; filename=\"{filename}\""),
    )?;
    response.headers_mut().set("cache-control", "no-store")?;
    response
        .headers_mut()
        .set("x-content-type-options", "nosniff")?;
    Ok(())
}

struct Ticket<'a> {
    issued: u64,
    fingerprint: &'a str,
}

impl<'a> Ticket<'a> {
    fn issue(bytes: &[u8], owner: &Grant) -> String {
        let signed = format!("{}.{}", now_millis() / 1000, fingerprint(bytes));
        let mac = ticket_mac(&signed, owner);
        format!("{signed}.{mac}")
    }

    fn check(ticket: &'a str, owner: &Grant) -> Option<Self> {
        if ticket.len() > 150 {
            return None;
        }
        let (signed, mac) = ticket.rsplit_once('.')?;
        let (issued_text, fingerprint) = signed.split_once('.')?;
        let issued: u64 = issued_text.parse().ok()?;
        if issued.to_string() != issued_text
            || !Self::recent(issued)
            || !privacy::hex_digest(fingerprint)
            || !privacy::hex_digest(mac)
            || !bool::from(ticket_mac(signed, owner).as_bytes().ct_eq(mac.as_bytes()))
        {
            return None;
        }
        Some(Self {
            issued,
            fingerprint,
        })
    }

    fn recent(issued: u64) -> bool {
        (now_millis() / 1000)
            .checked_sub(issued)
            .is_some_and(|age| age <= TICKET_SECONDS)
    }
}

fn fingerprint(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn ticket_mac(signed: &str, owner: &Grant) -> String {
    let key = blake3::derive_key(
        "Imaginarium CloudInk exact capture session ticket v1",
        owner.csrf.as_bytes(),
    );
    blake3::keyed_hash(&key, signed.as_bytes())
        .to_hex()
        .to_string()
}

fn canonical_body<'a>(
    release: &'a Release,
    catalog: &cloudink_reader::Catalog<'a>,
    scope: Document<'_>,
) -> ReadResult<&'a str> {
    let body = match scope {
        Document::Article { slug } => catalog
            .articles
            .iter()
            .find(|row| row.slug == slug)
            .map(|row| row.markdown),
        Document::Short { slug } => catalog
            .shorts
            .iter()
            .find(|row| row.slug == slug)
            .map(|row| row.markdown),
        Document::About => cloudink_reader::about_page(release).map_err(|_| Failure::Format)?,
        Document::AuthorAvatar { .. } | Document::SiteIcon => None,
    };
    body.ok_or(Failure::Format)
}
