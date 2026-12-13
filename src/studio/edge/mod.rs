mod media;
mod publications;
mod publishing;
mod repository;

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
    LOGIN, live_assets,
    model::{
        ArticleFilter, DraftListRow, Fields, Kind, ListContext, PublicationFilter,
        PublicationStatus, matches_article_keyword, valid_id,
    },
    owner_login::{OwnerLogin, hex, session_hash},
    routes, styles,
    ui::{self, SaveState},
};
use repository::{Grant, Repository, SESSION_SECONDS, Save, now_millis};

const ORIGIN_BINDING: &str = "STUDIO_ORIGIN";
const BUCKET_BINDING: &str = "STUDIO_BUCKET";
const VERSION_BINDING: &str = "STUDIO_VERSION_METADATA";
const USERNAME_BINDING: &str = "IMAGINARIUM_STUDIO_USERNAME";
const PASSWORD_BINDING: &str = "IMAGINARIUM_STUDIO_PASSWORD";
const COOKIE_NAME: &str = "__Host-imaginarium-studio";
const COOKIE_FLAGS: &str = "Secure; HttpOnly; SameSite=Strict; Path=/";

struct Studio {
    origin: String,
    owner: OwnerLogin,
    version_id: String,
    data: Repository,
}

#[derive(Deserialize)]
struct VersionMetadata {
    id: String,
}

