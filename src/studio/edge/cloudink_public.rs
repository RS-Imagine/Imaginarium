//! Read-only rehearsal of CloudInk's legacy public URLs. This dispatch is
//! independent of native publication state. Legacy images require pinned evidence.
use dioxus::prelude::*;
use worker::{Env, Method, Response, Result, Url};

use super::{
    BUCKET_BINDING, asset, authors,
    cloudink_attested::{self, Document, SiteAssetScope, VerifiedEvidence},
    cloudink_source::{Failure, Source},
    is_local_https,
    repository::Repository,
    site,
};
use crate::{
    cloudink_media::{
        self,
        site_assets::{SiteAsset, SiteAssets},
        valid_origin,
    },
    cloudink_r2::valid_release_id,
    cloudink_reader::{self, Article, Catalog, POST_PAGE, SHORT_PAGE, Short},
    cloudink_takeover::ShortSlot,
    markdown,
    studio::{
        feed,
        search_text::{Query, SearchText},
        site::{ReadingFont, SiteSettings},
    },
    studio_identifiers::{MediaRef, private_media, valid_id},
    ui,
};

const FLAG: &str = "IMAGINARIUM_CLOUDINK_READER_PREVIEW";
const NATIVE_REHEARSAL: &str = "IMAGINARIUM_CLOUDINK_NATIVE_REHEARSAL";
const ORIGIN: &str = "IMAGINARIUM_CLOUDINK_READER_PREVIEW_ORIGIN";
const HOME: &str = "/";
const POSTS: &str = "/post/";
const SHORTS: &str = "/shorts/";
const ARCHIVE: &str = "/archive/";
const ABOUT: &str = "/about/";
const SEARCH: &str = "/search/";
const MEDIA: &str = "/cloudink-media/";
const MEDIA_PIN: &str = "IMAGINARIUM_CLOUDINK_ATTESTATION_SHA256";
const MIXED_SHORTS_SUFFIX: &str = "?source=all";
const SHELL_PAGE_POLICY: &str = concat!(
    "default-src 'none'; style-src 'self'; img-src 'self'; form-action 'none'; ",
    "base-uri 'none'; frame-ancestors 'none'; script-src 'self' 'wasm-unsafe-eval'; connect-src 'self'"
);
const MEDIA_PAGE_POLICY: &str = "default-src 'none'; style-src 'self'; img-src 'self'; form-action 'none'; base-uri 'none'; frame-ancestors 'none'";

#[path = "cloudink_shell_assets.rs"]
mod shell_assets;

#[path = "cloudink_mixed.rs"]
mod mixed;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    Preview,
    Integration,
    Formal,
}

impl Mode {
    pub(super) fn combines(self) -> bool {
        self != Self::Preview
    }

    fn formal(self) -> bool {
        self == Self::Formal
    }
}

struct ReaderSite {
    settings: SiteSettings,
    native: Option<SiteSettings>,
    formal: bool,
    shell_path: Option<String>,
}

impl ReaderSite {
    fn legacy(settings: SiteSettings) -> Self {
        Self {
            settings,
            native: None,
            formal: false,
            shell_path: None,
        }
    }

    fn with_native(self, native: SiteSettings) -> Self {
        // These fields belong to different publication namespaces. Legacy
        // bylines and attested artwork never derive from native settings.
        let settings = SiteSettings {
            default_author: self.settings.default_author,
            icon_id: self.settings.icon_id,
            ..native.clone()
        };
        Self {
            settings,
            native: Some(native),
            formal: self.formal,
            shell_path: self.shell_path,
        }
    }
}

impl std::ops::Deref for ReaderSite {
    type Target = SiteSettings;

    fn deref(&self) -> &Self::Target {
        &self.settings
    }
}

#[derive(Clone, Copy)]
struct PreviewMedia<'a, 'source> {
    evidence: &'a VerifiedEvidence<'source>,
    old_origin: Option<&'a str>,
    assets: &'a SiteAssets,
}
const SEARCH_POLICY: &str = "default-src 'none'; style-src 'self'; img-src 'none'; form-action 'self'; base-uri 'none'; frame-ancestors 'none'";
const CSP: &str = "default-src 'none'; style-src 'self'; img-src 'none'; form-action 'none'; base-uri 'none'; frame-ancestors 'none'";

fn enabled(env: &Env, url: &Url) -> bool {
    if !env
        .var(FLAG)
        .ok()
        .is_some_and(|value| value.to_string() == "true")
    {
        return false;
    }
    let Some(origin) = env.var(ORIGIN).ok().map(|value| value.to_string()) else {
        return false;
    };
    // The Worker-provided Request URL is the only routing input. Never use
    // Host overrides or forwarding headers to select a bucket.
    if origin != url.origin().ascii_serialization()
        || !(valid_origin(&origin) || is_local_https(url))
    {
        return false;
    }
    // In production configuration explicitly reject using the old origin
    // or the known native custom domain as this preview's dedicated host.
    !env.var("IMAGINARIUM_CLOUDINK_SOURCE_ORIGIN")
        .ok()
        .is_some_and(|value| value.to_string() == origin)
        && !env
            .var("IMAGINARIUM_CUSTOM_DOMAIN")
            .ok()
            .is_some_and(|value| url.host_str() == Some(value.to_string().as_str()))
}

/// A second, explicit integration gate. The ordinary read-only preview may
/// never expose Studio. Integration rehearsal keeps legacy reading and
/// native publishing separate on one origin, without writing the old bucket.
fn native_rehearsal_enabled(env: &Env, url: &Url) -> bool {
    (is_local_https(url)
        || url.domain().and_then(|host| host.split('.').next())
            == Some("imaginarium-cloudink-integration"))
        && env
            .var(NATIVE_REHEARSAL)
            .ok()
            .is_some_and(|value| value.to_string() == "true")
}

pub(super) fn preview_mode(env: &Env, url: &Url) -> Option<Mode> {
    enabled(env, url).then(|| {
        if native_rehearsal_enabled(env, url) {
            Mode::Integration
        } else {
            Mode::Preview
        }
    })
}

pub(super) fn native_route(url: &Url) -> bool {
    use crate::studio::{
        model::Kind,
        routes::{self, Reader},
    };
    let path = url.path();
    routes::studio(path)
        || path == "/articles"
        || path.starts_with("/articles/")
        || matches!(
            routes::reader(path),
            Reader::Detail(Kind::Short, _)
                | Reader::PublishedImage(Kind::Short, ..)
                | Reader::AuthorAvatar(Kind::Short, ..)
        )
}

