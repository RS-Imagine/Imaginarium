//! Phase A: a private native edit copy of one exact active CloudInk item.
//! Source R2 is read only; no public claim, snapshot, or visibility write.
use dioxus::prelude::*;
use pulldown_cmark::{Event, Options, Parser, Tag};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use worker::{Env, Method, Request, Response, Result, Url};

use crate::{
    cloudink_media::valid_origin,
    cloudink_r2::valid_release_id,
    cloudink_reader::{self, Catalog, SHORT_PAGE},
    markdown,
    studio::{
        dates::Dates,
        model::{Fields, Kind, valid_id},
    },
};

use super::{
    Studio, accepts_csrf,
    cloudink_public::{self, Mode},
    cloudink_source::{CapturedPublication, Failure},
    invalid_form, missing, read_form, redirect,
    repository::{Grant, Save},
    screen_at, unauthorized,
};

pub(super) const PREFIX: &str = "/studio/settings/cloudink-adopt/";
const FLAG: &str = "IMAGINARIUM_CLOUDINK_ADOPT";
const RESERVED: &str = "c10d1a0d";
const PAGE_SIZE: usize = 10;

pub(super) fn reserved_draft_id(id: &str) -> bool {
    valid_id(id) && id.starts_with(RESERVED)
}

pub(super) fn enabled(env: &Env, url: &Url) -> bool {
    cloudink_public::preview_mode(env, url) == Some(Mode::Integration)
        && env
            .var(FLAG)
            .ok()
            .is_some_and(|flag| flag.to_string() == "true")
}

#[derive(Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct LegacyOrigin {
    schema: u8,
    scope: String,
    source_origin: String,
    slug: String,
    pub(super) path: String,
    aliases: Vec<String>,
    pub(super) date: String,
    updated: Option<String>,
    byline: Vec<String>,
    release_id: String,
    source_sha256: String,
    pointer: Identity,
    release: Identity,
}

#[derive(Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Identity {
    etag: String,
    version: String,
    length: u64,
    sha256: String,
}

impl From<&super::cloudink_attested::Envelope> for Identity {
    fn from(row: &super::cloudink_attested::Envelope) -> Self {
        Self {
            etag: row.etag.clone(),
            version: row.version.clone(),
            length: row.length,
            sha256: row.sha256.clone(),
        }
    }
}

impl LegacyOrigin {
    fn id(&self) -> String {
        let scope = format!(
            "imaginarium:cloudink-private-draft:v1\0{}\0{}\0{}",
            self.source_origin, self.scope, self.slug
        );
        let hash = sha(scope.as_bytes());
        format!("{RESERVED}{}", &hash[..24])
    }

    pub(super) fn matches(&self, kind: Kind, id: &str) -> bool {
        self.schema == 1
            && self.scope == scope(kind)
            && valid_slug(&self.slug)
            && valid_origin(&self.source_origin)
            && valid_release_id(&self.release_id)
            && id == self.id()
    }

    fn fingerprint(&self) -> Result<String> {
        Ok(sha(&super::repository::encode(self)?))
    }
}

fn sha(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn scope(kind: Kind) -> &'static str {
    match kind {
        Kind::Article => "article",
        Kind::Short => "short",
    }
}

fn valid_slug(value: &str) -> bool {
    (1..=100).contains(&value.len())
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
}

fn target(path: &str) -> Option<(Kind, &str)> {
    let (kind, slug) = path.split_once('/')?;
    let kind = match kind {
        "article" => Kind::Article,
        "short" => Kind::Short,
        _ => return None,
    };
    valid_slug(slug).then_some((kind, slug))
}

struct Item {
    source: LegacyOrigin,
    fields: Fields,
}

