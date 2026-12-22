use imaginarium_ui::{Glyph, OutlineIcon};
use std::{
    cell::Cell,
    collections::{BTreeMap, BTreeSet, HashMap},
};

use dioxus::prelude::*;
use futures_util::{StreamExt, stream};
use worker::{FormEntry, Include, Request, Response, ResponseBody, Result, Url};

use super::super::{model::Kind, routes};
use super::repository::{Grant, IMAGE_LAYOUT, IMAGE_PREFIX, Repository, invalid_object, matching};
use super::{
    Studio, accepts_csrf, invalid_form, media_usage, missing, problem, random_hex, read_form,
    redirect, screen_at, unauthorized,
};
use crate::markdown::{self, Markdown};
use crate::chrome::SavedTime;
use crate::{
    image_format::{ImageFormat, MAX_ICON, RULES, bounded, icon_size, inspect, layout_size},
    studio_identifiers::{MediaRef, filename, media_markdown, private_media},
};

pub(super) const PAGE: &str = "/studio/media";
// Serialize memory-intensive backup operations.
thread_local! { static BUSY: Cell<bool> = const { Cell::new(false) }; }
pub(super) struct Transfer;
impl Transfer {
    pub(super) fn begin() -> Option<Self> {
        if BUSY.replace(true) { None } else { Some(Self) }
    }
}
impl Drop for Transfer {
    fn drop(&mut self) {
        BUSY.set(false);
    }
}

fn file_size(size: u64) -> String {
    if size < 1024 {
        format!("{size} B")
    } else if size < 1_048_576 {
        format!("{:.1} KiB", size as f64 / 1024.)
    } else {
        format!("{:.1} MiB", size as f64 / 1_048_576.)
    }
}

fn image_details(format: ImageFormat, mime: &str, size: u64) -> String {
    let label = if format == ImageFormat::Other {
        mime.strip_prefix("image/")
            .and_then(|v| v.split('+').next())
            .unwrap_or("原文件")
    } else {
        format.ext()
    };
    format!("{} · {}", label.to_ascii_uppercase(), file_size(size))
}

pub(super) fn file_choice(id: &str, name: &str, accept: &str, label: &str, help: &str) -> Element {
    rsx! {
        label { class: "studio-file-choice studio-button",
            span {
                OutlineIcon { icon: Glyph::Image }
                "{label}"
            }
            input { id, name, r#type: "file", accept, required: true,
                aria_label: "{label}", aria_describedby: "{help}" }
        }
    }
}

// Read-only compatibility for pre-upgrade hidden objects. Never revive
// or purge those originals just because the UI no longer has a bin.
fn legacy_key(key: &str) -> String {
    format!("{key}.gallery.json")
}

fn hidden(object: &worker::Object) -> Result<bool> {
    #[derive(serde::Deserialize)]
    struct Legacy {
        trashed: bool,
    }
    let value = object
        .custom_metadata()?
        .remove("membership")
        .ok_or_else(invalid_object)?;
    Ok(serde_json::from_str::<Legacy>(&value)
        .map_err(|_| invalid_object())?
        .trashed)
}

async fn was_hidden(studio: &Studio, key: &str) -> Result<bool> {
    Ok(studio
        .data
        .0
        .head(legacy_key(key))
        .await?
        .as_ref()
        .map(hidden)
        .transpose()?
        .unwrap_or(false))
}

struct Picture {
    at: i64,
    path: String,
    name: String,
    details: String,
    version: String,
    usage: Option<media_usage::Usage>,
}

