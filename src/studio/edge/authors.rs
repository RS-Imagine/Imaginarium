use dioxus::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use worker::{Include, Request, Response, Result};

use super::{
    Studio, accepts_csrf, invalid_form, media, missing, problem, read_form, redirect,
    repository::{Grant, absent, invalid_object, matching},
    unauthorized,
};
use crate::studio::{
    model::{Kind, valid_id},
    private_image_id, routes,
};

pub(super) const PAGE: &str = "/studio/authors";

const PREFIX: &str = "studio/v1/author-avatar/";

#[derive(Serialize, Deserialize)]
pub(super) struct Avatar {
    #[serde(default)]
    name: String,
    pub(super) image: Option<String>,
    #[serde(default)]
    removed: bool,
    // A remove/re-add cycle must not restore an old conditional-write ETag.
    #[serde(default)]
    revision: u64,
}

#[derive(Deserialize)]
struct AvatarForm {
    csrf: String,
    name: String,
    action: String,
    version: Option<String>,
    image_url: Option<String>,
}

pub(super) fn id(name: &str) -> String {
    blake3::hash(name.as_bytes()).to_hex()[..32].to_owned()
}

fn key(id: &str) -> String {
    format!("{PREFIX}{id}.json")
}

pub(super) fn list_url(kind: Kind, id: &str, page: usize) -> String {
    let section = if kind == Kind::Article {
        "post"
    } else {
        "shorts"
    };
    if page == 1 {
        format!("/{section}/author/{id}/")
    } else {
        format!("/{section}/author/{id}/page/{page}/")
    }
}

// The public URL contains neither a Studio media ID nor an editable post slug.
// A profile change rotates the version on the next server render.
pub(super) struct Avatars {
    versions: Option<HashMap<String, String>>,
}

impl Avatars {
    pub(super) async fn load(studio: &Studio) -> Self {
        let mut versions = HashMap::new();
        let mut cursor = None;
        loop {
            let Ok(page) = profiles(studio, cursor).await else {
                // A failed index read must not hide the page or mint a stale version.
                return Self { versions: None };
            };
            for obj in page.objects() {
                let path = obj.key();
                if let Some(author) = path
                    .strip_prefix(PREFIX)
                    .and_then(|v| v.strip_suffix(".json"))
                    .filter(|v| valid_id(v))
                {
                    versions.insert(author.to_owned(), id(&obj.etag()));
                }
            }
            if !page.truncated() {
                break;
            }
            let Some(next) = page.cursor().filter(|v| !v.is_empty()) else {
                return Self { versions: None };
            };
            cursor = Some(next);
        }
        Self {
            versions: Some(versions),
        }
    }

    fn image(&self, kind: Kind, post: &str, author: String) -> String {
        let Some(versions) = &self.versions else {
            return format!("{}author-avatar/{author}", routes::detail_path(kind, post));
        };
        let version = versions.get(&author).map_or("initial", String::as_str);
        format!("/published/avatars/{author}/{version}")
    }

    /// Keep the 146×44 footprint for joint bylines without clipping a name
    /// into another link. The disclosure works with no browser module loaded.
    pub(super) fn credit(&mut self, kind: Kind, post: &str, names: &[&str], date: &str) -> Element {
        let Some(&first) = names.first() else {
            return rsx! { span { class: "nook-credit", "{date}" } };
        };
        let people = names.join("、");
        let count = names.len();
        let face = self.image(kind, post, id(first));
        let head = rsx! {
            img { src: "{face}", width: "32", height: "32", alt: "", loading: "eager" }
            span {
                strong { if count == 1 { "{first}" } else { "{count} 位作者" } }
                small { "{date}" }
            }
        };
        if count == 1 {
            return rsx! {
                a { class: "nook-credit author-chip", href: list_url(kind, &id(first), 1), title: "{first} · {date}",
                    {head}
                }
            };
        }
        rsx! {
            details { class: "nook-group",
                summary { class: "nook-credit", title: "{people}", aria_label: "查看全部署名：{people}，{date}", {head} }
                {self.links(kind, post, names.iter().copied())}
            }
        }
    }