#[derive(Debug, PartialEq, Eq)]
enum Route<'a> {
    Home,
    Posts(usize),
    Shorts(usize),
    Post(&'a str),
    Archive,
    About,
    Feed,
    Sitemap,
    Search,
    SearchIndex,
    Favicon,
    AuthorPosts(&'a str, usize),
    AuthorShorts(&'a str, usize),
    Calendar(Option<&'a str>),
}

fn route(path: &str) -> Option<Route<'_>> {
    match path {
        "/" | "/index.html" => return Some(Route::Home),
        "/post" | "/post/" | "/post/index.html" => return Some(Route::Posts(1)),
        "/shorts" | "/shorts/" | "/shorts/index.html" => return Some(Route::Shorts(1)),
        "/archive" | "/archive/" | "/archive/index.html" => return Some(Route::Archive),
        "/about" | "/about/" | "/about/index.html" => return Some(Route::About),
        "/feed.xml" => return Some(Route::Feed),
        "/sitemap.xml" => return Some(Route::Sitemap),
        "/search" | "/search/" => return Some(Route::Search),
        "/search_index.json" => return Some(Route::SearchIndex),
        "/favicon.ico" => return Some(Route::Favicon),
        "/shorts/calendar" | "/shorts/calendar/" => return Some(Route::Calendar(None)),
        _ => (),
    }
    fn legacy_tail(path: &str) -> &str {
        path.strip_suffix("/index.html")
            .or_else(|| path.strip_suffix('/'))
            .unwrap_or(path)
    }
    fn page(path: &str) -> Option<usize> {
        let digits = legacy_tail(path);
        if digits.len() > 4
            || digits.starts_with('0')
            || !digits.bytes().all(|b| b.is_ascii_digit())
        {
            return None;
        }
        digits.parse().ok()
    }
    fn author(path: &str) -> Option<(&str, usize)> {
        let tail = legacy_tail(path);
        let (id, number) = match tail.split_once("/page/") {
            Some((id, page_text)) if !page_text.contains('/') => {
                (id, page(page_text).filter(|number| *number >= 2)?)
            }
            Some(_) => return None,
            None => (tail, 1),
        };
        valid_id(id).then_some((id, number))
    }
    if let Some(tail) = path.strip_prefix("/post/author/") {
        return author(tail).map(|(id, number)| Route::AuthorPosts(id, number));
    }
    if let Some(tail) = path.strip_prefix("/shorts/author/") {
        return author(tail).map(|(id, number)| Route::AuthorShorts(id, number));
    }
    if let Some(tail) = path.strip_prefix("/shorts/calendar/") {
        let month = legacy_tail(tail);
        if month.len() != 7 {
            return None;
        }
        let first = chrono::NaiveDate::parse_from_str(&format!("{month}-01"), "%Y-%m-%d").ok()?;
        return first
            .format("%Y-%m")
            .to_string()
            .eq(month)
            .then_some(Route::Calendar(Some(month)));
    }
    if let Some(index) = path.strip_prefix("/post/page/") {
        return page(index).map(Route::Posts);
    }
    if let Some(index) = path.strip_prefix("/shorts/page/") {
        return page(index).map(Route::Shorts);
    }
    let slug = legacy_tail(path.strip_prefix("/posts/")?);
    safe_slug(slug).then_some(Route::Post(slug))
}

fn safe_slug(slug: &str) -> bool {
    (1..=100).contains(&slug.len())
        && slug
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

pub(super) fn formal_indexable(url: &Url) -> bool {
    if url.query().is_some() {
        return false;
    }
    let path = url.path();
    if matches!(path, "/" | "/robots.txt") {
        return true;
    }
    if path.ends_with("index.html") {
        return false;
    }
    matches!(
        route(path),
        Some(
            Route::Posts(_)
                | Route::Shorts(_)
                | Route::Post(_)
                | Route::Archive
                | Route::About
                | Route::Feed
                | Route::Sitemap
        )
    )
}

fn shell_page(mode: Mode, url: &Url) -> bool {
    mode == Mode::Preview
        && shell_assets::AVAILABLE
        && url.query().is_none()
        && (matches!(url.path(), HOME | POSTS | SHORTS | ARCHIVE | ABOUT)
            || matches!(route(url.path()), Some(Route::Post(slug)) if url.path() == post_path(slug)))
}

type ManagedEvidence<'a, 'source> = (&'a VerifiedEvidence<'source>, &'a str);

pub(super) async fn dispatch(env: &Env, url: &Url, method: Method, mode: Mode) -> Result<Response> {
    dispatch_reader(env, url, method, mode, None).await
}

pub(super) fn needs_attested_source(url: &Url, method: &Method) -> bool {
    matches!(method, Method::Get | Method::Head)
        && (route(url.path()).is_some() || url.path().starts_with(MEDIA))
}

pub(super) async fn dispatch_attested(
    env: &Env,
    url: &Url,
    method: Method,
    evidence: &VerifiedEvidence<'_>,
    old_origin: &str,
) -> Result<Response> {
    // This capability is intentionally read-only even when another deployment
    // mode exposes Studio. Never use integration/production CSS or data here.
    dispatch_reader(
        env,
        url,
        method,
        Mode::Preview,
        Some((evidence, old_origin)),
    )
    .await
}

async fn dispatch_reader(
    env: &Env,
    url: &Url,
    method: Method,
    mode: Mode,
    managed: Option<ManagedEvidence<'_, '_>>,
) -> Result<Response> {
    let response = dispatch_page(env, url, method, mode, managed).await;
    let mut response = response?;
    let csp = if matches!(route(url.path()), Some(Route::Search)) {
        SEARCH_POLICY
    } else if url.path().starts_with(MEDIA) {
        "sandbox; default-src 'none'; frame-ancestors 'none'"
    } else if response.status_code() == 200 && shell_page(mode, url) {
        SHELL_PAGE_POLICY
    } else if managed.is_some() || env.var(MEDIA_PIN).is_ok() {
        MEDIA_PAGE_POLICY
    } else {
        CSP
    };
    response.headers_mut().set("content-security-policy", csp)?;
    Ok(response)
}

async fn dispatch_page(
    env: &Env,
    url: &Url,
    method: Method,
    mode: Mode,
    managed: Option<ManagedEvidence<'_, '_>>,
) -> Result<Response> {
    if !matches!(method, Method::Get | Method::Head) {
        let mut response = problem(405, "旧站预览仅支持读取。")?;
        response.headers_mut().set("allow", "GET, HEAD")?;
        return Ok(response);
    }
    let path = url.path();
    if mode == Mode::Preview && path.starts_with(shell_assets::PREFIX) {
        return shell_assets::response(path, method);
    }
    if path == "/robots.txt" {
        return if mode.formal() {
            Response::ok(format!(
                "User-agent: *\nDisallow: /studio\nDisallow: /admin\nDisallow: /search\nSitemap: {}/sitemap.xml\n",
                url.origin().ascii_serialization()
            ))
        } else {
            Response::ok("User-agent: *\nDisallow: /\n")
        };
    }
    if path.starts_with(MEDIA) {
        let head = method == Method::Head;
        return if let Some((evidence, _)) = managed {
            media_from_evidence(evidence, path, head).await
        } else {
            media_response(env, path, head).await
        };
    }
    let selected = route(path);
    if selected.is_none() && path != "/theme.css" {
        return problem(404, "此路径不在旧站预览范围内。");
    }
    let Some(selected) = selected else {
        let mut css = crate::theme::stylesheet();
        crate::theme::article_link_title(&mut css, "h2");
        return asset(css.into_bytes(), "text/css; charset=utf-8");
    };
    let can_display_media = matches!(
        selected,
        Route::Home
            | Route::Posts(_)
            | Route::AuthorPosts(..)
            | Route::Shorts(_)
            | Route::AuthorShorts(..)
            | Route::Post(_)
            | Route::About
            | Route::Favicon
    );
    let ordinary_release;
    let ordinary_source;
    let ordinary_evidence;
    let (release, evidence, old_origin) = if let Some((evidence, old_origin)) = managed {
        (evidence.release(), Some(evidence), Some(old_origin))
    } else {
        ordinary_source = match Source::configured(env) {
            Some(source) => source,
            None => return problem(503, "旧站预览未绑定只读来源。"),
        };
        ordinary_evidence = if can_display_media && env.var(MEDIA_PIN).is_ok() {
            cloudink_attested::load(env, &ordinary_source).await.ok()
        } else {
            None
        };
        let release = if let Some(evidence) = &ordinary_evidence {
            evidence.release()
        } else {
            ordinary_release = match ordinary_source.active_release().await {
                Ok(release) => release,
                Err(Failure::Changed) => return problem(409, "发布版本刚变化，请刷新预览。"),
                Err(_) => return problem(503, "无法读取当前发布版本。预览没有回退到其他内容。"),
            };
            &ordinary_release
        };
        (
            release,
            ordinary_evidence.as_ref(),
            ordinary_source.origin(),
        )
    };
    let catalog = match cloudink_reader::project(release) {
        Ok(catalog) => catalog,
        Err(_) => return problem(503, "发布原稿含不兼容的数据，未替换或跳过稿件。"),
    };
    let assets = evidence.map(|_| SiteAssets::project(release, &catalog));
    let media = evidence
        .zip(assets.as_ref())
        .map(|(evidence, assets)| PreviewMedia {
            evidence,
            old_origin,
            assets,
        });
    let integrate = mode.combines();
    let mixed_shorts = integrate
        && matches!(
            selected,
            Route::Shorts(_) | Route::AuthorShorts(..) | Route::Calendar(_)
        )
        && url.query() == Some("source=all");
    if matches!(selected, Route::Shorts(1)) && path.starts_with("/shorts/page/") {
        return legacy_redirect(url, SHORTS);
    }
    // Aliases remain entirely under the checked legacy release and don't
    // depend on native website text being readable.
    if let Route::Post(slug) = selected
        && !catalog.articles.iter().any(|post| post.slug == slug)
    {
        return match catalog
            .articles
            .iter()
            .find(|post| safe_slug(post.slug) && post.aliases.iter().any(|alias| alias == slug))
        {
            Some(post) => legacy_redirect(url, &post_path(post.slug)),
            None => problem(404, "此地址不属于当前发布版本。"),
        };
    }
    let mut base = ReaderSite::legacy(preview_site(&release.site));
    base.formal = mode.formal();
    base.shell_path = shell_page(mode, url).then(|| path.to_owned());
    let site = if integrate && !matches!(selected, Route::Favicon | Route::SearchIndex) {
        let Ok(bucket) = env.bucket(BUCKET_BINDING) else {
            return problem(503, "同域联调缺少原生网站设置绑定。");
        };
        match site::published_override(&Repository(bucket)).await {
            Ok(Some(settings)) => base.with_native(settings),
            Ok(None) => base,
            Err(_) => return problem(503, "无法读取已发布的网站设置，未改用草稿或默认值。"),
        }
    } else {
        base
    };
    if integrate && matches!(selected, Route::Sitemap) {
        return mixed::sitemap(
            env,
            url,
            &catalog,
            site.native.is_some() || matches!(cloudink_reader::about_page(release), Ok(Some(_))),
        )
        .await;
    }
    if integrate
        && (mixed_shorts
            || matches!(
                selected,
                Route::Posts(_)
                    | Route::AuthorPosts(..)
                    | Route::Archive
                    | Route::Feed
                    | Route::Search
            ))
    {
        return mixed::page(env, url, selected, &catalog, &site, media).await;
    }
    match selected {
        Route::Home => home(&catalog, url, &site, media, integrate),
        Route::Posts(page) => list_posts(&catalog, page, &site, None, media),
        Route::Shorts(page) => {
            list_shorts(&catalog, (page, None, None), url, &site, media, integrate)
        }
        Route::AuthorPosts(id, page) => list_posts(&catalog, page, &site, Some(id), media),
        Route::AuthorShorts(id, page) => list_shorts(
            &catalog,
            (page, Some(id), None),
            url,
            &site,
            media,
            integrate,
        ),
        Route::Calendar(month) => calendar(&catalog, month, &site),
        Route::Archive => archive(&catalog, &site),
        Route::About if site.native.is_some() => match site::render_about(&site.about, url) {
            Ok(body) => about_document(body, &site, true),
            Err(_) => problem(503, "已发布的原生关于页面无法安全显示。"),
        },
        Route::About => match cloudink_reader::about_page(release) {
            Ok(Some(markdown)) => about(markdown, url, &site, media),
            Ok(None) => problem(404, "旧站没有已发布的关于页面。"),
            Err(_) => problem(503, "当前发布的关于页面格式暂不兼容。"),
        },
        Route::Feed => asset(
            cloudink_reader::rss(
                &catalog,
                &url.origin().ascii_serialization(),
                &site.title,
                &site.description,
            )
            .into_bytes(),
            "application/rss+xml; charset=utf-8",
        ),
        Route::Sitemap => asset(
            cloudink_reader::sitemap(
                &catalog,
                &url.origin().ascii_serialization(),
                matches!(cloudink_reader::about_page(release), Ok(Some(_))),
            )
            .into_bytes(),
            "application/xml; charset=utf-8",
        ),
        Route::Search => search(&catalog, url, &site),
        Route::SearchIndex => search_index(&catalog),
        Route::Favicon => match media.and_then(verified_icon) {
            Some(path) => redirect(302, &path),
            None => Response::empty().map(|response| response.with_status(404)),
        },
        Route::Post(slug) => {
            if let Some(post) = catalog.articles.iter().find(|post| post.slug == slug) {
                return post_page(post, url, &site, media);
            }
            problem(404, "此地址不属于当前发布版本。")
        }
    }
}

enum PreviewScope<'a> {
    Document(Document<'a>),
    Avatar(&'a str),
    SiteIcon,
}

fn media_path(path: &str) -> Option<(&str, PreviewScope<'_>, MediaRef<'_>)> {
    let mut parts = path.strip_prefix(MEDIA)?.split('/');
    let (release, kind, slug, file) = (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() || !valid_release_id(release) {
        return None;
    }
    let scope = match kind {
        "article" if safe_slug(slug) => PreviewScope::Document(Document::Article(slug)),
        "short" if safe_slug(slug) => PreviewScope::Document(Document::Short(slug)),
        "about" if slug == "_" => PreviewScope::Document(Document::About),
        "avatar" if valid_id(slug) => PreviewScope::Avatar(slug),
        "site-icon" if slug == "_" => PreviewScope::SiteIcon,
        _ => return None,
    };
    Some((release, scope, MediaRef::parse(file)?))
}

async fn media_response(env: &Env, path: &str, head: bool) -> Result<Response> {
    let denied = || Response::empty().map(|response| response.with_status(404));
    if media_path(path).is_none() {
        return denied();
    }
    let Some(source) = Source::configured(env) else {
        return denied();
    };
    let Ok(evidence) = cloudink_attested::load(env, &source).await else {
        return denied();
    };
    media_from_evidence(&evidence, path, head).await
}

async fn media_from_evidence(
    evidence: &VerifiedEvidence<'_>,
    path: &str,
    head: bool,
) -> Result<Response> {
    let denied = || Response::empty().map(|response| response.with_status(404));
    let Some((release, scope, media)) = media_path(path) else {
        return denied();
    };
    if release != evidence.release().id {
        return denied();
    }
    let document = match scope {
        PreviewScope::Document(scope) => evidence.document(scope),
        PreviewScope::SiteIcon => evidence.site_asset(SiteAssetScope::SiteIcon),
        PreviewScope::Avatar(id) => {
            let Ok(catalog) = cloudink_reader::project(evidence.release()) else {
                return denied();
            };
            let Some(name) = catalog
                .articles
                .iter()
                .flat_map(|post| post.authors.iter())
                .chain(catalog.shorts.iter().flat_map(|note| note.authors.iter()))
                .find(|name| authors::id(name) == id)
            else {
                return denied();
            };
            evidence.site_asset(SiteAssetScope::AuthorAvatar(name))
        }
    };
    let Ok(document) = document else {
        return denied();
    };
    match document.response(media, head).await {
        Ok(response) => Ok(response),
        Err(_) => denied(),
    }
}

fn verified_icon(media: PreviewMedia<'_, '_>) -> Option<String> {
    verified_site_asset(
        media,
        SiteAssetScope::SiteIcon,
        media.assets.icon()?,
        "site-icon",
        "_",
    )
}

fn verified_site_asset(
    media: PreviewMedia<'_, '_>,
    scope: SiteAssetScope<'_>,
    asset: &SiteAsset,
    kind: &str,
    opaque: &str,
) -> Option<String> {
    let image = MediaRef {
        id: &asset.media_id,
        format: asset.grant.format,
    };
    let document = media.evidence.site_asset(scope).ok()?;
    document.permits(image, &asset.grant).then(|| {
        format!(
            "{MEDIA}{}/{kind}/{opaque}/{}",
            media.evidence.release().id,
            image.filename()
        )
    })
}

fn shown_authors(names: &[String], media: Option<PreviewMedia<'_, '_>>) -> Element {
    rsx! {
        for (index, name) in names.iter().enumerate() {
            span { key: "{name}", class: "published-author",
                if index > 0 { "、" }
                if let Some(url) = media.and_then(|media| verified_site_asset(
                    media, SiteAssetScope::AuthorAvatar(name), media.assets.avatar(name)?,
                    "avatar", &authors::id(name),
                )) {
                    img { class: "published-author-avatar", src: "{url}", alt: "", width: "20", height: "20", loading: "lazy" }
                }
                "{name}"
            }
        }
    }
}

fn preview_site(published: &serde_json::Value) -> SiteSettings {
    let text = |key: &str, max: usize| {
        published
            .get(key)
            .and_then(serde_json::Value::as_str)
            .filter(|value| !value.trim().is_empty() && value.encode_utf16().count() <= max)
            .map(str::to_owned)
    };
    SiteSettings {
        title: text("title", 300).unwrap_or_else(|| "CloudInk 读者预览".into()),
        headline: text("bigTitle", 300)
            .or_else(|| text("title", 300))
            .unwrap_or_else(|| "CloudInk 读者预览".into()),
        subtitle: text("subtitle", 1000).unwrap_or_default(),
        description: text("description", 2000).unwrap_or_default(),
        default_author: text("author", 300)
            .map(|name| name.trim().to_owned())
            .unwrap_or_default(),
        reading_font: if published
            .get("readingFont")
            .and_then(serde_json::Value::as_str)
            == Some("sans")
        {
            ReadingFont::Sans
        } else {
            ReadingFont::Serif
        },
        ..SiteSettings::default()
    }
}

fn home(
    catalog: &Catalog<'_>,
    _url: &Url,
    site: &ReaderSite,
    media: Option<PreviewMedia<'_, '_>>,
    integrate: bool,
) -> Result<Response> {
    let mut articles = catalog.articles.iter().collect::<Vec<_>>();
    articles.sort_by(|a, b| b.date.cmp(&a.date));
    let shorts_url = if integrate {
        "/shorts/?source=all"
    } else {
        SHORTS
    };
    document_with_nav(
        200,
        "首页",
        HOME,
        site,
        integrate,
        rsx! {
            header { class: "legacy-welcome",
                h1 { if site.headline.is_empty() { "{site.title}" } else { "{site.headline}" } }
                if !site.subtitle.is_empty() { p { class: "page-summary", "{site.subtitle}" } }
            }
            div { class: "reader-columns legacy-columns",
                div { class: "reader-stack legacy-main-stack",
                    section { class: "panel glass-surface feature-panel glass-lifted", aria_labelledby: "legacy-feature",
                        p { class: "section-label feature-kicker",
                            ui::OutlineIcon { icon: ui::Glyph::Article }
                            "最近发布"
                        }
                        if let Some(post) = articles.first() {
                            h2 { id: "legacy-feature", class: "feature-title",
                                a { href: post_path(post.slug), "{post.title}" }
                            }
                            if !post.summary.is_empty() { p { class: "feature-summary", "{post.summary}" } }
                            {byline_with_media(post, media)}
                            a { class: "tap-link feature-read", href: post_path(post.slug), "阅读全文 →" }
                        } else {
                            h2 { id: "legacy-feature", "没有已发布文章。" }
                        }
                    }
                    if articles.len() > 1 {
                        section { class: "panel glass-surface more-articles glass-frosted", aria_labelledby: "legacy-home-posts",
                            div { class: "panel-heading",
                                h2 { id: "legacy-home-posts", "更多文章" }
                                a { class: "tap-link", href: POSTS, "全部文章 →" }
                            }
                            ul { class: "article-list",
                                for post in articles.iter().skip(1).take(4) {
                                    li { key: "{post.slug}", {ui::article_card_link(
                                        &post_path(post.slug), &post.title, &post.summary, byline_with_media(post, media), false,
                                    )} }
                                }
                            }
                        }
                    }
                }
                aside { class: "reader-stack legacy-context", aria_label: "站点与短记",
                    {site_context(site, media, true)}
                    section { class: "panel glass-surface home-short glass-sheen", aria_labelledby: "legacy-home-shorts",
                        div { class: "panel-heading",
                            h2 { id: "legacy-home-shorts", "短记" }
                            a { class: "tap-link", href: shorts_url, "全部短记 →" }
                        }
                        if catalog.shorts.is_empty() { p { "没有已发布短记。" } }
                        for note in catalog.shorts.iter().take(2) {
                            {short_excerpt(note, media)}
                        }
                    }
                    a { class: "panel glass-surface tap-link context-link", href: ARCHIVE,
                        ui::OutlineIcon { icon: ui::Glyph::Calendar }
                        "按月份浏览归档 →"
                    }
                }
            }
        },
    )
}

fn short_excerpt(note: &Short<'_>, media: Option<PreviewMedia<'_, '_>>) -> Element {
    let excerpt = SearchText::from_public_markdown(note.markdown).excerpt(126);
    let href = format!("{}#note:{}", numbered(SHORTS, note.legacy_page), note.slug);
    rsx! {
        div { class: "short-preview", key: "{note.slug}",
            div { class: "byline",
                time { "{note.date}" }
                span { {shown_authors(&note.authors, media)} }
            }
            a { class: "tap-link short-preview-link", href: "{href}",
                if excerpt.is_empty() { "查看短记" } else { "{excerpt}" }
            }
        }
    }
}

fn site_context(
    site: &ReaderSite,
    media: Option<PreviewMedia<'_, '_>>,
    about_link: bool,
) -> Element {
    let name = &site.default_author;
    let avatar = media.and_then(|media| {
        verified_site_asset(
            media,
            SiteAssetScope::AuthorAvatar(name),
            media.assets.avatar(name)?,
            "avatar",
            &authors::id(name),
        )
    });
    rsx! {
        section { class: "panel glass-surface legacy-profile glass-sheen", aria_label: "站点简介",
            header { class: "legacy-profile-heading",
                if let Some(avatar) = avatar {
                    img { class: "legacy-profile-avatar", src: "{avatar}", width: 52, height: 52, alt: "" }
                }
                div {
                    h2 { if name.is_empty() { "{site.title}" } else { "你好，我是 {name}。" } }
                    if !site.subtitle.is_empty() { p { class: "page-summary", "{site.subtitle}" } }
                }
            }
            if !site.description.is_empty() { p { class: "page-summary", "{site.description}" } }
            if about_link { a { class: "tap-link return-link", href: ABOUT, "更多关于我 →" } }
        }
    }
}

fn post_path(slug: &str) -> String {
    format!("/posts/{slug}/")
}

fn numbered(base: &str, number: usize) -> String {
    if number == 1 {
        base.to_owned()
    } else {
        format!("{base}page/{number}/")
    }
}

fn window(len: usize, per_page: usize, number: usize) -> Option<(std::ops::Range<usize>, usize)> {
    let pages = len.div_ceil(per_page).max(1);
    if !(1..=pages).contains(&number) {
        return None;
    }
    let start = (number - 1) * per_page;
    Some((start..(start + per_page).min(len), pages))
}

fn pager(base: &str, page: usize, pages: usize) -> Element {
    pager_with_suffix(base, page, pages, "")
}

fn pager_with_suffix(base: &str, page: usize, pages: usize, suffix: &str) -> Element {
    rsx! {
        if pages > 1 {
            nav { class: "panel-heading", aria_label: "公开列表分页",
                if page > 1 { a { class: "tap-link", href: format!("{}{suffix}", numbered(base, page - 1)), "上一页" } }
                span { "第 {page} / {pages} 页" }
                if page < pages { a { class: "tap-link", href: format!("{}{suffix}", numbered(base, page + 1)), "下一页" } }
            }
        }
    }
}

fn author_options<'a>(
    names: impl Iterator<Item = &'a String>,
    site: &ReaderSite,
) -> std::collections::BTreeMap<String, &'a str> {
    let names: std::collections::BTreeSet<_> = names.map(String::as_str).collect();
    if names.len() == 1 && names.contains(site.default_author.as_str()) {
        return Default::default();
    }
    names
        .into_iter()
        .map(|name| (authors::id(name), name))
        .collect()
}

fn filter_nav(
    base: &str,
    options: &std::collections::BTreeMap<String, &str>,
    selected: Option<&str>,
) -> Element {
    filter_nav_with_suffix(base, options, selected, "")
}

fn filter_nav_with_suffix(
    base: &str,
    options: &std::collections::BTreeMap<String, &str>,
    selected: Option<&str>,
    suffix: &str,
) -> Element {
    rsx! {
        if !options.is_empty() {
            nav { class: "legacy-author-filters", aria_label: "按署名筛选",
                if selected.is_some() { a { class: "tap-link", href: "{base}{suffix}", "全部作者" } }
                for (id, name) in options.iter() {
                    if Some(id.as_str()) == selected {
                        span { key: "{id}", aria_current: "page", "{name}" }
                    } else {
                        a { key: "{id}", class: "tap-link", href: "{base}author/{id}/{suffix}", "{name}" }
                    }
                }
            }
        }
    }
}

fn list_posts(
    catalog: &Catalog<'_>,
    number: usize,
    site: &ReaderSite,
    author: Option<&str>,
    media: Option<PreviewMedia<'_, '_>>,
) -> Result<Response> {
    let options = author_options(catalog.articles.iter().flat_map(|post| &post.authors), site);
    let name = author.and_then(|id| options.get(id).copied());
    if author.is_some() && name.is_none() {
        return problem(404, "没有这个作者的已发布文章。");
    }
    let mut filtered: Vec<_> = catalog
        .articles
        .iter()
        .filter(|post| name.is_none_or(|name| post.authors.iter().any(|author| author == name)))
        .collect();
    filtered.sort_by(|a, b| b.date.cmp(&a.date));
    let Some((slice, pages)) = window(filtered.len(), POST_PAGE, number) else {
        return problem(404, "找不到这一页。");
    };
    let entries = &filtered[slice];
    let base = author.map_or_else(|| POSTS.to_owned(), |id| format!("{POSTS}author/{id}/"));
    document(
        200,
        "文章",
        POSTS,
        site,
        rsx! {
            div { class: "reader-columns legacy-columns",
              section { class: "panel glass-surface article-index legacy-list", aria_labelledby: "preview-posts",
                div { class: "panel-heading legacy-list-heading",
                    h1 { id: "preview-posts", "文章" }
                    span { class: "page-summary", "共 {filtered.len()} 篇" }
                }
                {filter_nav(POSTS, &options, author)}
                if entries.is_empty() { p { "没有已发布文章。" } }
                ul { class: "article-list", role: "list",
                    for post in entries {
                        li { key: "{post.slug}", {ui::article_card_link(
                            &post_path(post.slug), &post.title, &post.summary, byline_with_media(post, media), true,
                        )} }
                    }
                }
                {pager(&base, number, pages)}
              }
              aside { class: "reader-stack legacy-context", aria_label: "站点简介",
                  {site_context(site, media, true)}
              }
            }
        },
    )
}

enum ShortRow<'note, 'content> {
    Published(&'note Short<'content>),
    Withdrawn(&'content str),
}

type LegacyShortPage<'a> = (usize, Option<&'a str>, Option<&'a [ShortSlot<'a>]>);

fn list_shorts(
    catalog: &Catalog<'_>,
    (number, author, stable_slots): LegacyShortPage<'_>,
    url: &Url,
    site: &ReaderSite,
    media: Option<PreviewMedia<'_, '_>>,
    integrate: bool,
) -> Result<Response> {
    let options = author_options(catalog.shorts.iter().flat_map(|short| &short.authors), site);
    let name = author.and_then(|id| options.get(id).copied());
    if author.is_some() && name.is_none() {
        return problem(404, "没有这个作者的已发布短记。");
    }
    let filtered: Vec<_> = if let Some(slots) = stable_slots.filter(|_| author.is_none()) {
        let mut rows = Vec::with_capacity(slots.len());
        for slot in slots {
            rows.push(match slot {
                ShortSlot::Published(index) => {
                    let Some(short) = catalog.shorts.get(*index) else {
                        return problem(503, "短记书签索引不一致。");
                    };
                    ShortRow::Published(short)
                }
                ShortSlot::Withdrawn(slug) => ShortRow::Withdrawn(slug),
            });
        }
        rows
    } else {
        catalog
            .shorts
            .iter()
            .filter(|short| {
                name.is_none_or(|name| short.authors.iter().any(|author| author == name))
            })
            .map(ShortRow::Published)
            .collect()
    };
    let Some((slice, pages)) = window(filtered.len(), SHORT_PAGE, number) else {
        return problem(404, "找不到这一页。");
    };
    let entries = &filtered[slice];
    let base = author.map_or_else(|| SHORTS.to_owned(), |id| format!("{SHORTS}author/{id}/"));
    document(
        200,
        "短记",
        SHORTS,
        site,
        rsx! {
            div { class: "reader-columns legacy-columns",
              section { class: "panel glass-surface article-index legacy-list legacy-shorts", aria_labelledby: "preview-shorts",
                div { class: "panel-heading legacy-list-heading",
                    h1 { id: "preview-shorts", "短记" }
                    span { class: "page-summary", "共 {catalog.shorts.len()} 条" }
                }
                if integrate {
                    a { class: "tap-link", href: "{SHORTS}{MIXED_SHORTS_SUFFIX}", "查看全部短记（含原生）" }
                }
                {filter_nav(SHORTS, &options, author)}
                if entries.is_empty() { p { "没有已发布短记。" } }
                div { class: "shorts-results",
                    for row in entries {
                        match row {
                            ShortRow::Published(note) => short_card(note, url, media),
                            ShortRow::Withdrawn(slug) => rsx! {
                                div { id: "note:{slug}", class: "page-summary", "这条短记已撤回。" }
                            },
                        }
                    }
                }
                {pager(&base, number, pages)}
              }
              aside { class: "reader-stack legacy-context", aria_label: "站点与短记日历",
                  {site_context(site, media, true)}
                  a { class: "panel glass-surface tap-link context-link", href: "/shorts/calendar/",
                      ui::OutlineIcon { icon: ui::Glyph::Calendar }
                      "短记日历 →"
                  }
              }
            }
        },
    )
}

fn calendar(catalog: &Catalog<'_>, selected: Option<&str>, site: &ReaderSite) -> Result<Response> {
    let mut months = CalendarMonths::new();
    for short in &catalog.shorts {
        let (month, day) = (&short.date[..7], &short.date[..10]);
        let entry = months
            .entry(month.into())
            .or_default()
            .entry(day.into())
            .or_default();
        // Catalog is newest first, so the last occurrence is the earliest
        // short on this day, as in CloudInk's published calendar.
        *entry = (
            entry.0 + 1,
            format!(
                "{}#note:{}",
                numbered(SHORTS, short.legacy_page),
                short.slug
            ),
        );
    }
    calendar_document(&months, selected, site, "")
}

type CalendarMonths =
    std::collections::BTreeMap<String, std::collections::BTreeMap<String, (usize, String)>>;

fn calendar_document(
    months: &CalendarMonths,
    selected: Option<&str>,
    site: &ReaderSite,
    suffix: &str,
) -> Result<Response> {
    let month = selected.or_else(|| months.last_key_value().map(|(key, _)| key.as_str()));
    let days = month.and_then(|month| months.get(month));
    let tabs: Vec<_> = months.keys().rev().map(String::as_str).collect();
    document_with_nav(
        200,
        "短记日历",
        SHORTS,
        site,
        suffix == MIXED_SHORTS_SUFFIX,
        rsx! {
            section { class: "panel glass-surface calendar-panel glass-frosted", aria_labelledby: "legacy-calendar-title",
                h1 { id: "legacy-calendar-title", "短记日历" }
                p { "按北京时间，选一天可跳回对应短记。" }
                a { class: "tap-link", href: format!("{SHORTS}{suffix}"), "全部短记" }
                nav { class: "panel-heading", aria_label: "短记月份",
                    for tab in tabs {
                        if Some(tab) == month {
                            span { key: "{tab}", aria_current: "page", "{tab}" }
                        } else {
                            a { key: "{tab}", class: "tap-link", href: "/shorts/calendar/{tab}/{suffix}", "{tab}" }
                        }
                    }
                }
                if let Some(days) = days {
                    ul { class: "article-list",
                        for (day, (count, target)) in days.iter().rev() {
                            li { key: "{day}",
                                a { class: "tap-link archive-entry",
                                    href: "{target}",
                                    time { datetime: "{day}", "{day}" }
                                    span { "{count} 条" }
                                }
                            }
                        }
                    }
                } else {
                    p { "这个月没有已发布短记。" }
                }
            }
        },
    )
}

fn archive(catalog: &Catalog<'_>, site: &ReaderSite) -> Result<Response> {
    let mut groups: std::collections::BTreeMap<&str, Vec<&Article<'_>>> = Default::default();
    for post in &catalog.articles {
        // Projection validated canonical YYYY-MM-DD; group by original date.
        groups.entry(&post.date[..7]).or_default().push(post);
    }
    for posts in groups.values_mut() {
        posts.sort_by(|a, b| b.date.cmp(&a.date));
    }
    document(
        200,
        "文章归档",
        ARCHIVE,
        site,
        rsx! {
            section { class: "panel glass-surface article-index", aria_labelledby: "archive-title",
                h1 { id: "archive-title", "文章归档" }
                if groups.is_empty() { p { "没有已发布文章。" } }
                for (month, posts) in groups.iter().rev() {
                    section { key: "{month}", class: "archive-group",
                        h2 { "{month}" }
                        ul { class: "article-list",
                            for post in posts {
                                li { key: "{post.slug}",
                                    a { class: "archive-entry tap-link", href: post_path(post.slug),
                                        time { datetime: post.date.as_str(), "{post.date}" }
                                        span { "{post.title}" }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        },
    )
}

fn about(
    source: &str,
    url: &Url,
    site: &ReaderSite,
    media: Option<PreviewMedia<'_, '_>>,
) -> Result<Response> {
    about_document(
        preview_markdown(source, url, Document::About, media),
        site,
        false,
    )
}

fn about_document(
    body: markdown::Markdown,
    site: &ReaderSite,
    from_native: bool,
) -> Result<Response> {
    document_with_nav(
        200,
        "关于",
        ABOUT,
        site,
        from_native,
        rsx! {
            div { class: "reader-columns legacy-columns",
                article { class: "panel glass-surface article-reading glass-reading",
                    div { class: "article-inner",
                        h1 { "关于" }
                        if from_native && body.html.trim().is_empty() {
                            p { "暂未填写关于页面。" }
                        } else {
                            div { class: "prose markdown-body article-prose", dangerous_inner_html: body.html }
                        }
                    }
                }
                aside { class: "reader-stack legacy-context", aria_label: "站点简介",
                    {site_context(site, None, false)}
                }
            }
        },
    )
}

fn short_card(note: &Short<'_>, url: &Url, media: Option<PreviewMedia<'_, '_>>) -> Element {
    let date = &note.date;
    let html = preview_markdown(note.markdown, url, Document::Short(note.slug), media).html;
    rsx! {
        article { class: "panel glass-surface article-reading glass-reading", id: "short-{note.slug}",
            span { id: "note:{note.slug}", aria_hidden: "true" }
            header { class: "note-header byline",
                h2 { time { "{date}" } }
                span { "（北京时间）" }
                span { {shown_authors(&note.authors, media)} }
            }
            div { class: "prose markdown-body article-prose", dangerous_inner_html: html }
        }
    }
}

fn can_scan_search(catalog: &Catalog<'_>) -> bool {
    // This rehearsal has no persistent index. Refuse rather than quietly
    // omitting later history or parsing the full release on every keystroke.
    catalog.articles.len() <= 300
        && catalog
            .articles
            .iter()
            .map(|post| post.markdown.len())
            .sum::<usize>()
            <= 256 * 1024
}

fn search_index(catalog: &Catalog<'_>) -> Result<Response> {
    if !can_scan_search(catalog) {
        return problem(413, "旧站文章超过实时搜索预览上限，未返回不完整索引。");
    }
    let rows: Vec<_> = catalog
        .articles
        .iter()
        .map(|post| {
            serde_json::json!({
                "slug":post.slug, "title":post.title, "description":post.summary,
                "date":post.date, "updated":post.updated,
                "body":SearchText::from_public_markdown(post.markdown),
            })
        })
        .collect();
    asset(
        serde_json::to_vec(&rows)
            .map_err(|_| worker::Error::RustError("legacy search index".into()))?,
        "application/json; charset=utf-8",
    )
}

fn search(catalog: &Catalog<'_>, url: &Url, site: &ReaderSite) -> Result<Response> {
    let Ok(feed::SearchRequest { keyword, start }) = feed::query(url.query().unwrap_or_default())
    else {
        return problem(400, "搜索词或翻页参数无效。");
    };
    const SIZE: usize = 20;
    let mut hits = Vec::new();
    let mut more = false;
    if let Some(query) = Query::new(&keyword) {
        if !can_scan_search(catalog) {
            return problem(413, "旧站文章超过实时搜索预览上限。");
        }
        for (post, text) in catalog
            .articles
            .iter()
            .filter_map(|post| {
                if query.matches(&post.title) || query.matches(&post.summary) {
                    Some((post, post.summary.clone()))
                } else {
                    SearchText::from_public_markdown(post.markdown)
                        .snippet(&query)
                        .map(|text| (post, text))
                }
            })
            .skip(start)
            .take(SIZE + 1)
        {
            if hits.len() == SIZE {
                more = true;
                break;
            }
            hits.push((post, text));
        }
    }
    let page_url = |offset: usize| {
        let query =
            serde_urlencoded::to_string([("q", keyword.clone()), ("start", offset.to_string())])
                .expect("string pairs are form-encodable");
        format!("{SEARCH}?{query}")
    };
    document(
        200,
        "搜索文章",
        SEARCH,
        site,
        rsx! {
            section { class: "panel glass-surface article-index", aria_labelledby: "legacy-search-title",
                h1 { id: "legacy-search-title", "搜索文章" }
                form { action: SEARCH, method: "get",
                    label { r#for: "legacy-search", "标题、摘要或正文" }
                    input { id: "legacy-search", name: "q", r#type: "search", value: "{keyword}", maxlength: "64" }
                    button { r#type: "submit", "搜索" }
                }
                if !keyword.is_empty() && hits.is_empty() { p { "没有找到已发布文章。" } }
                ul { class: "article-list",
                    for (post, text) in hits {
                        li { key: "{post.slug}", {ui::article_card_link(
                            &post_path(post.slug), &post.title, &text, post_byline(post), true,
                        )} }
                    }
                }
                if start > 0 { a { class: "tap-link", href: page_url(start.saturating_sub(SIZE)), "上一页" } }
                if more { a { class: "tap-link", href: page_url(start + SIZE), "下一页" } }
            }
        },
    )
}

fn post_page(
    post: &Article<'_>,
    url: &Url,
    site: &ReaderSite,
    media: Option<PreviewMedia<'_, '_>>,
) -> Result<Response> {
    let body = preview_markdown(post.markdown, url, Document::Article(post.slug), media);
    let article = ui::article_reading(
        &post.title,
        &post.summary,
        byline_with_media(post, media),
        &body,
        POSTS,
        "返回文章列表",
    );
    let authors = post.authors.join("、");
    let layout = ui::article_layout(article, &body.headings, &authors, original_date(post));
    document(200, &post.title, POSTS, site, layout)
}

fn original_date(post: &Article<'_>) -> Element {
    rsx! { time { datetime: post.date.as_str(), "{post.date}" } }
}

fn post_byline(post: &Article<'_>) -> Element {
    byline_with_media(post, None)
}

fn byline_with_media(post: &Article<'_>, media: Option<PreviewMedia<'_, '_>>) -> Element {
    rsx! {
        div { class: "byline",
            span { {shown_authors(&post.authors, media)} }
            span { "发布于 " {original_date(post)} }
            if let Some(updated) = post.updated.as_deref().filter(|date| *date != post.date) {
                span { "更新于 " time { datetime: updated, "{updated}" } }
            }
        }
    }
}

fn preview_markdown(
    body: &str,
    url: &Url,
    scope: Document<'_>,
    media: Option<PreviewMedia<'_, '_>>,
) -> markdown::Markdown {
    let private_link = |href: &str| {
        url.join(href).is_ok_and(|target| {
            matches!(
                target.path().split('/').nth(1),
                Some("studio" | "admin" | "api")
            )
        })
    };
    if let Some(media) = media
        && let Ok(document) = media.evidence.document(scope)
        && let Ok((rewritten, grants)) =
            cloudink_media::rewrite_legacy_raster(body, media.old_origin)
    {
        let (kind, slug) = match scope {
            Document::Article(slug) => ("article", slug),
            Document::Short(slug) => ("short", slug),
            Document::About => ("about", "_"),
        };
        let release = &media.evidence.release().id;
        if let Ok(rendered) =
            markdown::render_public_rehearsal_media(&rewritten, &private_link, &mut |path| {
                let image = private_media(path)?;
                let grant = grants.get(image.id)?;
                document
                    .permits(image, grant)
                    .then(|| format!("{MEDIA}{release}/{kind}/{slug}/{}", image.filename()))
            })
        {
            return rendered;
        }
    }
    // Unsupported markup is escaped, with missing media shown as text.
    markdown::render_public_without_images(body, &private_link)
    .unwrap_or_else(|_| markdown::Markdown {
        html: dioxus_ssr::render_element(rsx! {
            p { role: "status", "旧站预览暂不加载这篇里的图片、链接或原始排版。以下保留为纯文本。" }
            pre { "{body}" }
        }),
        headings: Vec::new(),
    })
}

fn document(
    status: u16,
    title: &str,
    route: &str,
    site: &ReaderSite,
    body: Element,
) -> Result<Response> {
    document_with_nav(status, title, route, site, false, body)
}

fn document_with_nav(
    status: u16,
    title: &str,
    route: &str,
    site: &ReaderSite,
    mixed_short_tab: bool,
    body: Element,
) -> Result<Response> {
    let short_tab = if mixed_short_tab {
        "/shorts/?source=all"
    } else {
        SHORTS
    };
    let route = if mixed_short_tab && route == SHORTS {
        short_tab
    } else {
        route
    };
    let masthead = ui::reader_masthead(
        route,
        HOME,
        &[
            (HOME, ui::Glyph::Home, "首页"),
            (POSTS, ui::Glyph::Article, "文章"),
            (short_tab, ui::Glyph::Notes, "短记"),
            (ARCHIVE, ui::Glyph::Calendar, "归档"),
            (ABOUT, ui::Glyph::About, "关于"),
        ],
        false,
        false,
        site,
    );
    let page_title = if site.formal || site.native.is_some() {
        format!("{title} · {}", site.title)
    } else {
        format!("{title} · CloudInk 预览")
    };
    let html = ui::document_shell(dioxus_ssr::render_element(rsx! {
        head {
            meta { charset: "utf-8" }
            meta { name: "viewport", content: "width=device-width, initial-scale=1, viewport-fit=cover" }
            if !site.formal {
                meta { name: "robots", content: "noindex,nofollow" }
            }
            title { "{page_title}" }
            link { rel: "icon", href: "/favicon.ico" }
            link { rel: "stylesheet", href: "/theme.css" }
            if site.shell_path.is_some() { script { r#type: "module", src: shell_assets::SCRIPT } }
        }
        body { class: "glass-app reader-site legacy-reader", "data-reading-font": site.reading_font.key(),
            "data-cloudink-shell": site.shell_path.as_ref().map(|_| ""),
            a { class: "skip-link", href: "#main", "跳到正文" }
            header { class: "frame workspace-header",
                a { class: "tap-link workspace-brand", href: HOME, "{site.title}" }
                div { class: "legacy-header-actions",
                    if !site.formal { span { class: "legacy-preview-pill", title: "此版本仅展示审核过的公开内容，不影响正式站点", "预览" } }
                    a { class: "tap-link return-link", href: SEARCH, "搜索" }
                }
            }
            {masthead}
            if site.shell_path.is_some() {
                div { id: "cloudink-view-status", role: "status", aria_atomic: "true" }
            }
            main { class: "frame", id: "main", tabindex: "-1", "data-reader-view": site.shell_path.as_deref(),
                {body}
            }
            if !site.footer.is_empty() {
                footer { class: "frame site-footer", "{site.footer}" }
            }
        }
    }));
    Ok(Response::from_html(html)?.with_status(status))
}

fn problem(status: u16, message: &str) -> Result<Response> {
    document(
        status,
        "CloudInk 预览",
        "",
        &ReaderSite::legacy(preview_site(&serde_json::Value::Null)),
        rsx! {
            section { class: "panel glass-surface article-reading glass-reading",
                h1 { "CloudInk 预览" }
                p { role: "alert", "{message}" }
                a { class: "tap-link return-link", href: POSTS, "返回文章列表" }
            }
        },
    )
}

fn redirect(status: u16, target: &str) -> Result<Response> {
    let mut response = Response::empty()?.with_status(status);
    response.headers_mut().set("location", target)?;
    Ok(response)
}

fn legacy_redirect(url: &Url, canonical_path: &str) -> Result<Response> {
    // The target path is generated by this module; the URL API serializes the
    // query from the original request without interpreting it as a target URL.
    if let Some(query) = url.query() {
        redirect(301, &format!("{canonical_path}?{query}"))
    } else {
        redirect(301, canonical_path)
    }
}
