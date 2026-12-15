use std::collections::BTreeSet;

use dioxus::prelude::*;
use worker::{
    FormEntry, Headers, Include, Method, Request, RequestInit, Response, Result, Url,
    js_sys::Uint8Array,
};

use super::super::{model::Kind, routes};
use super::repository::{Grant, IMAGE_PREFIX, invalid_object};
use super::{
    FormRejection, Studio, accepts_csrf, invalid_form, missing, problem, random_hex, read_body,
    redirect, screen_at, unauthorized,
};
use crate::markdown::{self, Markdown};
use crate::{
    image_format::{ImageFormat, MAX_FILE, inspect},
    studio_identifiers::{MediaRef, private_media},
};

pub(super) const PAGE: &str = "/studio/media";
const ACCEPT: &str = "image/png,image/jpeg,image/webp,image/gif";
const MAX_FORM: usize = MAX_FILE + 4096;
const MAX_IMAGES_PER_PUBLICATION: usize = 12;

fn filename(name: &str) -> String {
    name.rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(100)
        .collect()
}

pub(super) async fn page(studio: &Studio, grant: &Grant, url: &Url) -> Result<Response> {
    let cursor = url
        .query_pairs()
        .find(|(key, _)| key == "cursor")
        .map(|(_, value)| value.into_owned());
    if cursor.as_ref().is_some_and(|value| {
        value.is_empty() || value.len() > 1024 || value.chars().any(char::is_control)
    }) {
        return problem(400, "图库分页无效，请返回第一页。");
    }
    let mut query = studio
        .data
        .0
        .list()
        .prefix(IMAGE_PREFIX.to_owned())
        .limit(18)
        .include(vec![Include::CustomMetadata]);
    if let Some(cursor) = cursor.as_ref() {
        query = query.cursor(cursor.clone());
    }
    let gallery = query.execute().await?;
    let mut pictures = Vec::new();
    for object in gallery.objects() {
        let key = object.key();
        let Some(file) = key.strip_prefix(IMAGE_PREFIX) else {
            continue;
        };
        let path = format!("{PAGE}/{file}");
        if private_media(&path).is_none() || !(1..=MAX_FILE as u64).contains(&object.size()) {
            continue;
        }
        let name = object
            .custom_metadata()?
            .get("filename")
            .map(|name| filename(name))
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| "未命名图片".into());
        let size = object.size();
        pictures.push((path, name, size));
    }
    let next = gallery
        .cursor()
        .filter(|_| gallery.truncated())
        .and_then(|cursor| {
            serde_urlencoded::to_string([("cursor", cursor)])
                .ok()
                .map(|query| format!("{PAGE}?{query}"))
        });
    let added = url
        .query_pairs()
        .find(|(name, _)| name == "added")
        .map(|(_, value)| format!("{PAGE}/{value}"))
        .filter(|path| private_media(path).is_some());
    screen_at(
        200,
        grant,
        None,
        "私有图片",
        rsx! {
            header { class: "studio-page-heading", h1 { "私有图片" } }
            section { class: "panel glass-surface studio-editor glass-reading", aria_label: "上传私有图片",
                form { method: "post", action: PAGE, enctype: "multipart/form-data", class: "studio-login-form",
                    input { r#type: "hidden", name: "csrf", value: "{grant.csrf}" }
                    div { class: "studio-field",
                        label { r#for: "studio-image", "选择 PNG、JPEG、GIF 或静态 WebP" }
                        input { id: "studio-image", name: "image", r#type: "file", accept: ACCEPT,
                            required: true, aria_describedby: "studio-image-rules" }
                    }
                    p { id: "studio-image-rules", class: "studio-muted", "最大 2 MiB，宽和高各不超过 2048 像素。发布时保留原始字节，照片可能包含拍摄信息。" }
                    button { class: "studio-button is-primary", r#type: "submit", "上传图片" }
                }
                if let Some(path) = added {
                    p { role: "status", "图片已上传。复制下面一行到草稿正文，替换图片描述。" }
                    p { class: "studio-media-reference", code { "![图片描述]({path})" } }
                    a { class: "studio-button", href: "{path}", "查看图片" }
                }
            }
            section { class: "panel glass-surface studio-editor glass-frosted", aria_labelledby: "private-gallery",
                h2 { id: "private-gallery", "图片库" }
                p { class: "studio-muted", "仅 Studio 可浏览。复制 Markdown 到稿件正文后，发布时只会公开该稿件实际引用的图片。" }
                if pictures.is_empty() {
                    p { class: "studio-muted", "本页没有图片。" }
                }
                ul { class: "studio-media-grid", role: "list",
                    for (path, name, size) in &pictures {
                        li { class: "glass-surface glass-reading studio-media-card", key: "{path}",
                            a { href: "{path}", aria_label: "查看图片：{name}",
                                img { src: "{path}", alt: "{name}", loading: "lazy", decoding: "async" }
                            }
                            strong { "{name}" }
                            small { class: "studio-muted", "{size} 字节" }
                            input { r#type: "text", readonly: true, value: "![图片描述]({path})",
                                aria_label: "{name} 的 Markdown 引用" }
                        }
                    }
                }
                nav { class: "studio-actions", aria_label: "图库分页",
                    if cursor.is_some() { a { class: "studio-button", href: PAGE, "第一页" } }
                    if let Some(next) = next { a { class: "studio-button", href: "{next}", "下一页" } }
                }
            }
        },
    )
}

pub(super) async fn upload(
    request: &mut Request,
    studio: &Studio,
    grant: &Grant,
    token_hash: &str,
) -> Result<Response> {
    let Some(tag) = request
        .headers()
        .get("content-type")?
        .filter(|tag| tag.len() < 512 && tag.split(';').next() == Some("multipart/form-data"))
    else {
        return problem(415, "请通过 Studio 的图片上传表单提交。");
    };
    let bytes = match read_body(request, MAX_FORM).await {
        Ok(bytes) => bytes,
        Err(FormRejection::TooLarge) => return too_large(),
        Err(other) => return other.response(),
    };
    let headers = Headers::new();
    headers.set("content-type", &tag)?;
    let mut init = RequestInit::new();
    init.with_method(Method::Post)
        .with_headers(headers)
        .with_body(Some(Uint8Array::from(bytes.as_slice()).into()));
    let mut bounded = Request::new_with_init(request.url()?.as_str(), &init)?;
    let Ok(form) = bounded.form_data().await else {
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
    if file.size() > MAX_FILE {
        return too_large();
    }
    let bytes = file.bytes().await?;
    let Some(format) = inspect(&bytes).filter(|format| format.accepts(&file.type_())) else {
        return problem(
            415,
            "请选择格式与内容一致、尺寸符合要求的 PNG、JPEG、GIF 或静态 WebP。",
        );
    };
    if studio.data.session(token_hash).await?.is_none() {
        return unauthorized(false);
    }
    let id = random_hex::<16>()?;
    let image = MediaRef { id: &id, format };
    studio
        .data
        .put_image(image, filename(&file.name()), bytes)
        .await?;
    redirect(&format!("{PAGE}?added={}", image.filename()))
}

pub(super) fn private_link(base: &Url, source: &str) -> bool {
    base.join(source)
        .is_ok_and(|target| target.host_str() == base.host_str() && routes::studio(target.path()))
}

pub(super) async fn validate_public_images(
    studio: &Studio,
    source: &str,
) -> Result<std::result::Result<Vec<String>, &'static str>> {
    let base = Url::parse(&studio.origin)?;
    let mut ids = BTreeSet::new();
    if let Err(message) =
        markdown::render_public_media(source, "", &|link| private_link(&base, link), &mut |path| {
            let file = private_media(path)?;
            ids.insert(file.snapshot_key());
            (ids.len() <= MAX_IMAGES_PER_PUBLICATION).then(|| "/media.png".to_owned())
        })
    {
        return Ok(Err(message));
    }
    for id in &ids {
        let file = MediaRef::from_snapshot_key(id).ok_or_else(invalid_object)?;
        let valid = studio
            .data
            .media(file, true)
            .await?
            .is_some_and(|image| (1..=MAX_FILE as u64).contains(&image.size()));
        if !valid {
            return Ok(Err("正文引用的图片已不存在，请从私有图片库重新选择。"));
        }
    }
    Ok(Ok(ids.into_iter().collect()))
}

pub(super) fn reader_markdown(
    studio: &Studio,
    kind: Kind,
    slug: &str,
    source: &str,
    visible_images: &[String],
) -> std::result::Result<Markdown, &'static str> {
    let origin = Url::parse(&studio.origin).expect("validated origin");
    let path = routes::detail_path(kind, slug);
    let prefix = match kind {
        Kind::Article => String::new(),
        Kind::Short => format!("short-{}-{slug}-", slug.len()),
    };
    markdown::render_public_media(
        source,
        &prefix,
        &|link| private_link(&origin, link),
        &mut |source| {
            let file = private_media(source)?;
            let reference = file.snapshot_key();
            visible_images
                .iter()
                .any(|allowed| allowed == &reference)
                .then(|| format!("{path}media/{}", file.filename()))
        },
    )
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
    if canonical != slug || !snapshot.images.iter().any(|allowed| allowed == &reference) {
        return missing();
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
    if object.size() > MAX_FILE as u64 {
        return Err(invalid_object());
    }
    let mut response = if head {
        Response::empty()?
    } else {
        Response::from_body(object.body().ok_or_else(invalid_object)?.response_body()?)?
    };
    let headers = response.headers_mut();
    headers.set("content-type", file.format.mime())?;
    headers.set("content-length", &object.size().to_string())?;
    headers.set(
        "content-disposition",
        &format!("inline; filename=\"studio.{}\"", file.format.ext()),
    )?;
    Ok(response)
}

fn too_large() -> Result<Response> {
    problem(413, "图片超过 2 MiB，请缩小后重试。")
}