pub(super) async fn page(studio: &Studio, grant: &Grant, url: &Url) -> Result<Response> {
    let param = |key: &str| {
        url.query_pairs()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.into_owned())
    };
    let cursor = param("cursor");
    let query = param("q").unwrap_or_default();
    let text = query.trim().to_lowercase();
    let pick = param("pick").unwrap_or_default();
    let avatar = pick == "avatar";
    let icon = pick == "icon";
    let picking = avatar || icon || pick == "editor";
    if query.chars().count() > 100
        || query.chars().any(char::is_control)
        || cursor.as_ref().is_some_and(|value| {
            value.is_empty() || value.len() > 1024 || value.chars().any(char::is_control)
        })
    {
        return problem(400, "图片搜索词或分页无效，请返回第一页。");
    }
    let mut after = cursor.clone();
    let mut pictures = Vec::new();
    let mut references = None;
    // Read metadata only. Bound sparse searches and preserve the exact R2
    // cursor for the next batch; never report a partial scan as a global miss.
    for _ in 0..8 {
        let mut list = studio
            .data
            .0
            .list()
            .prefix(IMAGE_PREFIX.to_owned())
            .limit(12)
            .include(vec![Include::CustomMetadata]);
        let continued = after.is_some();
        if let Some(value) = after.take() {
            list = list.cursor(value);
        }
        // A normal gallery needs both indexes. Keep the picker metadata-only
        // and defer expensive usage scans for sparse searches until a hit.
        let gallery = if !picking && text.is_empty() && references.is_none() {
            let (page, scan) = futures_util::join!(list.execute(), media_usage::read(studio));
            references = Some(scan);
            page?
        } else {
            list.execute().await?
        };
        // A marker can precede its image in R2 even though its key is longer.
        // Join by exact key within this page; never assume a neighbour's order.
        let objects = gallery.objects();
        let by_key: HashMap<_, _> = objects
            .iter()
            .map(|object| (object.key(), object))
            .collect();
        for (i, object) in objects.iter().enumerate() {
            let key = object.key();
            let Some(file) = key.strip_prefix(IMAGE_PREFIX) else {
                continue;
            };
            let Some(image) = MediaRef::parse(file) else {
                continue;
            };
            if (avatar && image.format != ImageFormat::Png)
                || (icon && (image.format == ImageFormat::Avif || object.size() > MAX_ICON as u64))
            {
                continue;
            }
            let metadata = object.custom_metadata()?;
            let name = metadata
                .get("filename")
                .map(|name| filename(name))
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| "未命名图片".into());
            let mime = metadata
                .get("media_type")
                .map_or(image.format.mime(), String::as_str);
            if !text.is_empty()
                && !name.to_lowercase().contains(&text)
                && !file.contains(&text)
                && !mime.contains(&text)
            {
                continue;
            }
            let mut details = image_details(image.format, mime, object.size());
            if let (Some(w), Some(h)) = (metadata.get("width"), metadata.get("height"))
                && let (Ok(w), Ok(h)) = (w.parse::<u32>(), h.parse::<u32>())
            {
                if icon && !icon_size((w, h)) {
                    continue;
                }
                details.push_str(&format!(" · {w}×{h}"));
            }
            // The fixed-width ID groups an image and its optional marker.
            // Either page boundary can split the pair; only then issue a HEAD.
            let legacy = match by_key.get(&legacy_key(&key)).copied() {
                Some(row) => hidden(row)?,
                None if (continued && i == 0)
                    || (gallery.truncated() && i + 1 == objects.len()) =>
                {
                    was_hidden(studio, &key).await?
                }
                None => false,
            };
            if legacy {
                continue;
            }
            if !picking && references.is_none() {
                references = Some(media_usage::read(studio).await);
            }
            let usage = references
                .as_ref()
                .and_then(|result| result.as_ref().ok())
                .map(|scan| scan.usage(file));
            pictures.push(Picture {
                at: object.uploaded().as_millis() as i64,
                path: format!("{PAGE}/{file}"),
                name,
                details,
                version: object.version(),
                usage,
            });
        }
        after = gallery.cursor().filter(|_| gallery.truncated());
        if after.is_none() || !pictures.is_empty() {
            break;
        }
    }
    pictures.sort_unstable_by_key(|p| std::cmp::Reverse(p.at));
    let page_link = |after: Option<&str>| {
        let mut values = vec![("pick", pick.as_str()), ("q", query.as_str())];
        if let Some(after) = after {
            values.push(("cursor", after));
        }
        format!(
            "{PAGE}?{}",
            serde_urlencoded::to_string(values).unwrap_or_default()
        )
    };
    let first = page_link(None);
    let next = after.as_deref().map(|s| page_link(Some(s)));
    // The native single-file redirect may refer to an object outside
    // this R2 page. Resolve its name privately rather than putting it in the URL.
    let mut added = None;
    if !picking
        && let Some(file) = param("added")
        && let Some(image) = MediaRef::parse(&file)
        && let Some(object) = studio.data.media(image, true).await?
        && !was_hidden(studio, &object.key()).await?
    {
        let path = format!("{PAGE}/{file}");
        let metadata = object.custom_metadata()?;
        let name = metadata
            .get("filename")
            .map(|n| filename(n))
            .unwrap_or_default();
        added = Some((media_markdown(&path, &name), path));
    }
    let accept = if avatar { "image/png" } else { "" };
    let rules = if avatar {
        "头像请选择 PNG。头像会随作者已发布的稿件公开。"
    } else {
        RULES
    };
    let notice = if param("deleted").is_some() {
        "已永久删除图片。"
    } else {
        ""
    };
    // The first picker page may be reused briefly by this mounted dialog.
    // Give a relative budget (not a cookie or timestamp); use the request
    // start in the browser so time spent in flight only shortens it.
    let reuse = picking.then(|| {
        grant
            .expires_at
            .saturating_sub(super::now_millis() / 1000 + 1)
            .min(30)
            .to_string()
    });
    let content = rsx! {
        div { id: "studio-media-library", "data-picker-seconds": reuse,
            if icon {
                p { class: "studio-muted", "原图最多 50 KiB，选择后请保存图标草稿。" }
            } else {
                form { id: "studio-media-upload", method: "post", action: PAGE, enctype: "multipart/form-data",
                    input { r#type: "hidden", name: "csrf", value: "{grant.csrf}" }
                    input { r#type: "hidden", name: "pick", value: "{pick}" }
                    div { class: "studio-media-row",
                        {file_choice("studio-image", "image", accept, if avatar { "选择头像" } else { "选择图片" }, "studio-image-rules studio-upload-status")}
                        button { class: "studio-button is-primary", r#type: "submit",
                            if avatar { "上传并选用" } else if picking { "上传并插入" } else { "上传图片" }
                        }
                        if picking && !avatar {
                            button { id: "studio-insert-ready", hidden: true, class: "studio-button", r#type: "button" }
                        }
                    }
                    small { id: "studio-upload-status", class: "studio-muted", role: "status" }
                    ol { id: "studio-upload-files", role: "list", aria_label: "本次选择的图片" }
                    small { id: "studio-image-rules", class: "studio-muted", "{rules}" }
                }
            }
            if let Some((reference, path)) = added {
                div { class: "studio-media-reference",
                    a { class: "studio-button", href: "{path}", "查看新图片" }
                    input { r#type: "text", readonly: true, value: "{reference}", aria_label: "新图片的 Markdown 引用" }
                    button { class: "studio-button", r#type: "button", "data-copy-media": "true", "复制引用" }
                }
            }
            form { id: "studio-media-search", class: "studio-media-row", role: "search", method: "get", action: PAGE,
                input { r#type: "hidden", name: "pick", value: "{pick}" }
                input { name: "q", r#type: "search", value: "{query}", maxlength: "100",
                    aria_label: "搜索图片", placeholder: "按名称、格式或图片 ID 搜索" }
                imaginarium_ui::ActionButton { class: "studio-button", submit: true, "搜索" }
            }
            if !picking {
                p { id: "studio-gallery-status", role: "status", tabindex: "-1", "{notice}" }
            }
            if matches!(references, Some(Err(_))) {
                p { class: "studio-muted", role: "status", "暂时无法核实引用，已暂停删除。请稍后刷新图库。" }
            }
            if pictures.is_empty() {
                p { id: "studio-media-empty", class: "studio-muted", if next.is_some() { "本批未找到图片，请继续查看下一页。" }
                    else if avatar { "没有匹配的 PNG 头像。" }
                    else if icon { "没有匹配的图标，请返回设置直接选择本地图片。" }
                    else { "没有匹配的图片。" }
                }
            }
            ul { class: "studio-media-grid", role: "list",
                for picture in &pictures {
                    {media_card(picture, &pick, &grant.csrf, studio.swap)}
                }
            }
            nav { class: "studio-actions", aria_label: "图库分页",
                if cursor.is_some() { a { class: "studio-button", href: "{first}", "第一页" } }
                if let Some(next) = next { a { class: "studio-button", href: "{next}", "下一页" } }
            }
        }
    };
    if picking {
        return Response::from_html(dioxus_ssr::render_element(content));
    }
    screen_at(
        studio,
        200,
        grant,
        None,
        "私有图片",
        rsx! {
            header { class: "studio-page-heading",
                h1 { "私有图片" }
            }
            section { class: "panel glass-surface studio-editor glass-reading", aria_label: "私有图片库",
                p { class: "studio-muted", "只能删除未被引用的图片。永久删除后无法恢复。" }
                if param("renamed").is_some() { p { id: "studio-rename-confirmation", role: "status", "图片名称已保存。" } }
                {content}
            }
        },
        match references {
            Some(Ok(scan)) => scan.brand,
            _ => super::site::published_brand(studio).await,
        },
    )
}

fn media_card(picture: &Picture, pick: &str, csrf: &str, defer: bool) -> Element {
    let Picture {
        at,
        path,
        name,
        details,
        version,
        usage,
    } = picture;
    let at = *at;
    let reference = media_markdown(path, name);
    let action = match pick {
        "avatar" => Some("用作头像"),
        "icon" => Some("用作图标"),
        "editor" => Some("插入正文"),
        _ => None,
    };
    rsx! {
        li { class: "glass-surface glass-reading studio-media-card", key: "{path}",
            a { href: "{path}", aria_label: "查看原图：{name}",
                // Enhanced galleries load originals near the viewport. Direct
                // and script-free requests keep native images and links.
                img { "data-version": "{version}", src: (!defer).then_some(path.as_str()), alt: "{name}", loading: "lazy", decoding: "async", "fetchpriority": "low" }
            }
            strong { title: "{name}", "{name}" }
            small { class: "studio-muted", "{details}" }
            small { class: "studio-muted", SavedTime { at } }
            if let Some(label) = action {
                button { class: "studio-button", r#type: "button", "data-insert-media": "{path}", "data-image-name": "{name}",
                    "{label}"
                }
            } else {
                if let Some(rows) = usage {
                    if rows.is_empty() {
                        small { class: "studio-muted", "data-usage": "free", "未引用" }
                    } else {
                        div { class: "studio-media-usage",
                            button { class: "studio-action", r#type: "button", "popovertarget": "usage-{path}",
                                "使用中 · {rows.count()} 处"
                            }
                            div { class: "glass-surface glass-floating studio-media-usage-panel", id: "usage-{path}",
                                "popover": "auto", role: "group", aria_label: "图片引用",
                                ul { class: "studio-media-usage-list",
                                    for article in &rows.articles {
                                        li { key: "{article.id}-{article.published}",
                                            a { href: Kind::Article.edit_url(&article.id), "{article.title}" }
                                            small { class: "studio-muted",
                                                if article.published { "已发布" } else { "草稿" }
                                            }
                                        }
                                    }
                                    for (kind, count) in &rows.other {
                                        li { "{kind} × {count}" }
                                    }
                                }
                            }
                        }
                    }
                } else {
                    small { class: "studio-muted", "引用待核实" }
                }
                input { r#type: "text", readonly: true, value: "{reference}", aria_label: "{name} 的 Markdown 引用" }
                div { class: "studio-media-tools",
                    button { class: "studio-button", r#type: "button", "data-copy-media": "true", title: "复制引用", "复制" }
                    details {
                        summary { class: "studio-button", "改名" }
                        form { action: PAGE, method: "post",
                            input { r#type: "hidden", name: "csrf", value: "{csrf}" }
                            input { r#type: "hidden", name: "path", value: "{path}" }
                            input { name: "filename", value: "{name}", maxlength: "100", required: true, aria_label: "图片新名称" }
                            imaginarium_ui::ActionButton { class: "studio-button", submit: true, "保存" }
                        }
                    }
                    if usage.as_ref().is_some_and(media_usage::Usage::is_empty) {
                        details { class: "studio-delete-confirm",
                            summary { class: "studio-button", "删除" }
                            form { class: "studio-media-delete", action: PAGE, method: "post",
                                input { r#type: "hidden", name: "csrf", value: "{csrf}" }
                                input { r#type: "hidden", name: "path", value: "{path}" }
                                input { r#type: "hidden", name: "action", value: "delete" }
                                input { r#type: "hidden", name: "version", value: "{version}" }
                                small { "永久删除后无法恢复。" }
                                button { class: "studio-button", "data-media-delete": "", r#type: "submit", aria_label: "永久删除 {name}", "永久删除" }
                            }
                        }
                    } else {
                        button { class: "studio-button", r#type: "button", disabled: true,
                            aria_label: if usage.is_some() { "图片正在使用，不能删除" } else { "引用未核实，不能删除" },
                            "删除"
                        }
                    }
                }
                small { class: "studio-muted", "data-delete-notice": "", hidden: true }
            }
        }
    }
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct MediaEdit {
    csrf: String,
    path: String,
    filename: Option<String>,
    action: Option<String>,
    version: Option<String>,
}

async fn edit(
    request: &mut Request,
    studio: &Studio,
    grant: &Grant,
    token_hash: &str,
) -> Result<Response> {
    let form: MediaEdit = match read_form(request, 4096).await {
        Ok(form) => form,
        Err(rejection) => return rejection.response(),
    };
    if !accepts_csrf(grant, &form.csrf) {
        return invalid_form();
    }
    let Some(image) = private_media(&form.path) else {
        return missing();
    };
    if let (Some("delete"), Some(version), None) = (
        form.action.as_deref(),
        form.version.as_deref(),
        &form.filename,
    ) {
        return delete(studio, image, version, token_hash).await;
    }
    let (Some(raw), None, None) = (form.filename, form.action, form.version) else {
        return invalid_form();
    };
    let name = filename(&raw);
    if name.is_empty() || name != raw.trim() {
        return problem(400, "请使用不含斜线和控制字符的图片名称，最多 100 字。");
    }
    let Some(object) = studio.data.media(image, false).await? else {
        return missing();
    };
    if was_hidden(studio, &object.key()).await? {
        return missing();
    }
    let mut metadata = object.custom_metadata()?;
    metadata.insert("filename".into(), name);
    let ResponseBody::Stream(stream) = object.body().ok_or_else(invalid_object)?.response_body()?
    else {
        return Err(invalid_object());
    };
    // Rename streams the original bytes in R2. It must not race the
    // deletion of that same key, even if the content ETag is unchanged.
    let put = studio
        .data
        .0
        .put(object.key(), stream)
        .custom_metadata(metadata)
        .only_if(matching(object.etag()))
        .execute();
    use media_usage::Commit;
    let refs = media_usage::References::local(vec![image.snapshot_key()]);
    match studio
        .data
        .commit_media(&refs, token_hash, async { Ok(true) }, put)
        .await?
    {
        Commit::Saved => redirect(&format!("{PAGE}?renamed=1")),
        Commit::Revoked => unauthorized(false),
        Commit::Image(reason) => problem(422, reason),
        Commit::Conflict => problem(409, "图片已更新，请刷新图库后重试。"),
    }
}

async fn delete(
    studio: &Studio,
    image: MediaRef<'_>,
    version: &str,
    token: &str,
) -> Result<Response> {
    let file = image.filename();
    let key = format!("{IMAGE_PREFIX}{file}");
    let Some(guard) = media_usage::begin_delete(&studio.data, &image.snapshot_key()).await? else {
        return problem(
            409,
            "图片正在变更，未删除。请稍后重试；若持续失败，请检查存储中的图片写入保护记录。",
        );
    };
    let mut deleting = false;
    let result = async {
        let marker = legacy_key(&key);
        let legacy = studio.data.0.head(&marker).await?;
        if legacy.as_ref().map(hidden).transpose()?.unwrap_or(false) {
            return missing();
        }
        let Some(object) = studio.data.media(image, true).await? else {
            return missing();
        };
        if version.is_empty() || object.version() != version {
            return problem(409, "图片状态已变化，请刷新图库。");
        }
        // Hold the deletion intent through the authoritative scan and DELETE.
        // A writer introducing this image must first register a conflicting
        // intent, so stale gallery state cannot authorize removal.
        match media_usage::referenced(studio, image).await {
            Ok(false) => {}
            Ok(true) => return problem(422, "这张图片仍被引用，未删除。请先移除所有引用。"),
            Err(_) => return problem(503, "暂时无法核实图片引用，未删除。请刷新图库后重试。"),
        }
        if studio.data.session(token).await?.is_none() {
            return unauthorized(false);
        }
        // A restored legacy image may still have a redundant false marker.
        // Removing only that marker first leaves the active image usable if
        // the original DELETE fails. Never touch hidden legacy data.
        if legacy.is_some() {
            studio.data.0.delete(&marker).await?;
        }
        deleting = true;
        studio.data.0.delete(&key).await?;
        deleting = false;
        if studio.swap {
            Response::ok(format!("delete {PAGE}/{file}"))
        } else {
            redirect("/studio/media?deleted=1")
        }
    }
    .await;
    // An unacknowledged DELETE might still arrive; in that case do NOT
    // allow a later writer to re-reference a possibly doomed image.
    if !deleting {
        media_usage::release(&studio.data, &guard).await;
    }
    result
}

pub(super) async fn upload(
    request: &mut Request,
    studio: &Studio,
    grant: &Grant,
    token_hash: &str,
) -> Result<Response> {
    let tag = request.headers().get("content-type")?.unwrap_or_default();
    if tag.starts_with("application/x-www-form-urlencoded") {
        return edit(request, studio, grant, token_hash).await;
    }
    if tag.len() >= 512 || tag.split(';').next() != Some("multipart/form-data") {
        return problem(415, "请通过 Studio 的图片上传表单提交。");
    }
    let Ok(form) = request.form_data().await else {
        return problem(400, "无法读取上传表单。");
    };
    let csrf = form.get_all("csrf").unwrap_or_default();
    if !matches!(csrf.as_slice(), [FormEntry::Field(csrf)] if accepts_csrf(grant, csrf)) {
        return invalid_form();
    }
    let files = form.get_all("image").unwrap_or_default();
    let [FormEntry::File(file)] = files.as_slice() else {
        return problem(400, "请选择一张图片。");
    };
    // Dimensions are optional layout hints. Never buffer large originals in Wasm.
    let bytes = if file.size() <= 1024 * 1024 {
        file.bytes().await.unwrap_or_default()
    } else {
        Vec::new()
    };
    let info = inspect(&bytes);
    let size = info.as_ref().map(|i| i.size);
    let declared = file.type_().to_ascii_lowercase();
    let ext = file
        .name()
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    let format = info
        .map(|i| i.format)
        .unwrap_or_else(|| match declared.as_str() {
            "image/jpeg" => ImageFormat::Jpeg,
            "image/png" => ImageFormat::Png,
            "image/webp" => ImageFormat::Webp,
            "image/gif" => ImageFormat::Gif,
            "image/avif" => ImageFormat::Avif,
            "image/bmp" => ImageFormat::Bmp,
            "image/x-icon" | "image/vnd.microsoft.icon" => ImageFormat::Ico,
            _ if safe_image_type(&declared) => ImageFormat::Other,
            _ if ext == "jpeg" => ImageFormat::Jpeg,
            _ => ImageFormat::from_ext(&ext).unwrap_or(ImageFormat::Other),
        });
    let media_type = if safe_image_type(&declared) {
        declared
    } else {
        match ext.as_str() {
            "svg" => "image/svg+xml",
            "heic" => "image/heic",
            "heif" => "image/heif",
            "jxl" => "image/jxl",
            _ => format.mime(),
        }
        .to_owned()
    };
    let pick = match form.get("pick") {
        Some(FormEntry::Field(value)) => value,
        _ => String::new(),
    };
    if pick == "avatar" && format != ImageFormat::Png {
        return problem(415, "头像只支持 PNG 图片。");
    }
    if studio.data.session(token_hash).await?.is_none() {
        return unauthorized(false);
    }
    let id = random_hex::<16>()?;
    let image = MediaRef { id: &id, format };
    let name = filename(&file.name());
    let layout = size.and_then(|s| layout_size(format, s, &bytes));
    use worker::wasm_bindgen::{JsCast, JsValue};
    let raw: worker::web_sys::FormData = JsValue::from(form).unchecked_into();
    let blob: worker::web_sys::File = raw.get("image").unchecked_into();
    let version = studio
        .data
        .put_image(
            image,
            name.clone(),
            size,
            layout,
            &media_type,
            blob.stream(),
        )
        .await?;
    if studio.swap && pick == "gallery" {
        // Render only the new card; no full gallery read per file.
        let path = format!("{PAGE}/{}", image.filename());
        let mut details = image_details(format, &media_type, file.size() as u64);
        if let Some((w, h)) = size {
            details.push_str(&format!(" · {w}×{h}"));
        }
        return Response::from_html(dioxus_ssr::render_element(media_card(
            &Picture {
                at: super::now_millis() as i64,
                path,
                name,
                details,
                version,
                usage: Some(Default::default()),
            },
            &pick,
            &grant.csrf,
            false,
        )));
    }
    if matches!(pick.as_str(), "editor" | "avatar") {
        return Response::ok(format!("{PAGE}/{}", image.filename()));
    }
    redirect(&format!("{PAGE}?added={}", image.filename()))
}

pub(super) fn private_link(base: &Url, source: &str) -> bool {
    base.join(source)
        .is_ok_and(|target| target.host_str() == base.host_str() && routes::studio(target.path()))
}

pub(super) fn validate_public_images(
    studio: &Studio,
    source: &str,
) -> Result<std::result::Result<Vec<String>, &'static str>> {
    let base = Url::parse(&studio.origin)?;
    let mut ids = BTreeSet::new();
    // Validate against the longest rendered paths, not a short placeholder:
    // adding the reader's slug/prefix later must not exceed the HTML budget.
    let prefix = "x".repeat(80);
    if let Err(message) = markdown::render_public_media(
        source,
        &prefix,
        &|link| private_link(&base, link),
        &mut |path| {
            let file = private_media(path)?;
            ids.insert(file.snapshot_key());
            Some("x".repeat(128))
        },
    ) {
        return Ok(Err(message));
    }
    Ok(Ok(ids.into_iter().collect()))
}

pub(super) async fn published_image_sizes(
    repo: &Repository,
    images: &[String],
) -> BTreeMap<String, (u32, u32)> {
    stream::iter(images)
        .map(|reference| async move {
            let file = MediaRef::from_snapshot_key(reference)?;
            let head = repo.media(file, true).await.ok()??;
            let metadata = head.custom_metadata().ok()?;
            let parse = |width: &str, height: &str| {
                let size = (width.parse().ok()?, height.parse().ok()?);
                bounded(size).then_some(size)
            };
            let dimensions = if let Some(layout) = metadata.get(IMAGE_LAYOUT) {
                let (width, height) = layout.split_once(':')?;
                parse(width, height)?
            } else {
                let size = parse(metadata.get("width")?, metadata.get("height")?)?;
                match file.format {
                    ImageFormat::Gif | ImageFormat::Bmp => size,
                    ImageFormat::Jpeg if size.0 != size.1 => {
                        // Existing uploads did not save orientation. Check at
                        // most the JPEG header, only on the publish path.
                        repo.jpeg_layout(file, head.etag(), size).await?
                    }
                    ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::Webp
                        if size.0 == size.1 =>
                    {
                        size
                    }
                    _ => return None,
                }
            };
            Some((reference.clone(), dimensions))
        })
        .buffer_unordered(4)
        .filter_map(std::future::ready)
        .collect()
        .await
}

pub(super) fn reader_markdown(
    studio: &Studio,
    kind: Kind,
    slug: &str,
    snapshot: &super::publications::Snapshot,
) -> std::result::Result<Markdown, &'static str> {
    let origin = Url::parse(&studio.origin).expect("validated origin");
    let path = routes::detail_path(kind, slug);
    let prefix = match kind {
        Kind::Article => String::new(),
        Kind::Short => format!("short-{}-{slug}-", slug.len()),
    };
    let mut sizes = HashMap::new();
    let mut rendered = markdown::render_public_media(
        &snapshot.fields.markdown,
        &prefix,
        &|link| private_link(&origin, link),
        &mut |source| {
            let file = private_media(source)?;
            let reference = file.snapshot_key();
            if !snapshot.images.contains(&reference) {
                return None;
            }
            let url = format!("{path}media/{}", file.filename());
            if let Some(size) = snapshot
                .image_sizes
                .get(&reference)
                .copied()
                .filter(|s| bounded(*s))
            {
                sizes.insert(url.clone(), size);
            }
            Some(url)
        },
    )?;
    rendered.reserve_images(sizes);
    Ok(rendered)
}

pub(super) async fn published_download(
    studio: &Studio,
    kind: Kind,
    slug: &str,
    file: MediaRef<'_>,
    head: bool,
) -> Result<Response> {
    let Some((canonical, snapshot)) = studio.data.published(kind, slug).await? else {
        return missing();
    };
    let reference = file.snapshot_key();
    if !snapshot.images.iter().any(|allowed| allowed == &reference) {
        return missing();
    }
    if canonical != slug {
        if kind != Kind::Article || !routes::valid_slug(slug) {
            return missing();
        }
        return super::redirect(&format!(
            "{}media/{}",
            routes::detail_path(kind, &canonical),
            file.filename()
        ));
    }
    serve(studio, file, head).await
}

pub(super) async fn download(studio: &Studio, id: &str, head: bool) -> Result<Response> {
    serve(
        studio,
        MediaRef {
            id,
            format: ImageFormat::Png,
        },
        head,
    )
    .await
}

pub(super) async fn serve(studio: &Studio, file: MediaRef<'_>, head: bool) -> Result<Response> {
    let object = studio.data.media(file, head).await?;
    let Some(object) = object else {
        return missing();
    };
    let metadata = object.custom_metadata()?;
    let mime = metadata
        .get("media_type")
        .filter(|v| file.format == ImageFormat::Other && safe_image_type(v))
        .map_or(file.format.mime(), String::as_str);
    let mut response = if head {
        Response::empty()?
    } else {
        Response::from_body(object.body().ok_or_else(invalid_object)?.response_body()?)?
    };
    let headers = response.headers_mut();
    headers.set("content-type", mime)?;
    headers.set("etag", &format!("W/\"{}\"", object.version()))?;
    headers.set("x-content-type-options", "nosniff")?;
    headers.set(
        "content-security-policy",
        "sandbox; default-src 'none'; frame-ancestors 'none'",
    )?;
    headers.set("cross-origin-resource-policy", "same-origin")?;
    headers.set("content-length", &object.size().to_string())?;
    headers.set(
        "content-disposition",
        &format!("inline; filename=\"studio.{}\"", file.format.ext()),
    )?;
    Ok(response)
}

// Never reflect active document types or untrusted parameters into response headers.
fn safe_image_type(value: &str) -> bool {
    value.strip_prefix("image/").is_some_and(|sub| {
        !sub.is_empty()
            && sub.len() <= 127
            && sub
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"+.-_".contains(&b))
    })
}