impl Studio {
    fn configured(env: &Env) -> Option<Self> {
        let origin = env.var(ORIGIN_BINDING).ok()?.to_string();
        let url = Url::parse(&origin).ok()?;
        if url.origin().ascii_serialization() != origin
            || !(site_origin(&url) || is_local_https(&url))
        {
            return None;
        }
        let metadata = env.object_var::<VersionMetadata>(VERSION_BINDING).ok()?;
        if !valid_version_id(&metadata.id) {
            return None;
        }
        let username = Zeroizing::new(env.secret(USERNAME_BINDING).ok()?.to_string());
        let password = Zeroizing::new(env.secret(PASSWORD_BINDING).ok()?.to_string());
        Some(Self {
            origin,
            owner: OwnerLogin::configured(&username, &password)?,
            version_id: metadata.id,
            data: Repository(env.bucket(BUCKET_BINDING).ok()?),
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

// Trust only the operator's canonical HTTPS origin. Dispatch still checks
// the exact request origin and validates the source of every POST.
fn site_origin(url: &Url) -> bool {
    let Some(host) = url.domain() else {
        return false;
    };
    url.scheme() == "https"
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
async fn fetch(mut request: Request, env: Env, _ctx: Context) -> Result<Response> {
    let content_policy = if matches!(routes::reader(&request.path()), routes::Reader::Search) {
        "default-src 'none'; style-src 'self'; img-src 'none'; form-action 'self'; base-uri 'none'; frame-ancestors 'none'"
    } else if !routes::studio(&request.path()) {
        "default-src 'none'; style-src 'self'; img-src 'none'; form-action 'none'; base-uri 'none'; frame-ancestors 'none'"
    } else {
        "default-src 'none'; style-src 'self'; img-src 'self'; form-action 'self'; base-uri 'none'; frame-ancestors 'none'"
    };
    let result = match Studio::configured(&env) {
        Some(studio) => dispatch(&mut request, &studio).await,
        None => problem(
            503,
            "站点尚未就绪，请检查 HTTPS 来源、Studio 登录配置和私有存储绑定。",
        ),
    };
    let mut response = match result {
        Ok(response) => response,
        Err(_) => problem(503, "Studio 暂时无法访问私有数据。")?,
    };
    for (name, value) in [
        ("cache-control", "no-store"),
        ("referrer-policy", "same-origin"),
        ("x-content-type-options", "nosniff"),
        ("x-frame-options", "DENY"),
        ("x-robots-tag", "noindex, nofollow"),
        ("strict-transport-security", "max-age=31536000"),
    ] {
        response.headers_mut().set(name, value)?;
    }
    if !response.headers().has("content-security-policy")? {
        response
            .headers_mut()
            .set("content-security-policy", content_policy)?;
    }
    Ok(response)
}

async fn dispatch(request: &mut Request, studio: &Studio) -> Result<Response> {
    let url = request.url()?;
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
        return if read {
            publishing::read(studio, &url).await
        } else {
            Response::error("仅支持读取。", 405)
        };
    }
    match (path, read) {
        ("/studio/theme.css", true) => {
            return asset(
                styles::studio_stylesheet().into_bytes(),
                "text/css; charset=utf-8",
            );
        }
        (LOGIN, true) => return login_page(200, None),
        (LOGIN, false) => return login(request, studio, &url).await,
        _ => {}
    }

    let Some(token_hash) = cookie(request.headers())?
        .as_deref()
        .and_then(|raw| session_hash(&studio.version_id, raw))
    else {
        return unauthorized(read);
    };
    let Some(grant) = studio.data.session(&token_hash).await? else {
        return unauthorized(read);
    };
    if path == media::PAGE {
        return if read {
            media::page(&grant, &url)
        } else {
            media::upload(request, studio, &grant, &token_hash).await
        };
    }
    if read && let Some(id) = super::private_image_id(path) {
        return media::download(studio, id, method == Method::Head).await;
    }
    if read {
        if path.starts_with(live_assets::PREFIX) {
            return match live_assets::asset(path) {
                Some(preview) => asset(preview.bytes.to_vec(), preview.mime),
                None => missing(),
            };
        }
        if matches!(path, "/studio" | "/studio/") {
            return redirect("/studio/articles");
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
        (None, None, None, true) => list(studio, &grant, context, &url).await,
        (Some("new"), None, None, true) => {
            editor(
                studio,
                &grant,
                context,
                &format!("{:016x}{}", u64::MAX - now_millis(), random_hex::<8>()?),
                None,
                &Fields::default(),
                SaveState::New,
            )
            .await
        }
        (Some("new"), None, None, false) => {
            save(request, studio, &grant, context, None, &token_hash).await
        }
        (Some(id), Some("edit"), None, false) => {
            save(request, studio, &grant, context, Some(id), &token_hash).await
        }
        (Some(id), Some("edit"), None, true) => {
            let Some(draft) = studio.data.get(kind, id).await? else {
                return missing();
            };
            let just_saved = query_number::<u64>(&url, "saved") == Some(draft.revision);
            editor(
                studio,
                &grant,
                context,
                &draft.id,
                Some(draft.revision),
                &draft.fields,
                SaveState::Saved {
                    at: draft.updated_at,
                    just_saved,
                },
            )
            .await
        }
        (Some(id), Some("preview"), None, true) => {
            let Some(draft) = studio.data.get(kind, id).await? else {
                return missing();
            };
            screen(
                200,
                &grant,
                kind,
                ui::SAVED_PREVIEW_TITLE,
                ui::preview(context, &draft),
            )
        }
        (Some(id), Some("publication"), None, true) => {
            publishing::manage(studio, &grant, &context, id, None).await
        }
        (Some(id), Some("publication"), None, false) => {
            publishing::change(request, studio, &grant, &context, id, &token_hash).await
        }
        _ => missing(),
    }
}

fn query_number<T: std::str::FromStr>(url: &Url, parameter: &str) -> Option<T> {
    url.query_pairs()
        .find(|(name, _)| name == parameter)?
        .1
        .parse()
        .ok()
}

async fn list(studio: &Studio, grant: &Grant, context: ListContext, url: &Url) -> Result<Response> {
    let kind = context.kind;
    let parameter = |key: &str| {
        url.query_pairs()
            .find_map(|(name, value)| (name == key).then_some(value))
    };
    let keyword = parameter("q");
    let filter = ArticleFilter::new(
        kind,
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
    let first = cursor.is_none();
    let (drafts, next) = studio
        .data
        .list(kind, cursor.map(|value| value.into_owned()))
        .await?;
    let total = (first && next.is_none()).then_some(drafts.len());
    let rows: Vec<_> = {
        // The draft cursor bounds the candidates. The publication gate decides current visibility.
        let needle = filter.keyword.to_lowercase();
        let needle = needle.as_str();
        stream::iter(drafts)
            .map(|mut draft| async move {
                let needs_summary =
                    !needle.is_empty() && !draft.fields.title.to_lowercase().contains(needle);
                let mut header = if needs_summary {
                    // R2 list metadata contains an excerpt. Match the full summary from the draft header.
                    let Some(header) = studio.data.draft_header(kind, &draft.id).await? else {
                        return Ok::<_, worker::Error>(None);
                    };
                    if !matches_article_keyword(&header.title, &header.summary, needle) {
                        return Ok(None);
                    }
                    Some(header)
                } else {
                    None
                };
                let publication = match studio.data.publication(kind, &draft.id).await {
                    Ok(state) => {
                        if !filter.publication.matches(state.visible.is_some()) {
                            return Ok(None);
                        }
                        match state.visible {
                            None => PublicationStatus::Draft,
                            Some(visible) if kind == Kind::Short => {
                                if visible.revision == 0 {
                                    PublicationStatus::Unknown
                                } else {
                                    PublicationStatus::Published
                                }
                            }
                            Some(visible) => {
                                if header.is_none() {
                                    header = studio
                                        .data
                                        .draft_header(kind, &draft.id)
                                        .await
                                        .ok()
                                        .flatten();
                                }
                                match header.as_ref().map(|header| header.revision) {
                                    Some(revision)
                                        if revision != 0 && revision == visible.revision =>
                                    {
                                        PublicationStatus::Published
                                    }
                                    Some(revision)
                                        if visible.revision != 0 && revision > visible.revision =>
                                    {
                                        PublicationStatus::Changed
                                    }
                                    _ => PublicationStatus::Unknown,
                                }
                            }
                        }
                    }
                    Err(_) if filter.publication == PublicationFilter::All => {
                        PublicationStatus::Unknown
                    }
                    Err(error) => return Err(error),
                };
                if let Some(header) = header {
                    if !needs_summary
                        && !needle.is_empty()
                        && !matches_article_keyword(&header.title, &header.summary, needle)
                    {
                        return Ok(None);
                    }
                    if needs_summary
                        || draft.updated_at != header.updated_at
                        || draft.fields.title != header.title
                    {
                        draft.fields.summary = header.summary;
                    }
                    draft.updated_at = header.updated_at;
                    draft.fields.title = header.title;
                }
                Ok(Some(DraftListRow { draft, publication }))
            })
            .buffered(4)
            .try_filter_map(|draft| async move { Ok(draft) })
            .try_collect()
            .await?
    };
    let listing = ui::draft_list(context, &rows, total, filter);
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
    screen(
        200,
        grant,
        kind,
        "草稿列表",
        rsx! {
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
        },
    )
}

#[derive(Deserialize)]
struct LoginForm {
    #[serde(default)]
    username: String,
    #[serde(default)]
    password: String,
}

async fn login(request: &mut Request, studio: &Studio, url: &Url) -> Result<Response> {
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
        let mut response = login_page(429, Some("当前来源尝试次数过多，请稍后重试。"))?;
        response
            .headers_mut()
            .set("retry-after", &delay.to_string())?;
        return Ok(response);
    }
    if !studio.owner.accepts(&username, &password) {
        return login_page(401, Some("账号或密码不正确。"));
    }
    let raw = random_hex::<32>()?;
    let hash = session_hash(&studio.version_id, &raw).expect("generated token is valid");
    let csrf = random_hex::<32>()?;
    studio.data.start_session(&hash, &csrf).await?;
    with_cookie(redirect("/studio/articles")?, &raw, SESSION_SECONDS)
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
    draft_id: Option<String>,
    revision: Option<u64>,
    title: String,
    #[serde(default)]
    summary: String,
    authors: String,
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
    let form: DraftForm = match read_form(request, 48 * 1024).await {
        Ok(form) => form,
        Err(rejection) => return rejection.response(),
    };
    if !accepts_csrf(grant, &form.csrf) {
        return invalid_form();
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
    let mut fields = Fields {
        title: form.title,
        summary: form.summary,
        authors: form.authors,
        markdown: form.markdown,
    };
    fields.normalize(kind);
    if let Err(message) = fields.validate(kind) {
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
    match studio
        .data
        .save(kind, id, revision, &fields, token_hash)
        .await
    {
        Ok(Save::Saved(next)) => redirect(&context.saved_url(id, next)),
        Ok(Save::Revoked) => unauthorized(false),
        Ok(Save::Missing) => missing(),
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

fn login_page(status: u16, message: Option<&str>) -> Result<Response> {
    Ok(Response::from_html(ui::login(message, true))?.with_status(status))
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

fn screen(status: u16, grant: &Grant, kind: Kind, title: &str, page: Element) -> Result<Response> {
    screen_at(status, grant, Some(kind), title, page)
}

fn screen_at(
    status: u16,
    grant: &Grant,
    kind: Option<Kind>,
    title: &str,
    page: Element,
) -> Result<Response> {
    Ok(
        Response::from_html(ui::workspace(title, kind, &grant.csrf, page, false, false))?
            .with_status(status),
    )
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
    let kind = context.kind;
    let status = match state {
        SaveState::Error(status, _) => status.as_u16(),
        _ => 200,
    };
    let drafts = studio
        .data
        .list(kind, None)
        .await
        .ok()
        .map(|(drafts, _)| drafts);
    let page = ui::editor(
        context,
        id,
        revision,
        fields,
        state,
        &grant.csrf,
        drafts.as_deref(),
    );
    let mut response = Response::from_html(ui::workspace(
        &ui::editor_title(kind, revision.is_some()),
        Some(kind),
        &grant.csrf,
        page,
        false,
        true,
    ))?
    .with_status(status);
    if live_assets::AVAILABLE {
        response
            .headers_mut()
            .set("content-security-policy", live_assets::EDITOR_CSP)?;
    }
    Ok(response)
}
