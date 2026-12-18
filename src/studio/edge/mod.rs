mod aliases;
#[path = "../../appearance.rs"]
mod appearance;
mod authors;
mod backup;
mod media;
mod media_usage;
mod publications;
mod publishing;
mod reader;
mod repository;
mod site;
mod site_icons;

use crate::{site::ReadingFont, time};
use std::net::{IpAddr, Ipv4Addr};

use dioxus::prelude::*;
use futures_util::{StreamExt, TryStreamExt, stream};
use http::StatusCode;
use serde::{Deserialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use worker::{Context, Env, Headers, Method, Request, Response, Result, Url, event};
use zeroize::Zeroizing;

use super::{
    LOGIN,
    dates::Dates,
    live_assets,
    model::{
        Draft, DraftFilter, DraftListRow, Fields, Kind, ListContext, PublicationFilter,
        PublicationStatus, matches_article_keyword, valid_id,
    },
    owner_login::{OwnerLogin, hex, session_hash},
    routes,
    ui::{self, SaveState},
};
use repository::{DRAFT_PAGE_SIZE, Grant, Repository, SESSION_SECONDS, Save, now_millis};

const STUDIO_THEME: &str = "/studio/theme.css";
const BUCKET_BINDING: &str = "STUDIO_BUCKET";
const VERSION_BINDING: &str = "STUDIO_VERSION_METADATA";
const USERNAME_BINDING: &str = "IMAGINARIUM_STUDIO_USERNAME";
const PASSWORD_BINDING: &str = "IMAGINARIUM_STUDIO_PASSWORD";
const COOKIE_NAME: &str = "__Host-imaginarium-studio";
const COOKIE_FLAGS: &str = "Secure; HttpOnly; SameSite=Strict; Path=/";

// Shared request context. Rendering published snapshots must not depend on
// the private sign-in configuration, and never receives the owner's secrets.
struct Studio {
    origin: String,
    data: Repository,
    swap: bool,
    theme: &'static str,
}

struct StudioAuth {
    owner: OwnerLogin,
    session_scope: String,
}

#[derive(Deserialize)]
struct VersionMetadata {
    id: String,
}

impl StudioAuth {
    fn configured(env: &Env, origin: &str) -> Option<Self> {
        let metadata = env.object_var::<VersionMetadata>(VERSION_BINDING).ok()?;
        if !valid_version_id(&metadata.id) {
            return None;
        }
        let username = Zeroizing::new(env.secret(USERNAME_BINDING).ok()?.to_string());
        let password = Zeroizing::new(env.secret(PASSWORD_BINDING).ok()?.to_string());
        Some(Self {
            session_scope: format!("{}\0{}", metadata.id, origin),
            owner: OwnerLogin::configured(&username, &password)?,
        })
    }
}

fn valid_version_id(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(index, byte)| match index {
            8 | 13 | 18 | 23 => byte == b'-',
            _ => byte.is_ascii_hexdigit(),
        })
}