    pub(super) fn links<'a>(
        &mut self,
        kind: Kind,
        post: &str,
        names: impl IntoIterator<Item = &'a str>,
    ) -> Element {
        let rows = names
            .into_iter()
            .map(|name| {
                let id = id(name);
                let list = list_url(kind, &id, 1);
                let avatar = self.image(kind, post, id);
                (name.to_owned(), list, avatar)
            })
            .collect::<Vec<_>>();
        rsx! {
            if !rows.is_empty() {
                div { class: "published-authors byline",
                    for (name, list, image) in rows {
                        a { class: "author-chip tap-link", href: "{list}",
                            img { class: "published-author-avatar", src: "{image}", alt: "", width: "20", height: "20", loading: "eager" }
                            span { "{name}" }
                        }
                    }
                }
            }
        }
    }
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.trim() == name
        && name.encode_utf16().count() <= 80
        && !name.chars().any(char::is_control)
}

#[derive(Default)]
struct Row {
    version: String,
    image: Option<String>,
    registered: bool,
}

#[derive(Default)]
pub(super) struct Roster {
    rows: BTreeMap<String, Row>,
    removed: BTreeSet<String>,
}

impl Roster {
    pub(super) fn choices(mut self, default: String) -> Vec<String> {
        let mut names = Vec::new();
        // Suppress even an explicitly removed default in the picker. Blank
        // bylines still use the site's default independently of this list.
        if !default.is_empty() && !self.removed.contains(&default) {
            self.rows.remove(&default);
            names.push(default);
        }
        names.extend(self.rows.into_keys());
        names
    }
}

pub(super) async fn profiles(studio: &Studio, cursor: Option<String>) -> Result<worker::Objects> {
    let mut query = studio
        .data
        .0
        .list()
        .prefix(PREFIX)
        .include(vec![Include::CustomMetadata]);
    if let Some(cursor) = cursor {
        query = query.cursor(cursor);
    }
    query.execute().await
}

pub(super) async fn editor_roster(studio: &Studio) -> Result<Roster> {
    roster(studio, Default::default(), profiles(studio, None).await?).await
}

// A profile and its private listing index are one conditional R2 write.
// Older avatar-only records have no name. Resolve them only when a known
// byline hashes to that key; never guess an identity or rewrite it on read.
async fn roster(
    studio: &Studio,
    known: BTreeSet<String>,
    mut page: worker::Objects,
) -> Result<Roster> {
    let by_id: BTreeMap<_, _> = known.iter().map(|name| (id(name), name)).collect();
    let mut roster = Roster::default();
    loop {
        for object in page.objects() {
            let path = object.key();
            let Some(hash) = path
                .strip_prefix(PREFIX)
                .and_then(|s| s.strip_suffix(".json"))
                .filter(|s| valid_id(s))
            else {
                continue;
            };
            let indexed = object.custom_metadata()?.remove("profile");
            let (version, profile) = if let Some(json) = indexed {
                (
                    object.etag(),
                    serde_json::from_str::<Avatar>(&json).map_err(|_| invalid_object())?,
                )
            } else if by_id.contains_key(hash) {
                let Some(record) = studio.data.record::<Avatar>(&path).await? else {
                    continue;
                };
                record
            } else {
                continue;
            };
            let registered = !profile.name.is_empty();
            let name = if registered {
                profile.name
            } else if let Some(name) = by_id.get(hash) {
                (*name).clone()
            } else {
                continue;
            };
            if valid_name(&name) && id(&name) == hash {
                if profile.removed {
                    roster.removed.insert(name);
                    continue;
                }
                roster.rows.insert(
                    name,
                    Row {
                        version,
                        image: profile.image.filter(|s| valid_id(s)),
                        registered,
                    },
                );
            }
        }
        if !page.truncated() {
            break;
        }
        let cursor = page
            .cursor()
            .filter(|s| !s.is_empty())
            .ok_or_else(invalid_object)?;
        page = profiles(studio, Some(cursor)).await?;
    }
    for name in known {
        if !roster.removed.contains(&name) {
            roster.rows.entry(name).or_default();
        }
    }
    Ok(roster)
}

