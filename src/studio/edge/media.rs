use dioxus::prelude::*;
use worker::{
    FormEntry, Headers, Method, Request, RequestInit, Response, Result, Url, js_sys::Uint8Array,
};

use super::super::private_image_id;
use super::repository::{Grant, invalid_object};
use super::{
    FormRejection, Studio, accepts_csrf, invalid_form, missing, problem, random_hex, read_body,
    redirect, screen_at, unauthorized,
};

pub(super) const PAGE: &str = "/studio/media";
const PNG: &str = "image/png";
const MAX_FILE: usize = 256 * 1024;
const MAX_FORM: usize = MAX_FILE + 4096;

pub(super) fn page(grant: &Grant, url: &Url) -> Result<Response> {
    let added = url
        .query_pairs()
        .find(|(name, _)| name == "added")
        .map(|(_, value)| format!("{PAGE}/{value}"))
        .filter(|path| private_image_id(path).is_some());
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
                        label { r#for: "studio-image", "选择 PNG 图片" }
                        input { id: "studio-image", name: "image", r#type: "file", accept: PNG,
                            required: true, aria_describedby: "studio-image-rules" }
                    }
                    p { id: "studio-image-rules", class: "studio-muted", "最大 256 KiB，宽和高各不超过 2048 像素。" }
                    button { class: "studio-button is-primary", r#type: "submit", "上传图片" }
                }
                if let Some(path) = added {
                    p { role: "status", "图片已上传。复制下面一行到草稿正文，替换图片描述。" }
                    p { class: "studio-media-reference", code { "![图片描述]({path})" } }
                    a { class: "studio-button", href: "{path}", "查看图片" }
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
        return problem(400, "请选择一张 PNG 图片。");
    };
    if file.size() > MAX_FILE {
        return too_large();
    }
    let bytes = file.bytes().await?;
    if file.type_() != PNG || !png(&bytes) {
        return problem(415, "仅接受符合尺寸限制的 PNG 图片。");
    }
    if studio.data.session(token_hash).await?.is_none() {
        return unauthorized(false);
    }
    let id = random_hex::<16>()?;
    studio.data.put_image(&id, bytes).await?;
    redirect(&format!("{PAGE}?added={id}.png"))
}

pub(super) async fn download(studio: &Studio, id: &str, head: bool) -> Result<Response> {
    let Some(object) = studio.data.image(id).await? else {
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
    headers.set("content-type", PNG)?;
    headers.set("content-length", &object.size().to_string())?;
    headers.set("content-disposition", "inline; filename=\"studio.png\"")?;
    Ok(response)
}

fn too_large() -> Result<Response> {
    problem(413, "图片超过 256 KiB，请缩小后重试。")
}

fn png(bytes: &[u8]) -> bool {
    let Some(mut chunks) = bytes.strip_prefix(b"\x89PNG\r\n\x1a\n") else {
        return false;
    };
    let Some(header) = chunks.get(..21) else {
        return false;
    };
    if &header[..8] != b"\0\0\0\x0dIHDR"
        || !(1..=2048).contains(&number(&header[8..12]))
        || !(1..=2048).contains(&number(&header[12..16]))
    {
        return false;
    }
    let mut data = false;
    // Check the container and dimensions without decompressing pixels on the Worker.
    for _ in 0..128 {
        let Some(prefix) = chunks.get(..8) else {
            return false;
        };
        let len = number(&prefix[..4]) as usize;
        if len > MAX_FILE || len + 12 > chunks.len() {
            return false;
        }
        if &prefix[4..] == b"IEND" {
            return data && len == 0 && chunks == b"\0\0\0\0IEND\xaeB\x60\x82";
        }
        data |= &prefix[4..] == b"IDAT" && len > 0;
        chunks = &chunks[len + 12..];
    }
    false
}

fn number(bytes: &[u8]) -> u32 {
    u32::from_be_bytes(bytes.try_into().expect("four bytes checked"))
}
