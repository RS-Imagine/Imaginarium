use dioxus::prelude::*;
use serde::{Deserialize, Serialize};
use worker::{Request, Response, Result, Url};

use super::{
    Studio, accepts_csrf, invalid_form, media, missing, problem, read_form, redirect,
    repository::{Grant, absent, encode, matching},
    screen_at, unauthorized,
};
use crate::studio::{model::Kind, private_image_id, routes};

pub(super) const PAGE: &str = "/studio/authors";

#[derive(Serialize, Deserialize)]
struct Avatar {
    image: Option<String>,
}

#[derive(Deserialize)]
struct AvatarForm {
    csrf: String,
    name: String,
    image_url: String,
}

pub(super) fn id(name: &str) -> String {
    blake3::hash(name.as_bytes()).to_hex()[..32].to_owned()
}

fn key(id: &str) -> String {
    format!("studio/v1/author-avatar/{id}.json")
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

pub(super) fn links<'a>(
    kind: Kind,
    post: &str,
    names: impl IntoIterator<Item = &'a str>,
) -> Element {
    let rows = names
        .into_iter()
        .map(|name| {
            let id = id(name);
            let list = list_url(kind, &id, 1);
            let avatar = format!("{}author-avatar/{id}", routes::detail_path(kind, post));
            (name.to_owned(), list, avatar)
        })
        .collect::<Vec<_>>();
    rsx! {
        if !rows.is_empty() {
            div { class: "published-authors byline",
                for (name, list, image) in rows {
                    a { class: "author-chip tap-link", href: "{list}",
                        img { class: "published-author-avatar", src: "{image}", alt: "", width: "20", height: "20", loading: "lazy" }
                        span { "{name}" }
                    }
                }
            }
        }
    }
}

pub(super) fn page(grant: &Grant, url: &Url) -> Result<Response> {
    let saved = url
        .query_pairs()
        .any(|(key, value)| key == "saved" && value == "1");
    screen_at(
        200,
        grant,
        None,
        "作者头像",
        rsx! {
            header { class: "studio-page-heading", h1 { "作者头像" } }
            section { class: "panel glass-surface studio-editor glass-reading", aria_label: "设置作者头像",
                if saved { p { role: "status", "头像设置已保存。" } }
                form { class: "studio-login-form", action: PAGE, method: "post",
                    input { r#type: "hidden", name: "csrf", value: "{grant.csrf}" }
                    div { class: "studio-field",
                        label { r#for: "author-name", "署名姓名" }
                        input { id: "author-name", name: "name", required: true, maxlength: "80" }
                    }
                    div { class: "studio-field",
                        label { r#for: "author-image", "私有 PNG 图片地址（可留空恢复首字）" }
                        input { id: "author-image", name: "image_url", maxlength: "80", placeholder: "/studio/media/….png" }
                    }
                    p { class: "studio-muted", "先上传 PNG，然后粘贴 /studio/media/ 开头的图片路径。作者姓名要和稿件署名一致。只有出现在已发布稿件中的作者头像才可公开读取。" }
                    div { class: "studio-actions",
                        button { class: "studio-button is-primary", r#type: "submit", "保存头像设置" }
                        a { class: "studio-button", href: media::PAGE, "上传私有图片" }
                    }
                }
            }
        },
    )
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
    if name.is_empty() || name.encode_utf16().count() > 80 || name.chars().any(char::is_control) {
        return problem(422, "请输入一位作者，姓名最多 80 个字符。");
    }
    let image = form.image_url.trim();
    let image = if image.is_empty() {
        None
    } else {
        let Some(id) = private_image_id(image) else {
            return problem(422, "头像必须使用本 Studio 已上传的 PNG 图片路径。");
        };
        if studio.data.image(id).await?.is_none() {
            return problem(422, "未找到该私有图片，请先上传。");
        }
        Some(id.to_owned())
    };
    let path = key(&id(name));
    let condition = studio
        .data
        .0
        .head(&path)
        .await?
        .map_or_else(absent, |head| matching(head.etag()));
    if studio.data.session(token_hash).await?.is_none() {
        return unauthorized(false);
    }
    if studio
        .data
        .0
        .put(&path, encode(&Avatar { image })?)
        .only_if(condition)
        .execute()
        .await?
        .is_none()
    {
        return problem(409, "头像设置已变化，请重新提交。");
    }
    redirect(&format!("{PAGE}?saved=1"))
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
    if let Some((_, Avatar { image: Some(image) })) =
        studio.data.record::<Avatar>(&key(author)).await?
        && crate::studio::model::valid_id(&image)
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
    Ok(response)
}