// Settings only: a bounded sample of indexed bylines. Older or unlisted
// authors can be registered by typing their exact name, preserving the PNG.
async fn bylines(studio: &Studio, prefix: &str) -> Result<BTreeSet<String>> {
    let page = studio
        .data
        .0
        .list()
        .prefix(prefix)
        .include(vec![Include::CustomMetadata])
        .limit(100)
        .execute()
        .await?;
    let mut names = BTreeSet::new();
    for object in page.objects() {
        let meta = object.custom_metadata()?;
        if meta.get("visible").is_none_or(|v| v == "1")
            && let Some(raw) = meta.get("authors")
            && let Ok(list) = serde_json::from_str::<Vec<String>>(raw)
        {
            names.extend(list.into_iter().filter(|s| valid_name(s)));
            if names.len() >= 64 {
                break;
            }
        }
    }
    Ok(names)
}

pub(super) async fn known_bylines(studio: &Studio) -> BTreeSet<String> {
    let (drafts, live) = futures_util::join!(
        bylines(studio, "studio/v1/drafts/"),
        bylines(studio, "studio/v1/publication/state/")
    );
    let mut known = drafts.unwrap_or_default();
    known.extend(live.unwrap_or_default());
    known
}

pub(super) async fn manager(
    studio: &Studio,
    grant: &Grant,
    mut known: BTreeSet<String>,
    profiles: Result<worker::Objects>,
    default: &str,
    published: &str,
) -> Element {
    known.extend(
        [default, published]
            .into_iter()
            .filter(|s| valid_name(s))
            .map(str::to_owned),
    );
    let rows = match profiles {
        Ok(page) => roster(studio, known, page).await.map(|list| list.rows),
        Err(error) => Err(error),
    };
    rsx! {
        h3 { "作者名单" }
        form { class: "studio-author-add", action: PAGE, method: "post",
            input { r#type: "hidden", name: "csrf", value: "{grant.csrf}" }
            input { r#type: "hidden", name: "action", value: "add" }
            input { id: "author-name", name: "name", aria_label: "作者姓名", placeholder: "输入作者姓名", required: true, maxlength: "80" }
            imaginarium_ui::ActionButton { class: "studio-button", submit: true, primary: true, "添加作者" }
        }
        small { class: "studio-muted",
            "移出名单只会隐藏文章和短记中的候选作者。已有署名、头像和默认作者不变，按原名添加即可恢复。"
        }
        if let Ok(rows) = rows {
            if !rows.is_empty() {
                div { class: "studio-author-list",
                    for (name, row) in rows {
                        {author_row(grant, &name, row)}
                    }
                }
                small { class: "studio-muted", "头像单独保存，保存后该作者已发布的稿件会同步更新。" }
                a { class: "studio-button studio-author-manual", href: media::PAGE, "上传私有 PNG 图片" }
            }
        } else {
            p { role: "alert", "暂时无法读取作者名单，请重新打开设置。" }
        }
    }
}

fn author_row(grant: &Grant, name: &str, row: Row) -> Element {
    let target = format!("author-image-{}", id(name));
    let path = row
        .image
        .map(|image| format!("{}/{image}.png", media::PAGE));
    let initial = name.chars().next().unwrap_or('·');
    rsx! {
        form { class: "studio-author-row", action: PAGE, method: "post", aria_label: "{name} 的作者设置",
            input { r#type: "hidden", name: "csrf", value: "{grant.csrf}" }
            input { r#type: "hidden", name: "name", value: "{name}" }
            input { r#type: "hidden", name: "version", value: "{row.version}" }
            button { class: "studio-author-avatar", r#type: "button", "data-avatar-target": "{target}",
                aria_label: "为 {name} 上传或选择头像", aria_controls: "studio-media-picker",
                aria_haspopup: "dialog", title: "上传或选择 PNG 头像",
                img { src: path.as_deref(), alt: "", loading: "lazy", width: "48", height: "48" }
                span { aria_hidden: "true", "{initial}" }
            }
            strong { "{name}" }
            label { class: "studio-author-manual", r#for: "{target}",
                "私有 PNG 图片地址（留空恢复首字）"
                input { id: "{target}", name: "image_url", value: path.as_deref().unwrap_or_default(), maxlength: "80" }
            }
            div { class: "studio-setting-actions",
                button { class: "studio-button studio-author-reset", r#type: "button", "data-avatar-reset": "{target}",
                    aria_label: "恢复 {name} 的首字头像", "恢复首字" }
                button { class: "studio-button is-primary", r#type: "submit", name: "action", value: "save",
                    "data-registered": "{row.registered}",
                    if row.registered { "保存头像" } else { "加入名单" }
                }
                if row.registered {
                    button { class: "studio-button studio-author-remove", r#type: "submit", name: "action", value: "remove",
                        aria_label: "将 {name} 移出名单", title: "保留已有署名和头像", "移出名单"
                    }
                }
            }
        }
    }
}

pub(super) async fn save(
    request: &mut Request,
    studio: &Studio,
    grant: &Grant,
    token_hash: &str,
) -> Result<Response> {
    let form: AvatarForm = match read_form(request, 4096).await {
        Ok(form) => form,
        Err(rejection) => return rejection.response(),
    };
    if !accepts_csrf(grant, &form.csrf) {
        return invalid_form();
    }
    let name = form.name.trim();
    if !valid_name(name) {
        return problem(422, "请输入一位作者，姓名最多 80 个字符。");
    }
    let path = key(&id(name));
    let previous = studio.data.record::<Avatar>(&path).await?;
    if previous
        .as_ref()
        .is_some_and(|(_, old)| !old.name.is_empty() && old.name != name)
    {
        return problem(409, "作者记录不匹配，请重新查看名单。");
    }
    let old = previous.as_ref().map(|(_, profile)| profile);
    let registered = old.is_some_and(|p| !p.removed && !p.name.is_empty());
    if form.action != "add"
        && (form.version.as_deref() != Some(previous.as_ref().map_or("", |(tag, _)| tag.as_str()))
            || old.is_some_and(|p| p.removed))
    {
        return problem(409, "作者信息已变化，请重新打开作者名单。");
    }
    let (image, notice) = match form.action.as_str() {
        "add" if registered => return redirect(&format!("{PAGE}?saved=exists")),
        "add" => (old.and_then(|p| p.image.clone()), "added"),
        "remove" if registered => (old.and_then(|p| p.image.clone()), "removed"),
        "save" => {
            let Some(image) = form.image_url.as_deref().map(str::trim) else {
                return invalid_form();
            };
            let image = if image.is_empty() {
                None
            } else {
                let Some(id) = private_image_id(image) else {
                    return problem(422, "头像必须使用本 Studio 已上传的 PNG 图片路径。");
                };
                Some(id.to_owned())
            };
            (image, "1")
        }
        _ => return invalid_form(),
    };
    let refs = super::media_usage::References::local(image.clone().into_iter().collect());
    let profile = serde_json::to_string(&Avatar {
        name: name.to_owned(),
        image,
        removed: form.action == "remove",
        revision: old
            .map_or(0, |p| p.revision)
            .checked_add(1)
            .ok_or_else(invalid_object)?,
    })
    .map_err(|_| invalid_object())?;
    let condition = previous.map_or_else(absent, |(tag, _)| matching(tag));
    use super::media_usage::Commit;
    let put = studio
        .data
        .0
        .put(&path, profile.clone())
        .custom_metadata(HashMap::from([("profile".into(), profile)]))
        .only_if(condition)
        .execute();
    match studio
        .data
        .commit_media(&refs, token_hash, async { Ok(true) }, put)
        .await?
    {
        Commit::Saved => (),
        Commit::Conflict => return problem(409, "作者信息已变化，请重新打开作者名单。"),
        Commit::Revoked => return unauthorized(false),
        Commit::Image(reason) => return problem(422, reason),
    }
    redirect(&format!("{PAGE}?saved={notice}"))
}

pub(super) async fn avatar(
    studio: &Studio,
    kind: Kind,
    post: &str,
    author: &str,
) -> Result<Response> {
    let (site, published) = futures_util::try_join!(
        super::site::published(studio),
        studio.data.published(kind, post)
    )?;
    let Some((_, snapshot)) = published else {
        return missing();
    };
    let names = site.byline(snapshot.fields.byline());
    let Some(name) = names.into_iter().find(|name| id(name) == author) else {
        return missing();
    };
    render_avatar(studio, author, name, None).await
}

// A profile alone is private. Find a live byline, including the published
// default and legacy snapshots whose listing has no authors metadata.
pub(super) async fn public_avatar(
    studio: &Studio,
    author: &str,
    version: &str,
) -> Result<Response> {
    let site = super::site::published(studio).await?;
    for kind in [Kind::Article, Kind::Short] {
        let mut cursor = None;
        loop {
            let (entries, next) = studio.data.published_page(kind, cursor, 128).await?;
            for entry in entries {
                if let Some(names) = &entry.authors
                    && !site
                        .byline(names.iter().map(String::as_str).collect())
                        .iter()
                        .any(|n| id(n) == author)
                {
                    continue;
                }
                if let Some((_, snapshot)) = studio.data.published_listed(kind, &entry).await?
                    && let Some(name) = site
                        .byline(snapshot.fields.byline())
                        .into_iter()
                        .find(|n| id(n) == author)
                {
                    return render_avatar(studio, author, name, Some(version)).await;
                }
            }
            if next.is_none() {
                break;
            }
            cursor = next;
        }
    }
    missing()
}

async fn render_avatar(
    studio: &Studio,
    author: &str,
    name: &str,
    version: Option<&str>,
) -> Result<Response> {
    let profile = studio.data.record::<Avatar>(&key(author)).await?;
    if let Some(requested) = version {
        let current = profile
            .as_ref()
            .map_or_else(|| "initial".to_owned(), |(tag, _)| id(tag));
        if requested != current {
            return redirect(&format!("/published/avatars/{author}/{current}"));
        }
    }
    if let Some((
        _,
        Avatar {
            image: Some(image), ..
        },
    )) = profile
        && valid_id(&image)
    {
        let response = media::download(studio, &image, false).await?;
        if response.status_code() != 404 {
            return Ok(response);
        }
    }
    let initials = match name.chars().next() {
        Some('&') => "&amp;".to_owned(),
        Some('<') => "&lt;".to_owned(),
        Some('>') => "&gt;".to_owned(),
        Some(c) if !c.is_control() => c.to_string(),
        _ => "·".to_owned(),
    };
    let mut response = Response::ok(format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><circle cx="12" cy="12" r="12" fill="#f4ece2"/><text x="12" y="12.4" dominant-baseline="central" text-anchor="middle" fill="#6f442a" font-size="12" font-family="sans-serif">{initials}</text></svg>"##
    ))?;
    response
        .headers_mut()
        .set("content-type", "image/svg+xml; charset=utf-8")?;
    response
        .headers_mut()
        .set("etag", &super::static_etag(initials.as_bytes()))?;
    Ok(response)
}