fn item(
    capture: &CapturedPublication,
    catalog: &Catalog<'_>,
    kind: Kind,
    slug: &str,
    source_origin: &str,
) -> Option<Item> {
    let (title, summary, date, updated, byline, markdown, aliases, raw, path) = match kind {
        Kind::Article => {
            let post = catalog.articles.iter().find(|post| post.slug == slug)?;
            (
                &*post.title,
                &*post.summary,
                &*post.date,
                post.updated.as_deref(),
                &post.authors,
                post.markdown,
                &post.aliases,
                capture.active.markdown_posts.get(slug)?,
                format!("/posts/{slug}/"),
            )
        }
        Kind::Short => {
            let (index, note) = catalog
                .shorts
                .iter()
                .enumerate()
                .find(|(_, note)| note.slug == slug)?;
            let number = index / SHORT_PAGE + 1;
            let path = if number == 1 {
                format!("/shorts/#note:{slug}")
            } else {
                format!("/shorts/page/{number}/#note:{slug}")
            };
            (
                "",
                "",
                &*note.date,
                None,
                &note.authors,
                note.markdown,
                &note.aliases,
                capture.active.markdown_shorts.get(slug)?,
                path,
            )
        }
    };
    let source = LegacyOrigin {
        schema: 1,
        scope: scope(kind).into(),
        source_origin: source_origin.into(),
        slug: slug.into(),
        path,
        aliases: aliases.clone(),
        date: date.into(),
        updated: updated.map(str::to_owned),
        byline: byline.clone(),
        release_id: capture.active.id.clone(),
        source_sha256: sha(raw.as_bytes()),
        pointer: Identity::from(&capture.pointer),
        release: Identity::from(&capture.release),
    };
    let fields = Fields {
        dates: Dates {
            date: Some(source.date.clone()),
            updated: source.updated.clone(),
        },
        title: title.into(),
        summary: summary.into(),
        authors: String::new(),
        author_names: Some(byline.clone()),
        markdown: markdown.into(),
    };
    Some(Item { source, fields })
}

fn eligible(
    item: &Item,
    kind: Kind,
    url: &Url,
    old_origin: &str,
) -> std::result::Result<(), &'static str> {
    item.fields.validate(kind)?;
    let mut normalized = item.fields.clone();
    normalized.normalize(kind);
    if normalized != item.fields {
        return Err("原稿的空格或换行不能原样保留，本次不复制。");
    }
    let body = &item.fields.markdown;
    if body
        .chars()
        .any(|ch| ch.is_control() && !matches!(ch, '\n' | '\t'))
    {
        return Err("正文含编辑器无法原样保留的控制字符，本次不复制。");
    }
    for event in Parser::new_ext(body, Options::all()) {
        match event {
            Event::Start(Tag::Image { .. }) => {
                return Err(
                    "这篇包含图片。当前只复制纯文本和兼容 Markdown，不移除或改写旧站图片。",
                );
            }
            Event::Html(_) | Event::InlineHtml(_) => {
                return Err("这篇包含原始 HTML 或旧站图片标记，本次不会移除或改写。");
            }
            Event::InlineMath(_)
            | Event::DisplayMath(_)
            | Event::FootnoteReference(_)
            | Event::TaskListMarker(_)
            | Event::Start(
                Tag::FootnoteDefinition(_)
                | Tag::DefinitionList
                | Tag::Superscript
                | Tag::Subscript
                | Tag::BlockQuote(Some(_))
                | Tag::MetadataBlock(_),
            ) => {
                return Err("这篇使用尚不能原样保留的 Markdown 扩展，本次不复制。");
            }
            _ => {}
        }
    }
    let here = url.origin().ascii_serialization();
    let legacy =
        Url::parse(&format!("{old_origin}{}", item.source.path)).map_err(|_| "原公开地址无效。")?;
    let combined =
        Url::parse(&format!("{here}{}", item.source.path)).map_err(|_| "原公开地址无效。")?;
    markdown::render_public(body, &|link| {
        [&legacy, &combined].iter().any(|base| {
            base.join(link).is_ok_and(|target| {
                let origin = target.origin().ascii_serialization();
                (origin == here || origin == old_origin)
                    && matches!(
                        target.path().split('/').nth(1),
                        Some("studio" | "admin" | "api" | "images" | "cloudink-media")
                    )
            })
        })
    })?;
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Confirm {
    csrf: String,
    fingerprint: String,
}