// Use the routed request URL only. Never reconstruct it from forwarding headers.
fn site_origin(url: &Url) -> bool {
    let Some(host) = url.domain() else {
        return false;
    };
    url.scheme() == "https"
        && url.port().is_none()
        && host.len() <= 253
        && host.contains('.')
        && !host.ends_with(".invalid")
        && host.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

fn is_local_https(url: &Url) -> bool {
    url.scheme() == "https" && url.host_str() == Some("127.0.0.1") && url.port().is_some()
}

#[event(fetch)]
async fn fetch(mut request: Request, env: Env, ctx: Context) -> Result<Response> {
    use routes::Reader;
    let content_policy = if matches!(
        routes::reader(&request.path()),
        Reader::Home
            | Reader::List(_)
            | Reader::Numbered(..)
            | Reader::Author(..)
            | Reader::Detail(..)
            | Reader::Calendar(_)
            | Reader::Archive
            | Reader::About
            | Reader::Search
    ) {
        // Every reader document can display the same-origin GET search form.
        "default-src 'none'; style-src 'self'; font-src 'self'; img-src 'self'; manifest-src 'self'; form-action 'self'; base-uri 'none'; frame-ancestors 'none'; script-src 'self' 'wasm-unsafe-eval'; connect-src 'self'"
    } else if !routes::studio(&request.path()) {
        "default-src 'none'; style-src 'self'; font-src 'self'; img-src 'self'; manifest-src 'self'; form-action 'none'; base-uri 'none'; frame-ancestors 'none'"
    } else {
        "default-src 'none'; style-src 'self'; font-src 'self'; img-src 'self'; form-action 'self'; base-uri 'none'; frame-ancestors 'none'"
    };
    let url = request.url()?;
    let validator = request.headers().get("if-none-match")?;
    let result = if !url.username().is_empty()
        || url.password().is_some()
        || !(site_origin(&url) || is_local_https(&url))
    {
        problem(421, "请使用本站的 HTTPS 地址。")
    } else if let Ok(bucket) = env.bucket(BUCKET_BINDING) {
        let studio = Studio {
            origin: url.origin().ascii_serialization(),
            data: Repository(bucket),
            swap: routes::studio(url.path())
                && request.headers().get("x-imaginarium-view")?.as_deref() == Some("main"),
            theme: appearance::preference(&request.headers().get("cookie")?.unwrap_or_default()),
        };
        if request.method() == Method::Post
            && routes::studio(url.path())
            && url.path() != backup::EXPORT
        {
            // Give in-flight writes time to settle and release their R2
            // guards even on tab close. The shared future runs only once.
            use futures_util::FutureExt;
            use std::{cell::Cell, rc::Rc};
            let route = url.clone();
            let write = async move {
                Rc::new(Cell::new(Some(
                    dispatch(&mut request, &studio, &route, &env).await,
                )))
            }
            .shared();
            ctx.wait_until(write.clone().map(drop));
            write.await.take().ok_or_else(repository::invalid_object)?
        } else {
            dispatch(&mut request, &studio, &url, &env).await
        }
    } else {
        problem(503, "站点尚未就绪，请检查私有存储绑定。")
    };
    let mut response = match result {
        Ok(response) => response,
        Err(_) => problem(503, "Studio 暂时无法访问私有数据。")?,
    };
    // Recheck publication visibility before returning 304. Never share Studio media
    // or cache missing/withdrawn objects. Author URLs can change in place.
    let versioned_avatar = matches!(routes::reader(url.path()), Reader::Avatar(..));
    let public_image = matches!(
        routes::reader(url.path()),
        Reader::PublishedImage(..) | Reader::AuthorAvatar(..) | Reader::Avatar(..)
    ) && response.status_code() == 200;
    let cache = if public_image {
        if let Some(etag) = response.headers().get("etag")?
            && validator.is_some_and(|tags| tags.split(',').any(|t| t.trim() == etag))
        {
            response = Response::empty()?.with_status(304);
            response.headers_mut().set("etag", &etag)?;
        }
        if versioned_avatar {
            // Only this browser may reuse the version. Bound reuse after withdrawal.
            "private, max-age=3600, immutable"
        } else {
            "private, max-age=60, must-revalidate"
        }
    } else if (url.path() == STUDIO_THEME || url.path().starts_with(live_assets::PREFIX))
        && matches!(response.status_code(), 200 | 304)
        && response.headers().has("etag")?
    {
        "private, max-age=0, must-revalidate"
    } else {
        "no-store"
    };
    for (name, value) in [
        ("cache-control", cache),
        ("referrer-policy", "same-origin"),
        ("x-content-type-options", "nosniff"),
        ("x-frame-options", "DENY"),
        ("strict-transport-security", "max-age=31536000"),
    ] {
        response.headers_mut().set(name, value)?;
    }
    response
        .headers_mut()
        .set("x-robots-tag", "noindex, nofollow")?;
    if !response.headers().has("content-security-policy")? {
        response
            .headers_mut()
            .set("content-security-policy", content_policy)?;
    }
    Ok(response)
}

async fn dispatch(
    request: &mut Request,
    studio: &Studio,
    url: &Url,
    env: &Env,
) -> Result<Response> {
    if url.origin().ascii_serialization() != studio.origin || url.scheme() != "https" {
        return problem(421, "请使用 Studio 的专用 HTTPS 地址。");
    }
    let method = request.method();
    let read = matches!(method, Method::Get | Method::Head);
    if !read && method != Method::Post {
        return problem(405, "此操作不支持该请求方法。");
    }
    if method == Method::Post && !same_origin(request.headers(), &studio.origin)? {
        return problem(403, "表单来源无效，请在当前 Studio 页面重新提交。");
    }
    let path = url.path();
    if !routes::studio(path) {
        if !read {
            return Response::error("仅支持读取。", 405);
        }
        if path.starts_with(site_icons::PREFIX) {
            return site_icons::read(studio, path, method == Method::Head).await;
        }
        if let routes::Reader::PublishedImage(kind, slug, image) = routes::reader(path) {
            return media::published_download(studio, kind, slug, image, method == Method::Head)
                .await;
        }
        return reader::read(studio, url, request).await;
    }

    // Fail closed for the entire Studio namespace, including existing sessions.
    let Some(auth) = StudioAuth::configured(env, &studio.origin) else {
        return problem(503, "Studio 尚未就绪，请检查登录配置和版本绑定。");
    };
    match (path, read) {
        (STUDIO_THEME, true) => return studio_theme(request),
        (LOGIN, false) => return login(request, studio, url, &auth).await,
        _ => {}
    }
    let token_hash = cookie(request.headers())?
        .as_deref()
        .and_then(|raw| session_hash(&auth.session_scope, raw));
    drop(auth);
    let session = match token_hash {
        Some(hash) => studio.data.session(&hash).await?.map(|grant| (hash, grant)),
        None => None,
    };
    if path == LOGIN {
        return if session.is_some() {
            redirect(crate::content::STUDIO_URL)
        } else {
            login_page(studio, 200, None).await
        };
    }
    let Some((token_hash, grant)) = session else {
        return unauthorized(read);
    };
    match (path, read) {
        (site_icons::UPLOAD, false) => {
            return site_icons::upload(studio, &grant, &token_hash, request).await;
        }
        (site_icons::RESET, false) => {
            return site_icons::reset(studio, &grant, &token_hash, request).await;
        }
        (site_icons::PREVIEW, true) => {
            return site_icons::preview(studio, method == Method::Head).await;
        }
        _ => {}
    }
    if path == backup::EXPORT && !read {
        return backup::export(studio, &grant, &token_hash, request).await;
    }
    if path == site::PAGE {
        return if read {
            site::page(studio, &grant, url).await
        } else {
            site::save(studio, &grant, &token_hash, request).await
        };
    }
    if path == "/studio/settings/publish" && !read {
        return site::publish(studio, &grant, &token_hash, request).await;
    }
    if path == authors::PAGE {
        return if read {
            site::page(studio, &grant, url).await
        } else {
            authors::save(request, studio, &grant, &token_hash).await
        };
    }
    if path == media::PAGE {
        return if read {
            media::page(studio, &grant, url).await
        } else {
            media::upload(request, studio, &grant, &token_hash).await
        };
    }
    if read && let Some(file) = crate::studio_identifiers::private_media(path) {
        return media::serve(studio, file, method == Method::Head).await;
    }
    if read {
        if path.starts_with(live_assets::PREFIX) {
            return match live_assets::asset(path) {
                Some(preview) => {
                    revalidated_asset(request, preview.bytes, preview.mime, preview.etag)
                }
                None => missing(),
            };
        }
        let home = crate::content::STUDIO_URL;
        if matches!(path, "/studio/" | "/studio/articles") {
            let mut canonical = home.to_owned();
            if let Some(query) = url.query() {
                canonical.push('?');
                canonical.push_str(query);
            }
            return redirect(&canonical);
        }
        if path == home {
            let context = ListContext::parse(Kind::Article, url.query());
            return list(studio, &grant, context, url, false).await;
        }
    }
    if path == "/studio/logout" && !read {
        let form: TokenForm = match read_form(request, 4096).await {
            Ok(form) => form,
            Err(rejection) => return rejection.response(),
        };
        if !accepts_csrf(&grant, &form.csrf) {
            return invalid_form();
        }
        studio.data.logout(&grant).await?;
        return with_cookie(redirect(LOGIN)?, "", 0);
    }
    let Some(section_path) = path.strip_prefix("/studio/") else {
        return missing();
    };
    let mut parts = section_path.split('/');
    let Some(kind) = parts.next().and_then(Kind::from_segment) else {
        return missing();
    };
    let context = ListContext::parse(kind, url.query());
    match (parts.next(), parts.next(), parts.next(), read) {
        (None, None, None, true) => {
            let list_only = studio.swap
                && kind == Kind::Short
                && request.headers().get("x-imaginarium-results")?.as_deref() == Some("shorts");
            list(studio, &grant, context, url, list_only).await
        }
        (Some("new"), None, None, true) => {
            let (id, fields) = fresh_draft(kind)?;
            editor(studio, &grant, context, &id, None, &fields, SaveState::New).await
        }
        (Some("new"), None, None, false) => {
            save(request, studio, &grant, context, None, &token_hash).await
        }
        (Some(id), Some("edit"), None, false) => {
            save(request, studio, &grant, context, Some(id), &token_hash).await
        }
        (Some(id), Some("edit"), None, true) if valid_id(id) => {
            render_editor(studio, &grant, context, id, EditorSource::Stored(url)).await
        }
        (Some(id), Some("preview"), None, true) => {
            let (draft, (font, brand, _)) =
                futures_util::try_join!(studio.data.get(kind, id), site::preview_style(studio))?;
            let Some(draft) = draft else {
                return missing();
            };
            screen(
                studio,
                200,
                &grant,
                kind,
                ui::SAVED_PREVIEW_TITLE,
                ui::preview(context, &draft, font),
                brand,
            )
        }
        (Some(id), Some("publication"), None, true) => {
            publishing::manage(studio, &grant, &context, id, None).await
        }
        (Some(id), Some("legacy-link"), None, false) if kind == Kind::Article => {
            aliases::save(request, studio, &grant, &context, id, &token_hash).await
        }
        (Some(id), Some("publication"), None, false) => {
            publishing::change(request, studio, &grant, &context, id, &token_hash).await
        }
        _ => missing(),
    }
}

fn fresh_draft(kind: Kind) -> Result<(String, Fields)> {
    let now = now_millis();
    let mut fields = Fields::default();
    if kind == Kind::Short {
        fields.dates.date = time::beijing_minute(now as i64);
    }
    Ok((
        format!("{:016x}{}", u64::MAX - now, random_hex::<8>()?),
        fields,
    ))
}

fn query_number<T: std::str::FromStr>(url: &Url, parameter: &str) -> Option<T> {
    url.query_pairs()
        .find(|(name, _)| name == parameter)?
        .1
        .parse()
        .ok()
}

async fn list(
    studio: &Studio,
    grant: &Grant,
    context: ListContext,
    url: &Url,
    list_only: bool,
) -> Result<Response> {
    let kind = context.kind;
    let parameter = |key: &str| {
        url.query_pairs()
            .find_map(|(name, value)| (name == key).then_some(value))
    };
    let keyword = parameter("q");
    if keyword.as_ref().is_some_and(|value| {
        value.len() > 1024 || value.contains('\u{fffd}') || value.chars().any(char::is_control)
    }) {
        return problem(400, "关键词无效，请输入一行较短的文字。");
    }
    let filter = DraftFilter::new(
        keyword.as_deref().unwrap_or_default(),
        parameter("filter").as_deref().unwrap_or_default(),
    );
    let cursor = parameter("cursor");
    if cursor
        .as_ref()
        .is_some_and(|value| value.is_empty() || value.len() > 1024)
    {
        return problem(400, "草稿分页链接无效，请返回第一页。");
    }
    // Keep searches and refreshes list-only. A full workbench needs
    // independent presentation data; start that read alongside the R2 scan.
    let first = cursor.is_none();
    // Reserve a slot for each concurrent presentation read (roster,
    // private style, public brand). Full-text searches can load large bodies.
    let slots = match (list_only, kind, studio.swap) {
        (true, _, _) | (_, Kind::Article, true) => 6,
        (_, Kind::Article, false) => 4,
        (_, Kind::Short, true) => 4,
        (_, Kind::Short, false) => 3,
    };
    let (data, (reading_font, brand, byline_choices)) = futures_util::join!(
        list_rows(
            studio,
            kind,
            filter,
            cursor.map(|value| value.into_owned()),
            slots
        ),
        async {
            if list_only {
                Default::default()
            } else if kind == Kind::Short {
                editor_options(studio).await
            } else if studio.swap {
                Default::default()
            } else {
                let (_, brand, _) = site::preview_style(studio).await.unwrap_or_default();
                (Default::default(), brand, None)
            }
        }
    );
    let ListRows {
        rows,
        inspected,
        counts,
        next,
    } = data?;
    let total = (first && next.is_none()).then_some(inspected);
    let counts = counts.filter(|_| kind == Kind::Article && total.is_some());
    let listing = ui::draft_list(context.clone(), &rows, total, filter, counts, &grant.csrf);
    let location = kind.list_url();
    let mut destination = url.clone();
    destination.set_query(None);
    if !filter.keyword.is_empty() {
        destination
            .query_pairs_mut()
            .append_pair("q", filter.keyword);
    }
    if filter.publication != PublicationFilter::All {
        destination
            .query_pairs_mut()
            .append_pair("filter", filter.publication.value());
    }
    let first_page = match destination.query() {
        Some(query) => format!("{location}?{query}"),
        None => location.clone(),
    };
    let next = next.map(|cursor| {
        destination.query_pairs_mut().append_pair("cursor", &cursor);
        format!("{location}?{}", destination.query().unwrap_or_default())
    });
    let listing = rsx! {
        {listing}
        if !first || next.is_some() {
            nav { class: "studio-pager", aria_label: "草稿分页",
                if !first {
                    a { class: "studio-button", href: "{first_page}", "第一页" }
                }
                if let Some(next) = next {
                    a { class: "studio-button", href: "{next}", "下一页" }
                }
            }
        }
    };
    let page = if kind == Kind::Short {
        let list_url = context.list_url();
        let items = rsx! { div { id: "studio-short-list", "data-list": "{list_url}", {listing} } };
        // Search, pagination and refresh keep the real composer (including its
        // unsaved input). Skip a new draft, settings, roster reads and editor HTML.
        if list_only {
            return screen(studio, 200, grant, kind, "", items, Default::default());
        }
        let (id, fields) = fresh_draft(kind)?;
        let composer = ui::editor(
            context,
            &id,
            None,
            &fields,
            SaveState::New,
            &grant.csrf,
            ui::EditorResources {
                drafts: None,
                byline_choices,
                canonical: None,
                generation: Some(0),
                live_revision: None,
                reading_font,
            },
        );
        rsx! {
            div { id: "studio-short-workbench",
                {items}
                div { id: "studio-short-composer", {composer} }
            }
        }
    } else {
        listing
    };
    screen(studio, 200, grant, kind, "", page, brand)
}

struct ListRows {
    rows: Vec<DraftListRow>,
    inspected: usize,
    counts: Option<[usize; 3]>,
    next: Option<String>,
}

// R2 cursors follow draft creation, not publication date. Join the two LIST
// metadata indexes first. Only read individual states for the visible page
// (or when a search needs fields not present in the index).
async fn article_rows(
    studio: &Studio,
    filter: DraftFilter<'_>,
    cursor: Option<String>,
    slots: usize,
) -> Result<ListRows> {
    let kind = Kind::Article;
    let offset = cursor
        .as_deref()
        .and_then(|c| c.strip_prefix("offset-")?.parse::<usize>().ok())
        .unwrap_or(0);
    let mut live = std::collections::HashMap::new();
    let mut cursor = None;
    loop {
        let (entries, next) = studio.data.published_page(kind, cursor, 256).await?;
        live.extend(
            entries
                .into_iter()
                .map(|row| (row.id, row.dates.article_order())),
        );
        if next.is_none() {
            break;
        }
        cursor = next;
    }
    let mut drafts = Vec::new();
    let mut cursor = None;
    loop {
        let (page, next) = studio.data.list_page(kind, cursor, 256).await?;
        drafts.extend(page);
        if next.is_none() {
            break;
        }
        cursor = next;
    }
    let inspected = drafts.len();
    let published = drafts.iter().filter(|d| live.contains_key(&d.id)).count();
    let counts = Some([inspected, published, inspected - published]);
    drafts.retain(|d| filter.publication.matches(live.contains_key(&d.id)));
    drafts.sort_by_cached_key(|draft| {
        let date = live.get(&draft.id).copied();
        (
            std::cmp::Reverse(date),
            std::cmp::Reverse(date.is_none().then_some(draft.updated_at)),
            draft.id.clone(),
        )
    });
    let needle = filter.keyword.to_lowercase();
    let mut rows = Vec::new();
    let mut matched = 0;
    if needle.is_empty() {
        let skipped = offset.min(drafts.len());
        drafts.drain(..skipped);
        matched = skipped;
    }
    let mut next = None;
    let mut candidates = stream::iter(drafts)
        .map(|draft| private_list_row(studio, kind, filter.publication, &needle, draft))
        .buffered(slots.min(4));
    while let Some(row) = candidates.try_next().await? {
        let Some(row) = row else {
            continue;
        };
        matched += 1;
        if matched <= offset {
            continue;
        }
        if rows.len() == DRAFT_PAGE_SIZE as usize {
            next = Some(format!("offset-{}", matched - 1));
            break;
        }
        rows.push(row);
    }
    Ok(ListRows {
        rows,
        inspected,
        counts,
        next,
    })
}

async fn list_rows(
    studio: &Studio,
    kind: Kind,
    filter: DraftFilter<'_>,
    cursor: Option<String>,
    slots: usize,
) -> Result<ListRows> {
    if kind == Kind::Article {
        return article_rows(studio, filter, cursor, slots).await;
    }
    let mut next = cursor;
    let mut rows = Vec::new();
    let mut inspected = 0;

    let needle = filter.keyword.to_lowercase();
    // R2 cursors represent all candidates, not just matches. Bound the scan
    // and preserve the first unscanned cursor, even on a page with no hits.
    // The unfiltered list still costs one page. Subsequent filtered requests
    // can continue scanning without skipping candidates or repeating a hit.
    let pages = if filter.active() { 8 } else { 1 };
    for _ in 0..pages {
        let limit = DRAFT_PAGE_SIZE - rows.len() as u32;
        let (drafts, cursor) = studio.data.list_page(kind, next.take(), limit).await?;
        inspected += drafts.len();
        next = cursor;
        let found: Vec<_> = stream::iter(drafts)
            .map(|draft| private_list_row(studio, kind, filter.publication, &needle, draft))
            .buffered(if needle.is_empty() {
                slots
            } else {
                slots.min(4)
            })
            .try_filter_map(|draft| async move { Ok(draft) })
            .try_collect()
            .await?;
        rows.extend(found);
        if next.is_none() || rows.len() == DRAFT_PAGE_SIZE as usize {
            break;
        }
    }
    Ok(ListRows {
        rows,
        inspected,
        counts: None,
        next,
    })
}

async fn private_list_row(
    studio: &Studio,
    kind: Kind,
    filter: PublicationFilter,
    needle: &str,
    mut draft: Draft,
) -> Result<Option<DraftListRow>> {
    let state = match studio.data.publication(kind, &draft.id).await {
        Ok(state) if kind == Kind::Article || filter.matches(state.visible.is_some()) => {
            Some(state)
        }
        Ok(_) => return Ok(None),
        Err(_) if filter == PublicationFilter::All && needle.is_empty() => None,
        Err(error) => return Err(error),
    };
    if kind == Kind::Short {
        let query = super::search_text::Query::new(needle);
        // New cards are self-contained. Read the full note for older records
        // and when the match may be past the cached opening of the body.
        let matches = |draft: &Draft| {
            query.as_ref().is_none_or(|q| {
                q.matches(&draft.fields.summary)
                    || draft
                        .fields
                        .byline()
                        .into_iter()
                        .any(|name| q.matches(name))
                    || draft
                        .fields
                        .dates
                        .date
                        .as_deref()
                        .is_some_and(|date| q.matches(date))
            })
        };
        let original = state
            .as_ref()
            .and_then(|s| s.original.as_ref())
            .and_then(|date| time::beijing_minute(date.first_at));
        draft.fields.dates.date = draft.fields.dates.date.or_else(|| original.clone());
        if draft.revision == 0 || !matches(&draft) {
            let Some(full) = studio.data.get(kind, &draft.id).await? else {
                return Ok(None);
            };
            draft = full;
            draft.fields.dates.date = draft.fields.dates.date.or(original);
            draft.fields.summary = publications::short_excerpt(&draft.fields.markdown);
            if let Some(query) = &query
                && !matches(&draft)
            {
                let Some(snippet) =
                    super::search_text::SearchText::from_public_markdown(&draft.fields.markdown)
                        .snippet(query)
                else {
                    return Ok(None);
                };
                draft.fields.summary = snippet;
            }
            // Cards only need the excerpt, not a page of full-size bodies.
            draft.fields.markdown = String::new();
        }
        let publication = match &state {
            None => PublicationStatus::Unknown,
            Some(s) => match &s.visible {
                None if s.generation > 0 => PublicationStatus::Withdrawn,
                None => PublicationStatus::Draft,
                Some(live) if live.revision == draft.revision => PublicationStatus::Published,
                Some(live) if live.revision < draft.revision => PublicationStatus::Changed,
                _ => PublicationStatus::Unknown,
            },
        };
        let publish_generation = state
            .filter(|_| {
                matches!(
                    publication,
                    PublicationStatus::Draft
                        | PublicationStatus::Withdrawn
                        | PublicationStatus::Changed
                )
            })
            .map(|s| s.generation);
        return Ok(Some(DraftListRow {
            draft,
            publication,
            publish_generation,
            article_path: None,
        }));
    }
    let article_path = state
        .as_ref()
        .filter(|s| s.generation > 0)
        .map(|s| routes::detail_path(kind, s.slug.as_deref().unwrap_or(&draft.id)));
    let path = article_path.as_deref().unwrap_or_default();
    // Older list entries lack a revision. A metadata summary may also be
    // truncated, so check the full header before rejecting a keyword.
    if draft.revision == 0
        || (!needle.is_empty()
            && !matches_article_keyword(&draft.fields.title, &draft.fields.summary, path, needle))
    {
        let Some(header) = studio.data.draft_header(kind, &draft.id).await? else {
            return Ok(None);
        };
        draft.revision = header.revision;
        draft.fields.dates = header.dates();
        draft.fields.title = header.title;
        draft.fields.summary = header.summary;
        draft.fields.slug = header.slug;
        draft.fields.authors = header.authors;
        draft.fields.author_names = header.author_names;
        draft.updated_at = header.updated_at;
    }
    if !needle.is_empty()
        && !matches_article_keyword(&draft.fields.title, &draft.fields.summary, path, needle)
        && !draft
            .fields
            .slug
            .as_ref()
            .is_some_and(|slug| slug.contains(needle))
    {
        return Ok(None);
    }
    if draft.fields.dates.date.is_none()
        && let Some(original) = state.as_ref().and_then(|s| s.original.as_ref())
    {
        draft.fields.dates.date = original.date.clone().or_else(|| {
            time::beijing_time(original.first_at).map(|day| day.date_naive().to_string())
        });
    }
    let publication = match &state {
        Some(s) => match &s.visible {
            None if s.generation > 0 => PublicationStatus::Withdrawn,
            None => PublicationStatus::Draft,
            Some(live) if live.revision > 0 && live.revision == draft.revision => {
                PublicationStatus::Published
            }
            Some(live) if live.revision > 0 && live.revision < draft.revision => {
                PublicationStatus::Changed
            }
            _ => PublicationStatus::Unknown,
        },
        None => PublicationStatus::Unknown,
    };
    Ok(Some(DraftListRow {
        draft,
        publication,
        publish_generation: None,
        article_path,
    }))
}

#[derive(Deserialize)]
struct LoginForm {
    #[serde(default)]
    username: String,
    #[serde(default)]
    password: String,
}

async fn login(
    request: &mut Request,
    studio: &Studio,
    url: &Url,
    auth: &StudioAuth,
) -> Result<Response> {
    // Cloudflare supplies this header for Internet requests. Local TLS has one loopback source.
    let client = request
        .headers()
        .get("cf-connecting-ip")?
        .and_then(|ip| ip.parse::<IpAddr>().ok())
        .or_else(|| is_local_https(url).then_some(Ipv4Addr::LOCALHOST.into()));
    let Some(client) = client else {
        return problem(403, "无法确认此登录请求的来源。");
    };
    let form: LoginForm = match read_form(request, 4096).await {
        Ok(form) => form,
        Err(rejection) => return rejection.response(),
    };
    let username = Zeroizing::new(form.username);
    let password = Zeroizing::new(form.password);
    // Reserve an attempt before comparing either credential, including when both are correct.
    if let Some(delay) = studio
        .data
        .reserve_login_attempt(login_group(client))
        .await?
    {
        let mut response =
            login_page(studio, 429, Some("当前来源尝试次数过多，请稍后重试。")).await?;
        response
            .headers_mut()
            .set("retry-after", &delay.to_string())?;
        return Ok(response);
    }
    if !auth.owner.accepts(&username, &password) {
        return login_page(studio, 401, Some("账号或密码不正确。")).await;
    }
    let raw = random_hex::<32>()?;
    let hash = session_hash(&auth.session_scope, &raw).expect("generated token is valid");
    let csrf = random_hex::<32>()?;
    studio.data.start_session(&hash, &csrf).await?;
    with_cookie(redirect(crate::content::STUDIO_URL)?, &raw, SESSION_SECONDS)
}

fn login_group(client: IpAddr) -> u8 {
    // Only the resulting four-bit bucket number is used for storage, independent of credentials.
    let digest = match client.to_canonical() {
        IpAddr::V4(address) => Sha256::digest(address.octets()),
        IpAddr::V6(address) => Sha256::digest(&address.octets()[..8]),
    };
    digest[0] % 16
}

#[derive(Deserialize)]
struct TokenForm {
    csrf: String,
}

#[derive(Deserialize)]
struct DraftForm {
    csrf: String,
    date: Option<String>,
    updated: Option<String>,
    draft_id: Option<String>,
    revision: Option<u64>,
    #[serde(default)]
    title: String,
    slug: Option<String>,
    // Plain saves (including autosave) never carry a publication generation.
    publish: Option<u64>,
    withdraw: Option<u64>,
    delete: Option<u64>,
    #[serde(default)]
    summary: String,
    #[serde(default)]
    authors: String,
    author_names: Option<String>,
    markdown: String,
}

async fn save(
    request: &mut Request,
    studio: &Studio,
    grant: &Grant,
    context: ListContext,
    id: Option<&str>,
    token_hash: &str,
) -> Result<Response> {
    let kind = context.kind;
    // Native form posts turn LF into %0D%0A. Other UTF-8 bytes take at
    // most three wire bytes each. Keep this allowance local to draft saves.
    const FORM_LIMIT: usize = 6 * crate::markdown::MARKDOWN_LIMIT + 24 * 1024;
    let form: DraftForm = match read_form(request, FORM_LIMIT).await {
        Ok(form) => form,
        Err(rejection) => return rejection.response(),
    };
    if !accepts_csrf(grant, &form.csrf) {
        return invalid_form();
    }
    // Do not feed a body-sized author list into deduplication or echo
    // unbounded fields back into the HTML error page.
    if [
        form.title.as_str(),
        &form.summary,
        &form.authors,
        form.author_names.as_deref().unwrap_or_default(),
        form.slug.as_deref().unwrap_or_default(),
        form.date.as_deref().unwrap_or_default(),
        form.updated.as_deref().unwrap_or_default(),
    ]
    .iter()
    .any(|field| field.len() > 4096)
    {
        return problem(413, "标题、摘要、署名或日期过长，请检查后再保存。");
    }
    let (id, revision) = match (id, form.draft_id.as_deref(), form.revision) {
        (None, Some(id), None) if valid_id(id) => (id, None),
        (Some(id), None, Some(revision))
            if valid_id(id) && (1..=9_007_199_254_740_991).contains(&revision) =>
        {
            (id, Some(revision))
        }
        _ => return problem(400, "草稿版本缺失，请重新打开编辑页。"),
    };
    if let Some(generation) = form.delete {
        use media_usage::Commit;
        let Some(revision) = revision else {
            return invalid_form();
        };
        if form.publish.is_some() || form.withdraw.is_some() {
            return invalid_form();
        }
        return match studio
            .data
            .delete_draft(kind, id, revision, generation, token_hash)
            .await
        {
            Ok(Commit::Saved) => redirect(&context.list_url()),
            Ok(Commit::Revoked) => unauthorized(false),
            Ok(_) => problem(
                409,
                "草稿或发布状态已变化，未删除。请刷新后核对，已发布的稿件需先撤回。",
            ),
            Err(_) => problem(503, "暂时无法确认删除结果，请刷新列表核对。"),
        };
    }
    if (kind == Kind::Short && (form.slug.is_some() || form.withdraw.is_some()))
        || (form.withdraw.is_some() && (form.publish.is_some() || revision.is_none()))
    {
        return invalid_form();
    }
    let prior = match revision {
        Some(expected) => studio
            .data
            .draft_header(kind, id)
            .await?
            .filter(|header| header.revision == expected),
        None => None,
    };
    let prior_dates = prior.as_ref().map(|p| p.dates());
    // Accept older native date forms as well as the editor's yyyy/mm/dd.
    // Persist only ISO civil dates. Short notes keep their Beijing wall time.
    let normalize_date = |input: Option<String>| match kind {
        Kind::Article => input.map(|value| value.replace('/', "-")),
        Kind::Short => input,
    };
    let dates = Dates::form(
        normalize_date(form.date),
        normalize_date(form.updated),
        prior_dates.as_ref(),
    );
    let mut author_names = form.author_names.as_deref().map(Fields::author_names);
    let mut legacy_byline = form.authors;
    if let (Some(input), Some(prior)) = (&form.author_names, &prior)
        && prior.author_names.is_none()
        && input.replace("\r\n", "\n") == prior.authors.trim()
    {
        // Preserve an existing single-value byline verbatim when the editor
        // didn't touch it. It may exceed the new per-author length limit.
        author_names = None;
        legacy_byline = prior.authors.clone();
    } else if author_names.is_some() {
        legacy_byline.clear();
    }
    let slug = form
        .slug
        .map(|s| s.trim().to_owned())
        .or_else(|| prior.as_ref().and_then(|p| p.slug.clone()))
        .filter(|s| !s.is_empty());
    let mut fields = Fields {
        dates,
        slug,
        title: if kind == Kind::Article {
            form.title
        } else {
            // Existing native notes may have a title. Keep it for backup only.
            prior.map(|p| p.title).unwrap_or_default()
        },
        summary: form.summary,
        authors: legacy_byline,
        author_names,
        markdown: form.markdown,
    };
    fields.normalize(kind);
    if fields.markdown.len() > crate::markdown::MARKDOWN_LIMIT {
        return problem(413, crate::markdown_limits::TOO_LONG);
    }
    if let Some(generation) = form.withdraw {
        // Taking a release offline must not depend on the current working
        // copy being valid. Only the publication generation is consumed.
        use publications::Transition;
        let state = match studio
            .data
            .change_publication(kind, id, generation, None, None, token_hash)
            .await
        {
            Ok(Transition::Committed) => SaveState::Withdrawn,
            Ok(Transition::Revoked) => return unauthorized(false),
            Ok(_) => SaveState::Error(
                StatusCode::CONFLICT,
                "发布状态已变化，未撤回。请核对后再试。",
            ),
            Err(_) => SaveState::Error(
                StatusCode::SERVICE_UNAVAILABLE,
                "暂时无法确认撤回结果。请核对公开版本。",
            ),
        };
        return editor(studio, grant, context, id, revision, &fields, state).await;
    }
    let validation = if kind == Kind::Short
        && let Some(prior) = prior_dates
        && prior.date != fields.dates.date
        && studio.data.publication(kind, id).await?.generation != 0
    {
        fields.dates.date = prior.date;
        Err("首次发布后不能改动原发布时间。")
    } else if kind == Kind::Article
        && fields
            .slug
            .as_deref()
            .is_some_and(|s| !routes::valid_slug(s))
    {
        Err("文章地址只支持小写英文和数字，可用单个连字符分隔，不能使用 calendar 或稿件 ID。")
    } else if kind == Kind::Article && form.publish.is_some() && fields.slug.is_none() {
        Err("请在「文章信息」中填写文章地址，再发布。")
    } else {
        fields.validate_write(kind)
    };
    let pending = match (validation, form.publish) {
        (Err(message), _) => Err(message),
        (Ok(()), Some(generation)) => media::validate_public_images(studio, &fields.markdown)?
            .map(|images| Some((generation, images))),
        (Ok(()), None) => Ok(None),
    };
    let pending = match pending {
        Ok(pending) => pending,
        Err(message) => {
            return editor(
                studio,
                grant,
                context,
                id,
                revision,
                &fields,
                SaveState::Error(StatusCode::UNPROCESSABLE_ENTITY, message),
            )
            .await;
        }
    };
    match studio
        .data
        .save(kind, id, revision, &fields, token_hash)
        .await
    {
        Ok(Save::Saved { revision: next, at }) => {
            if let Some((generation, images)) = pending {
                use publications::Transition;
                let draft = Draft {
                    id: id.to_owned(),
                    revision: next,
                    updated_at: at,
                    fields: fields.clone(),
                };
                let result = studio
                    .data
                    .change_publication(
                        kind,
                        id,
                        generation,
                        Some((draft, images)),
                        fields.slug.clone(),
                        token_hash,
                    )
                    .await;
                let message = match result {
                    Ok(Transition::Committed) if studio.swap => {
                        let response = editor(
                            studio,
                            grant,
                            context,
                            id,
                            Some(next),
                            &fields,
                            SaveState::Saved {
                                at,
                                just_saved: true,
                                warning: None,
                            },
                        )
                        .await?;
                        return publishing::acknowledge(
                            studio, kind, id, next, generation, response,
                        )
                        .await;
                    }
                    Ok(Transition::Committed) => return redirect(&context.saved_url(id, next)),
                    Ok(Transition::Revoked) => return unauthorized(false),
                    Ok(Transition::Image(_)) => {
                        "草稿已保存，图片已变化，未发布。请核对图库后重试。"
                    }
                    Ok(Transition::Taken) => "草稿已保存，但文章地址已被占用。请换一个地址再发布。",
                    Ok(Transition::Conflict) => "草稿已保存，但发布状态有变化。请核对后重新发布。",
                    Err(_) => "草稿已保存，暂时无法确认发布结果。请到列表核对。",
                };
                // Saving and releasing are separate conditional writes. Return
                // the committed revision even if publication did not succeed.
                return editor(
                    studio,
                    grant,
                    context,
                    id,
                    Some(next),
                    &fields,
                    SaveState::Saved {
                        at,
                        just_saved: true,
                        warning: Some(message),
                    },
                )
                .await;
            }
            // For the mounted editor, acknowledge exactly the revision written
            // (including an idempotent first-save retry). A redirect would
            // re-read the session, header and body, possibly from a newer save.
            if studio.swap {
                return editor(
                    studio,
                    grant,
                    context,
                    id,
                    Some(next),
                    &fields,
                    SaveState::Saved {
                        at,
                        just_saved: true,
                        warning: None,
                    },
                )
                .await;
            }
            redirect(&context.saved_url(id, next))
        }
        Ok(Save::Revoked) => unauthorized(false),
        Ok(Save::Missing) => missing(),
        Ok(Save::Image(reason)) => {
            editor(
                studio,
                grant,
                context,
                id,
                revision,
                &fields,
                SaveState::Error(StatusCode::UNPROCESSABLE_ENTITY, reason),
            )
            .await
        }
        Ok(Save::Conflict) => {
            editor(
                studio,
                grant,
                context,
                id,
                revision,
                &fields,
                SaveState::Error(
                    StatusCode::CONFLICT,
                    "草稿已在另一个页面更新。请先复制当前改动，再重新打开草稿。",
                ),
            )
            .await
        }
        Err(_) => {
            editor(
                studio,
                grant,
                context,
                id,
                revision,
                &fields,
                SaveState::Error(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "暂时无法写入草稿，下面的内容已保留。请稍后重试。",
                ),
            )
            .await
        }
    }
}

enum FormRejection {
    Invalid,
    MediaType,
    TooLarge,
}

impl FormRejection {
    fn response(self) -> Result<Response> {
        match self {
            Self::Invalid => problem(400, "无法读取表单，请返回编辑页重试。"),
            Self::MediaType => problem(415, "请从 Studio 页面提交表单。"),
            Self::TooLarge => problem(413, "表单过大，请缩短正文后重试。"),
        }
    }
}

async fn read_form<T: DeserializeOwned>(
    request: &mut Request,
    limit: usize,
) -> std::result::Result<T, FormRejection> {
    let tag = request
        .headers()
        .get("content-type")
        .map_err(|_| FormRejection::Invalid)?;
    if !tag
        .as_deref()
        .and_then(|value| value.split(';').next())
        .is_some_and(|value| value.trim() == "application/x-www-form-urlencoded")
    {
        return Err(FormRejection::MediaType);
    }
    let body = read_body(request, limit).await?;
    serde_urlencoded::from_bytes(&body).map_err(|_| FormRejection::Invalid)
}

async fn read_body(
    request: &mut Request,
    limit: usize,
) -> std::result::Result<Zeroizing<Vec<u8>>, FormRejection> {
    if request
        .headers()
        .get("content-length")
        .map_err(|_| FormRejection::Invalid)?
        .and_then(|value| value.parse::<u64>().ok())
        .is_some_and(|length| length > limit as u64)
    {
        return Err(FormRejection::TooLarge);
    }
    let mut body = Zeroizing::new(Vec::new());
    let mut stream = request.stream().map_err(|_| FormRejection::Invalid)?;
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|_| FormRejection::Invalid)?;
        if chunk.len() > limit - body.len() {
            return Err(FormRejection::TooLarge);
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

fn same_origin(headers: &Headers, origin: &str) -> Result<bool> {
    if let Some(value) = headers.get("origin")? {
        return Ok(value == origin);
    }
    Ok(headers
        .get("referer")?
        .as_deref()
        .and_then(|url| url.strip_prefix(origin))
        .is_some_and(|path| path.starts_with('/')))
}

fn cookie(headers: &Headers) -> Result<Option<String>> {
    let Some(cookies) = headers.get("cookie")? else {
        return Ok(None);
    };
    let mut ids = cookies
        .split(';')
        .filter_map(|pair| pair.trim().split_once('='))
        .filter_map(|(name, value)| (name == COOKIE_NAME).then_some(value));
    let id = ids.next().map(str::to_owned);
    Ok(if ids.next().is_none() { id } else { None })
}

fn accepts_csrf(grant: &Grant, csrf: &str) -> bool {
    bool::from(grant.csrf.as_bytes().ct_eq(csrf.as_bytes()))
}

fn random_hex<const N: usize>() -> Result<String> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes)
        .map_err(|_| worker::Error::RustError("randomness unavailable".to_owned()))?;
    Ok(hex(&bytes))
}

