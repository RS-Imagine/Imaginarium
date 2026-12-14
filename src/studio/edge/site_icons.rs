use serde::Deserialize;
use worker::{
    FormEntry, Headers, Method, Request, RequestInit, Response, Result, js_sys::Uint8Array,
};

use crate::site_icon::{MAX_ASSET, MAX_UPLOAD, SIZES, variants};

use super::{
    FormRejection, Studio, accepts_csrf, asset, invalid_form, missing, problem, random_hex,
    read_body, read_form,
    repository::{Grant, invalid_object},
    site, unauthorized,
};

pub(super) const UPLOAD: &str = "/studio/settings/icon";
pub(super) const RESET: &str = "/studio/settings/icon/reset";
pub(super) const PREVIEW: &str = "/studio/settings/icon/preview.png";
pub(super) const PREFIX: &str = "/site-icon/";
pub(super) const MANIFEST: &str = "/site-icon/manifest.webmanifest";
const PNG: &str = "image/png";

fn key(id: &str, name: &str) -> String {
    format!("studio/v1/site/icons/{id}/{name}")
}

#[derive(Deserialize)]
struct Reset {
    csrf: String,
    revision: u64,
}

pub(super) async fn reset(
    studio: &Studio,
    grant: &Grant,
    token: &str,
    request: &mut Request,
) -> Result<Response> {
    let form: Reset = match read_form(request, 4096).await {
        Ok(form) => form,
        Err(rejection) => return rejection.response(),
    };
    if !accepts_csrf(grant, &form.csrf) {
        return invalid_form();
    }
    site::change_icon(studio, grant, token, form.revision, None).await
}

pub(super) async fn upload(
    studio: &Studio,
    grant: &Grant,
    token: &str,
    request: &mut Request,
) -> Result<Response> {
    let Some(tag) = request
        .headers()
        .get("content-type")?
        .filter(|tag| tag.len() < 512 && tag.split(';').next() == Some("multipart/form-data"))
    else {
        return problem(415, "请通过 Studio 的图标表单提交。");
    };
    let bytes = match read_body(request, MAX_UPLOAD + 4096).await {
        Ok(bytes) => bytes,
        Err(FormRejection::TooLarge) => return problem(413, "网站图标不能超过 256 KiB。"),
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
    let revisions = form.get_all("revision").unwrap_or_default();
    let [FormEntry::Field(revision)] = revisions.as_slice() else {
        return invalid_form();
    };
    let Ok(revision) = revision.parse::<u64>() else {
        return invalid_form();
    };
    if !site::icon_revision_matches(studio, revision).await? {
        return problem(409, "网站设置已变化，请回到网站设置核对后重试。");
    }
    let files = form.get_all("icon").unwrap_or_default();
    let [FormEntry::File(file)] = files.as_slice() else {
        return problem(400, "请选择一张 PNG 图片。");
    };
    if file.size() > MAX_UPLOAD {
        return problem(413, "网站图标不能超过 256 KiB。");
    }
    let original = file.bytes().await?;
    let Some(icons) = variants(&original) else {
        return problem(
            415,
            "请选择有效的静态 PNG：宽高各不超过 1024 像素，总像素不超过 262144。",
        );
    };
    if studio.data.session(token).await?.is_none() {
        return unauthorized(false);
    }

    // Files have an unguessable, immutable namespace. No public route accepts that
    // identifier; only the currently published settings can make their variants visible.
    let id = random_hex::<16>()?;
    studio
        .data
        .0
        .put(key(&id, "original.png"), original)
        .execute()
        .await?;
    for (size, png) in icons {
        studio
            .data
            .0
            .put(key(&id, &format!("{size}.png")), png)
            .execute()
            .await?;
    }
    site::change_icon(studio, grant, token, revision, Some(id)).await
}

pub(super) async fn preview(studio: &Studio, head: bool) -> Result<Response> {
    match site::draft_settings(studio).await?.icon_id {
        Some(id) => read_variant(studio, &id, 180, head).await,
        None => missing(),
    }
}

pub(super) async fn read(studio: &Studio, path: &str, head: bool) -> Result<Response> {
    let size = match path {
        MANIFEST => None,
        "/site-icon/32.png" => Some(32),
        "/site-icon/180.png" => Some(180),
        "/site-icon/192.png" => Some(192),
        "/site-icon/512.png" => Some(512),
        _ => return missing(),
    };
    let settings = site::published(studio).await?;
    let Some(id) = settings.icon_id else {
        return missing();
    };
    if let Some(size) = size {
        return read_variant(studio, &id, size, head).await;
    }
    let manifest = serde_json::json!({
        "name": settings.title,
        "start_url": "/",
        "scope": "/",
        "display": "standalone",
        "icons": [
            {"src": "/site-icon/192.png", "sizes": "192x192", "type": PNG},
            {"src": "/site-icon/512.png", "sizes": "512x512", "type": PNG}
        ]
    });
    if head {
        let mut response = Response::empty()?;
        response
            .headers_mut()
            .set("content-type", "application/manifest+json")?;
        Ok(response)
    } else {
        asset(
            super::repository::encode(&manifest)?,
            "application/manifest+json",
        )
    }
}

async fn read_variant(studio: &Studio, id: &str, size: u32, head: bool) -> Result<Response> {
    if !SIZES.contains(&size) {
        return missing();
    }
    let name = key(id, &format!("{size}.png"));
    let object = if head {
        studio.data.0.head(&name).await?
    } else {
        studio.data.0.get(&name).execute().await?
    };
    let Some(object) = object else {
        return missing();
    };
    if object.size() > MAX_ASSET as u64 {
        return Err(invalid_object());
    }
    let mut response = if head {
        Response::empty()?
    } else {
        Response::from_body(object.body().ok_or_else(invalid_object)?.response_body()?)?
    };
    response.headers_mut().set("content-type", PNG)?;
    response
        .headers_mut()
        .set("content-length", &object.size().to_string())?;
    Ok(response)
}