pub(super) async fn run(
    request: &mut Request,
    studio: &Studio,
    owner: &Grant,
    url: &Url,
    env: &Env,
    token_hash: &str,
) -> Result<Response> {
    if !enabled(env, url) {
        return missing();
    }
    let Some(relative) = url.path().strip_prefix(PREFIX) else {
        return missing();
    };
    let method = request.method();
    let candidate = if relative.is_empty() && matches!(method, Method::Get | Method::Head) {
        None
    } else if let Some(target) = target(relative).filter(|_| url.query().is_none()) {
        Some(target)
    } else {
        return missing();
    };
    let form = if method == Method::Post {
        let form: Confirm = match read_form(request, 2048).await {
            Ok(form) => form,
            Err(error) => return error.response(),
        };
        if !accepts_csrf(owner, &form.csrf) {
            return invalid_form();
        }
        Some(form)
    } else {
        None
    };
    let Some((source, origin)) = studio
        .cloudink_source
        .as_ref()
        .and_then(|source| source.origin().map(|origin| (source, origin)))
    else {
        return issue(owner, 412, "缺少旧桶或已验证的旧站源域名。未创建副本。");
    };
    let capture = match source.capture_current().await {
        Ok(capture) => capture,
        Err(error) => return source_issue(owner, error),
    };
    let Ok(catalog) = cloudink_reader::project(&capture.active) else {
        return issue(owner, 422, "当前旧站发布数据不兼容。未读取草稿或历史版本。");
    };
    let Some((kind, slug)) = candidate else {
        if let Err(error) = source.finish_capture(&capture).await {
            return source_issue(owner, error);
        }
        return index(owner, url, &catalog);
    };
    let Some(item) = item(&capture, &catalog, kind, slug, origin) else {
        return issue(
            owner,
            404,
            "仅能复制当前公开版本的准确地址，旧别名、草稿和历史版本不可复制。",
        );
    };
    let fingerprint = item.source.fingerprint()?;
    if form
        .as_ref()
        .is_some_and(|form| form.fingerprint != fingerprint)
    {
        return issue(
            owner,
            409,
            "旧站版本或选择已变化，请重新打开。没有覆盖现有副本。",
        );
    }
    let id = item.source.id();
    if let Err(error) = source.finish_capture(&capture).await {
        return source_issue(owner, error);
    }
    if let Some(existing) = studio.data.draft_header(kind, &id).await? {
        if existing.adoption.as_ref() == Some(&item.source) {
            return redirect(&kind.edit_url(&id));
        }
        return issue(owner, 409, "此地址已留有其他来源版本的副本，未修改它。");
    }
    if let Err(reason) = eligible(&item, kind, url, origin) {
        return issue(owner, 422, reason);
    }
    if form.is_none() {
        let exact = format!("{}{}", item.source.source_origin, item.source.path);
        let action = format!("{PREFIX}{}/{slug}", scope(kind));
        let name = kind.display_title(&item.fields.title);
        let byline = item.source.byline.join("、");
        let excerpt: String = item.fields.markdown.chars().take(160).collect();
        return screen_at(
            200,
            owner,
            Some(kind),
            "建立旧站私有修改稿",
            rsx! {
                section { class: "panel glass-surface studio-editor",
                    h1 { "建立旧站私有修改稿" }
                    h2 { "{name}" }
                    p { code { "{exact}" } }
                    p { "{item.source.date} · {byline}" }
                    if !excerpt.is_empty() { p { "{excerpt}" } }
                    p { "只复制当前已发布的兼容文字到私有编辑器，不读取旧草稿，不会发布、改址或修改旧桶。" }
                    p { "试验副本暂不进入普通稿件列表或 ZIP 备份。保存后可从这里再次打开。" }
                    form { method: "post", action: "{action}",
                        input { r#type: "hidden", name: "csrf", value: "{owner.csrf}" }
                        input { r#type: "hidden", name: "fingerprint", value: "{fingerprint}" }
                        button { r#type: "submit", class: "studio-button is-primary", "创建私有修改稿" }
                    }
                    a { href: PREFIX, class: "studio-button", "选择其他原稿" }
                }
            },
        );
    }
    match studio
        .data
        .adopt(kind, &id, &item.fields, &item.source, token_hash)
        .await?
    {
        Save::Saved(_) => {
            // R2 cannot transact across buckets. If the source changes in
            // this final interval, keep the exact old copy private; do not
            // delete it or claim it still represents the new active source.
            if source.finish_capture(&capture).await.is_err() {
                return screen_at(
                    409,
                    owner,
                    Some(kind),
                    "旧站版本已变化",
                    rsx! {
                        p { role: "alert", "旧站在复制期间切换了发布版本。已保留私有副本，未修改网站；请先核对来源。" }
                        a { href: kind.edit_url(&id), "打开保留的私有副本" }
                    },
                );
            }
            redirect(&kind.edit_url(&id))
        }
        Save::Revoked => unauthorized(false),
        Save::Conflict | Save::Missing => issue(owner, 409, "私有副本已变化。没有覆盖已保存编辑。"),
    }
}

fn index(owner: &Grant, url: &Url, catalog: &Catalog<'_>) -> Result<Response> {
    let shorts = url
        .query_pairs()
        .any(|(key, value)| key == "view" && value == "shorts");
    let kind = if shorts { Kind::Short } else { Kind::Article };
    let items: Vec<_> = if shorts {
        catalog
            .shorts
            .iter()
            .map(|row| (row.slug, row.date.as_str()))
            .collect()
    } else {
        catalog
            .articles
            .iter()
            .map(|row| (row.slug, row.title.as_str()))
            .collect()
    };
    let number = match url.query_pairs().find(|(key, _)| key == "page") {
        None => 1,
        Some((_, value)) => {
            let Ok(number) = value.parse::<usize>() else {
                return missing();
            };
            if !(1..=items.len().div_ceil(PAGE_SIZE).max(1)).contains(&number) {
                return missing();
            }
            number
        }
    };
    let start = (number - 1) * PAGE_SIZE;
    let page_link = |number| format!("{PREFIX}?view={}&page={number}", kind.segment());
    screen_at(
        200,
        owner,
        Some(kind),
        "复制旧站公开原稿",
        rsx! {
            section { class: "panel glass-surface studio-editor",
                h1 { "复制旧站公开原稿" }
                p { "当前只支持可原样保存的兼容 Markdown。原始 HTML、图片、超出长度限制或未发布内容不会复制。" }
                a { href: PREFIX, class: "studio-button", "文章" }
                a { href: "{PREFIX}?view=shorts", class: "studio-button", "短记" }
                ul {
                    for (slug, label) in items.iter().skip(start).take(PAGE_SIZE) {
                        li { key: "{slug}", a { href: format!("{PREFIX}{}/{slug}", scope(kind)), "{label}" } small { " · {slug}" } }
                    }
                }
                if number > 1 { a { href: page_link(number - 1), class: "studio-button", "上一页" } }
                if start + PAGE_SIZE < items.len() { a { href: page_link(number + 1), class: "studio-button", "下一页" } }
            }
        },
    )
}

fn source_issue(owner: &Grant, error: Failure) -> Result<Response> {
    match error {
        Failure::Changed => issue(owner, 409, "旧站当前发布版本变化了，请重新打开。"),
        Failure::TooLarge => issue(owner, 413, "旧站发布版本超过读取上限。未创建副本。"),
        Failure::Storage => issue(owner, 503, "暂时读不到旧桶。未创建副本。"),
        _ => issue(
            owner,
            422,
            "没有可验证的当前公开版本。未读取草稿或历史版本。",
        ),
    }
}

fn issue(owner: &Grant, status: u16, message: &str) -> Result<Response> {
    screen_at(
        status,
        owner,
        None,
        "复制旧站公开原稿",
        rsx! {
            section { class: "panel glass-surface studio-editor",
                h1 { "复制旧站公开原稿" }
                p { role: "alert", "{message}" }
                a { href: PREFIX, class: "studio-button", "返回列表" }
            }
        },
    )
}