fn with_cookie(mut response: Response, token: &str, age: u64) -> Result<Response> {
    response.headers_mut().set(
        "set-cookie",
        &format!("{COOKIE_NAME}={token}; {COOKIE_FLAGS}; Max-Age={age}"),
    )?;
    Ok(response)
}

fn studio_theme(request: &Request) -> Result<Response> {
    const CSS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/studio.css"));
    static ETAG: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| static_etag(CSS));
    revalidated_asset(request, CSS, "text/css; charset=utf-8", &ETAG)
}

pub(super) fn static_etag(bytes: &[u8]) -> String {
    format!(r#"W/"{}""#, blake3::hash(bytes))
}

fn revalidated_asset(request: &Request, bytes: &[u8], mime: &str, etag: &str) -> Result<Response> {
    let unchanged = request.headers().get("if-none-match")?.is_some_and(|tags| {
        tags.split(',')
            .map(str::trim)
            .any(|tag| tag == "*" || tag == etag || tag == &etag[2..])
    });
    let mut response = if unchanged || request.method() == Method::Head {
        Response::empty()?.with_status(if unchanged { 304 } else { 200 })
    } else {
        Response::from_bytes(bytes.to_vec())?
    };
    response.headers_mut().set("content-type", mime)?;
    response.headers_mut().set("etag", etag)?;
    Ok(response)
}

fn asset(bytes: Vec<u8>, mime: &str) -> Result<Response> {
    let mut response = Response::from_bytes(bytes)?;
    response.headers_mut().set("content-type", mime)?;
    Ok(response)
}

fn redirect(location: &str) -> Result<Response> {
    let mut response = Response::empty()?.with_status(303);
    response.headers_mut().set("location", location)?;
    Ok(response)
}

async fn login_page(studio: &Studio, status: u16, message: Option<&str>) -> Result<Response> {
    let brand = site::published_brand(studio).await;
    Ok(Response::from_html(ui::login(
        message,
        ui::Chrome {
            site_title: brand.title.as_deref().unwrap_or(crate::content::SITE_NAME),
            icon: brand.icon.as_deref(),
            theme: studio.theme,
        },
    ))?
    .with_status(status))
}

fn problem(status: u16, message: &str) -> Result<Response> {
    Ok(Response::from_html(ui::problem(message))?.with_status(status))
}

fn missing() -> Result<Response> {
    problem(404, "这个草稿或页面不存在。")
}

fn invalid_form() -> Result<Response> {
    problem(403, "此表单已经失效，请重新打开页面。")
}

fn unauthorized(read: bool) -> Result<Response> {
    if read {
        redirect(LOGIN)
    } else {
        problem(401, "请登录后再提交表单。")
    }
}

fn screen(
    studio: &Studio,
    status: u16,
    grant: &Grant,
    kind: Kind,
    title: &str,
    page: Element,
    brand: site::Branding,
) -> Result<Response> {
    screen_at(studio, status, grant, Some(kind), title, page, brand)
}

fn screen_at(
    studio: &Studio,
    status: u16,
    grant: &Grant,
    kind: Option<Kind>,
    title: &str,
    page: Element,
    brand: site::Branding,
) -> Result<Response> {
    let mut response = Response::from_html(ui::workspace(
        title,
        kind,
        &grant.csrf,
        page,
        studio.swap,
        ui::Chrome {
            site_title: brand.title.as_deref().unwrap_or(crate::content::SITE_NAME),
            icon: brand.icon.as_deref(),
            theme: studio.theme,
        },
    ))?
    .with_status(status);
    if live_assets::AVAILABLE {
        response
            .headers_mut()
            .set("content-security-policy", live_assets::EDITOR_CSP)?;
    }
    Ok(response)
}

async fn editor_options(studio: &Studio) -> (ReadingFont, site::Branding, Option<Vec<String>>) {
    if !live_assets::AVAILABLE {
        return (
            Default::default(),
            site::published_brand(studio).await,
            None,
        );
    }
    let (style, names) =
        futures_util::join!(site::preview_style(studio), authors::editor_roster(studio));
    let (font, brand, default_author) = style.unwrap_or_default();
    let choices = names.ok().map(|list| list.choices(default_author));
    (font, brand, choices)
}

async fn editor(
    studio: &Studio,
    grant: &Grant,
    context: ListContext,
    id: &str,
    revision: Option<u64>,
    fields: &Fields,
    state: SaveState,
) -> Result<Response> {
    render_editor(
        studio,
        grant,
        context,
        id,
        EditorSource::Form(revision, fields, state),
    )
    .await
}

enum EditorSource<'a> {
    Stored(&'a Url),
    Form(Option<u64>, &'a Fields, SaveState),
}

async fn render_editor(
    studio: &Studio,
    grant: &Grant,
    context: ListContext,
    id: &str,
    source: EditorSource<'_>,
) -> Result<Response> {
    let kind = context.kind;
    // Read the draft pointer/body alongside the independent side panels.
    // On postback always render the submitted fields, never a racing save.
    let (draft, drafts, publication, (reading_font, brand, byline_choices)) = futures_util::join!(
        async {
            if matches!(source, EditorSource::Stored(_)) {
                studio.data.get(kind, id).await
            } else {
                Ok(None)
            }
        },
        async {
            if kind != Kind::Article {
                return None;
            }
            studio
                .data
                .list(kind, None)
                .await
                .ok()
                .map(|(drafts, _)| drafts)
        },
        async {
            match source {
                EditorSource::Form(None, _, _) => Some(publications::Publication::default()),
                _ => studio.data.publication(kind, id).await.ok(),
            }
        },
        editor_options(studio)
    );
    let draft = draft?;
    let (revision, fields, state) = match source {
        EditorSource::Form(revision, fields, state) => (revision, fields, state),
        EditorSource::Stored(url) => {
            let Some(draft) = draft.as_ref() else {
                return missing();
            };
            (
                Some(draft.revision),
                &draft.fields,
                SaveState::Saved {
                    at: draft.updated_at,
                    just_saved: query_number::<u64>(url, "saved") == Some(draft.revision),
                    warning: None,
                },
            )
        }
    };
    let status = match state {
        SaveState::Error(status, _) => status.as_u16(),
        _ => 200,
    };
    let page = ui::editor(
        context,
        id,
        revision,
        fields,
        state,
        &grant.csrf,
        ui::EditorResources {
            drafts: drafts.as_deref(),
            byline_choices,
            canonical: publication.as_ref().and_then(|s| s.slug.as_deref()),
            generation: publication.as_ref().map(|s| s.generation),
            live_revision: publication
                .as_ref()
                .and_then(|s| s.visible.as_ref().map(|v| v.revision)),
            reading_font,
        },
    );
    screen(
        studio,
        status,
        grant,
        kind,
        &ui::editor_title(kind, revision.is_some()),
        page,
        brand,
    )
}
