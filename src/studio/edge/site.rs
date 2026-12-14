//! Save and publish are separate R2 compare-and-set operations.
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};
use worker::{Request, Response, Result, Url};

use super::{
    Studio, accepts_csrf, backup, invalid_form, read_form, redirect,
    repository::{Grant, Repository, absent, encode, invalid_object, matching},
    screen_at, site_icons, unauthorized,
};
use crate::{
    markdown,
    studio::site::{ReadingFont, SiteSettings},
};

pub(super) const PAGE: &str = "/studio/settings";
const PRIVATE: &str = "studio/v1/site/draft.json";
const PUBLIC: &str = "studio/v1/site/current.json";
const LIMIT: u64 = 32 * 1024;

#[derive(Clone, Default, Deserialize, Serialize)]
struct Version {
    revision: u64,
    settings: SiteSettings,
}

#[derive(Deserialize)]
struct SaveForm {
    csrf: String,
    revision: u64,
    title: String,
    headline: String,
    subtitle: String,
    default_author: String,
    description: String,
    footer: String,
    about: String,
    reading_font: ReadingFont,
}

#[derive(Deserialize)]
struct PublishForm {
    csrf: String,
    revision: u64,
    public_revision: u64,
}

async fn version(studio: &Studio, key: &str) -> Result<Option<(String, Version)>> {
    read_version(&studio.data, key).await
}

async fn read_version(data: &Repository, key: &str) -> Result<Option<(String, Version)>> {
    let record = data.record_at_most::<Version>(key, LIMIT).await?;
    if record
        .as_ref()
        .is_some_and(|(_, row)| row.revision == 0 || row.settings.validate().is_err())
    {
        return Err(invalid_object());
    }
    Ok(record)
}

pub(super) async fn published(studio: &Studio) -> Result<SiteSettings> {
    Ok(published_override(&studio.data).await?.unwrap_or_default())
}

/// No native settings record is different from an operator explicitly
/// publishing the defaults. A legacy-backed reader can inherit its verified
/// old settings in the former case without following a private native draft.
pub(super) async fn published_override(data: &Repository) -> Result<Option<SiteSettings>> {
    Ok(read_version(data, PUBLIC)
        .await?
        .map(|(_, row)| row.settings))
}

/// Shared by the explicit publish action and the combined reader. These
/// documents never receive an image or raw HTML authorization callback.
pub(super) fn render_about(
    source: &str,
    base: &Url,
) -> std::result::Result<markdown::Markdown, &'static str> {
    markdown::render_public(source, &|link| {
        base.join(link).is_ok_and(|target| {
            target.origin() == base.origin() && crate::studio::routes::studio(target.path())
        })
    })
}

// The Studio preview follows the last saved settings, not an unsubmitted
// selection in another tab. The public reader never consults PRIVATE.
pub(super) async fn preview_font(studio: &Studio) -> Result<ReadingFont> {
    match version(studio, PRIVATE).await? {
        Some((_, draft)) => Ok(draft.settings.reading_font),
        None => Ok(published(studio).await?.reading_font),
    }
}

pub(super) async fn page(studio: &Studio, grant: &Grant, url: &Url) -> Result<Response> {
    let flag = url.query_pairs().find(|(k, _)| k == "status");
    let notice = match flag.as_ref().map(|(_, value)| value.as_ref()) {
        Some("saved") => Some("网站信息已保存为草稿，公开站点未改变。"),
        Some("published") => Some("网站信息已发布。"),
        Some("icon") => Some("图标已保存到草稿，发布后读者可见。"),
        Some("icon-reset") => Some("图标已从草稿移除，发布后公开图标才会消失。"),
        _ => None,
    };
    show(studio, grant, 200, notice, None).await
}

async fn show(
    studio: &Studio,
    grant: &Grant,
    status: u16,
    notice: Option<&str>,
    entered: Option<Version>,
) -> Result<Response> {
    let published = version(studio, PUBLIC).await?.map(|(_, v)| v);
    let draft = version(studio, PRIVATE).await?.map(|(_, v)| v);
    let public_revision = published.as_ref().map_or(0, |row| row.revision);
    let current = draft.or(published).unwrap_or_default();
    let revision = current.revision;
    // Never put the latest revision token on stale inputs after a validation error.
    let (status, notice, site) = match entered {
        Some(row) if row.revision != revision => (
            409,
            Some("另一页面保存了更新。当前显示最新已保存的信息，请核对后再修改。"),
            current.settings,
        ),
        Some(row) => (status, notice, row.settings),
        None => (status, notice, current.settings),
    };
    screen_at(
        status,
        grant,
        None,
        "网站设置",
        rsx! {
            header { class: "studio-page-heading", h1 { "网站设置" } }
            section { class: "panel glass-surface studio-editor glass-reading", aria_labelledby: "site-identity",
                h2 { id: "site-identity", "网站信息" }
                p { class: "studio-muted", "保存只更新私有草稿。确认后发布，读者才能看到改动。" }
                if let Some(notice) = notice {
                    p { role: if status == 200 { "status" } else { "alert" }, "{notice}" }
                }
                form { class: "studio-login-form", method: "post", action: PAGE,
                    input { r#type: "hidden", name: "csrf", value: "{grant.csrf}" }
                    input { r#type: "hidden", name: "revision", value: "{revision}" }
                    div { class: "studio-field",
                        label { r#for: "site-title", "网站标题" }
                        input { id: "site-title", name: "title", required: true, maxlength: "120", value: "{site.title}" }
                    }
                    div { class: "studio-field",
                        label { r#for: "site-headline", "首页大标题" }
                        input { id: "site-headline", name: "headline", maxlength: "160", value: "{site.headline}" }
                    }
                    div { class: "studio-field",
                        label { r#for: "site-subtitle", "首页副标题" }
                        input { id: "site-subtitle", name: "subtitle", maxlength: "240", value: "{site.subtitle}" }
                    }
                    div { class: "studio-field",
                        label { r#for: "site-default-author", "默认作者" }
                        input { id: "site-default-author", name: "default_author", maxlength: "80", value: "{site.default_author}" }
                        small { class: "studio-muted", "没有单独署名的公开稿件使用此名称。它不是登录账号。" }
                    }
                    div { class: "studio-field",
                        label { r#for: "site-description", "网站描述" }
                        input { id: "site-description", name: "description", maxlength: "400", value: "{site.description}" }
                    }
                    div { class: "studio-field",
                        label { r#for: "site-footer", "页脚文字" }
                        input { id: "site-footer", name: "footer", maxlength: "240", value: "{site.footer}" }
                    }
                    div { class: "studio-field",
                        label { r#for: "reading-font", "阅读字体" }
                        select { id: "reading-font", name: "reading_font", aria_describedby: "reading-font-help",
                            option { value: ReadingFont::Serif.key(), selected: site.reading_font == ReadingFont::Serif, "经典衬线（默认）" }
                            option { value: ReadingFont::Sans.key(), selected: site.reading_font == ReadingFont::Sans, "简洁无衬线" }
                        }
                        small { id: "reading-font-help", class: "studio-muted",
                            "保存后在稿件预览中生效。发布后更新前台标题与正文，导航和后台界面不变。"
                        }
                    }
                    div { class: "studio-field",
                        label { r#for: "site-about", "关于页面（Markdown）" }
                        textarea { id: "site-about", name: "about", rows: "8", maxlength: "6144", "{site.about}" }
                    }
                    button { class: "studio-button is-primary", r#type: "submit", "保存网站信息" }
                }
                h3 { "网站图标" }
                if site.icon_id.is_some() {
                    img { src: site_icons::PREVIEW, alt: "当前网站图标草稿", width: "56", height: "56" }
                    form { method: "post", action: site_icons::RESET,
                        input { r#type: "hidden", name: "csrf", value: "{grant.csrf}" }
                        input { r#type: "hidden", name: "revision", value: "{revision}" }
                        button { class: "studio-button", r#type: "submit", "移除图标" }
                    }
                }
                form { class: "studio-login-form", method: "post", action: site_icons::UPLOAD, enctype: "multipart/form-data",
                    input { r#type: "hidden", name: "csrf", value: "{grant.csrf}" }
                    input { r#type: "hidden", name: "revision", value: "{revision}" }
                    div { class: "studio-field",
                        label { r#for: "site-icon-upload", "选择网站图标" }
                        input { id: "site-icon-upload", name: "icon", r#type: "file", accept: "image/png", required: true, aria_describedby: "site-icon-rules" }
                        small { id: "site-icon-rules", class: "studio-muted", "静态 PNG，最大 256 KiB，宽高各不超过 1024 像素，总像素不超过 262144。自动居中裁切，不修改原图。" }
                    }
                    button { class: "studio-button", r#type: "submit", "保存图标草稿" }
                }
                if revision > public_revision && status == 200 {
                    form { method: "post", action: "/studio/settings/publish",
                        input { r#type: "hidden", name: "csrf", value: "{grant.csrf}" }
                        input { r#type: "hidden", name: "revision", value: "{revision}" }
                        input { r#type: "hidden", name: "public_revision", value: "{public_revision}" }
                        button { class: "studio-button", r#type: "submit", "发布网站信息" }
                    }
                }
                if revision > 0 && revision == public_revision {
                    p { class: "studio-muted", "已发布最新保存的版本。" }
                }
            }
            section { class: "panel glass-surface studio-editor glass-frosted", aria_labelledby: "backup-heading",
                h2 { id: "backup-heading", "私有备份" }
                p { class: "studio-muted", "下载现有稿件、公开版本、网站设置和图片的 ZIP；不包含账号、密码或登录会话。" }
                p { class: "studio-muted", "备份包含未发布内容，请私下保管。每次上限为 8 MiB 或 192 个记录，超过上限不会生成缺项的备份。" }
                form { method: "post", action: backup::EXPORT,
                    input { r#type: "hidden", name: "csrf", value: "{grant.csrf}" }
                    button { class: "studio-button", r#type: "submit", "下载私有备份 ZIP" }
                }
                form { class: "studio-login-form", method: "post", action: super::restore_preview::PAGE, enctype: "multipart/form-data",
                    input { r#type: "hidden", name: "csrf", value: "{grant.csrf}" }
                    div { class: "studio-field",
                        label { r#for: "studio-backup-preview-file", "选择原生备份 ZIP" }
                        input { id: "studio-backup-preview-file", name: "archive", r#type: "file", accept: ".zip,application/zip", required: true }
                    }
                    p { class: "studio-muted", "预演检查文件完整性和当前库冲突，不上传到长期存储、也不写入现有数据。" }
                    button { class: "studio-button", r#type: "submit", "只读预演" }
                }
            }
            section { class: "panel glass-surface studio-editor glass-frosted", aria_labelledby: "cloudink-source-heading",
                h2 { id: "cloudink-source-heading", "CloudInk 旧桶" }
                p { class: "studio-muted", "直接检查绑定的 CloudInk R2 来源，不需要 ZIP。不会导入或写入旧桶。" }
                a { class: "studio-button", href: super::cloudink_source::PAGE, "检查 CloudInk 旧桶" }
                a { class: "studio-button", href: super::cloudink_reader::PAGE, "试阅 CloudInk 已发布内容" }
            }
        },
    )
}

pub(super) async fn save(
    studio: &Studio,
    grant: &Grant,
    token: &str,
    request: &mut Request,
) -> Result<Response> {
    let form: SaveForm = match read_form(request, LIMIT as usize).await {
        Ok(form) => form,
        Err(rejection) => return rejection.response(),
    };
    if !accepts_csrf(grant, &form.csrf) {
        return invalid_form();
    }
    let current = version(studio, PRIVATE).await?;
    let previous_public = if current.is_none() {
        version(studio, PUBLIC).await?
    } else {
        None
    };
    let icon = current
        .as_ref()
        .or(previous_public.as_ref())
        .and_then(|(_, row)| row.settings.icon_id.clone());
    let mut settings = SiteSettings {
        title: form.title,
        headline: form.headline,
        subtitle: form.subtitle,
        default_author: form.default_author,
        description: form.description,
        footer: form.footer,
        about: form.about,
        icon_id: icon,
        reading_font: form.reading_font,
    };
    settings.normalize();
    if let Err(message) = settings.validate() {
        return show(
            studio,
            grant,
            422,
            Some(message),
            Some(Version {
                revision: form.revision,
                settings,
            }),
        )
        .await;
    }
    let baseline = current
        .as_ref()
        .or(previous_public.as_ref())
        .map_or(0, |(_, row)| row.revision);
    if baseline != form.revision {
        return show(
            studio,
            grant,
            409,
            Some("另一页面保存了更新。当前显示最新已保存的信息，请核对后再修改。"),
            None,
        )
        .await;
    }
    let condition = current.map_or_else(absent, |(etag, _)| matching(etag));
    let revision = form.revision.checked_add(1).ok_or_else(invalid_object)?;
    if studio.data.session(token).await?.is_none() {
        return unauthorized(false);
    }
    if studio
        .data
        .0
        .put(PRIVATE, encode(&Version { revision, settings })?)
        .only_if(condition)
        .execute()
        .await?
        .is_none()
    {
        return show(studio, grant, 409, Some("草稿已变化，请核对后重试。"), None).await;
    }
    redirect("/studio/settings?status=saved")
}

pub(super) async fn draft_settings(studio: &Studio) -> Result<SiteSettings> {
    match version(studio, PRIVATE).await? {
        Some((_, v)) => Ok(v.settings),
        None => published(studio).await,
    }
}

pub(super) async fn icon_revision_matches(studio: &Studio, revision: u64) -> Result<bool> {
    let baseline = match version(studio, PRIVATE).await? {
        Some((_, row)) => row.revision,
        None => version(studio, PUBLIC)
            .await?
            .map_or(0, |(_, row)| row.revision),
    };
    Ok(baseline == revision)
}

pub(super) async fn change_icon(
    studio: &Studio,
    grant: &Grant,
    token: &str,
    expected: u64,
    icon_id: Option<String>,
) -> Result<Response> {
    let current = version(studio, PRIVATE).await?;
    let previous_public = if current.is_none() {
        version(studio, PUBLIC).await?
    } else {
        None
    };
    if current
        .as_ref()
        .or(previous_public.as_ref())
        .map_or(0, |(_, row)| row.revision)
        != expected
    {
        return show(
            studio,
            grant,
            409,
            Some("网站设置已变化，请核对后重试。"),
            None,
        )
        .await;
    }
    let (condition, mut settings) = match current {
        Some((etag, row)) => (matching(etag), row.settings),
        None => (
            absent(),
            previous_public.map_or_else(SiteSettings::default, |(_, row)| row.settings),
        ),
    };
    if settings.icon_id == icon_id {
        return redirect("/studio/settings");
    }
    let status = if icon_id.is_some() {
        "icon"
    } else {
        "icon-reset"
    };
    settings.icon_id = icon_id;
    settings.validate().map_err(|_| invalid_object())?;
    let revision = expected.checked_add(1).ok_or_else(invalid_object)?;
    if studio.data.session(token).await?.is_none() {
        return unauthorized(false);
    }
    if studio
        .data
        .0
        .put(PRIVATE, encode(&Version { revision, settings })?)
        .only_if(condition)
        .execute()
        .await?
        .is_none()
    {
        return show(
            studio,
            grant,
            409,
            Some("网站设置已变化，请核对后重试。"),
            None,
        )
        .await;
    }
    redirect(&format!("/studio/settings?status={status}"))
}

pub(super) async fn publish(
    studio: &Studio,
    grant: &Grant,
    token: &str,
    request: &mut Request,
) -> Result<Response> {
    let form: PublishForm = match read_form(request, 4096).await {
        Ok(form) => form,
        Err(rejection) => return rejection.response(),
    };
    if !accepts_csrf(grant, &form.csrf) {
        return invalid_form();
    }
    let Some((draft_etag, draft)) = version(studio, PRIVATE).await? else {
        return show(studio, grant, 409, Some("没有待发布的网站信息。"), None).await;
    };
    let current = version(studio, PUBLIC).await?;
    let previous = current.as_ref().map_or(0, |(_, row)| row.revision);
    if draft.revision != form.revision
        || previous != form.public_revision
        || draft.revision <= previous
    {
        return show(
            studio,
            grant,
            409,
            Some("网站设置已变化，请核对最新版本后再发布。"),
            None,
        )
        .await;
    }
    let base = Url::parse(&studio.origin).map_err(|_| invalid_object())?;
    if let Err(message) = render_about(&draft.settings.about, &base) {
        return show(studio, grant, 422, Some(message), None).await;
    }
    let condition = current.map_or_else(absent, |(etag, _)| matching(etag));
    if studio.data.session(token).await?.is_none() {
        return unauthorized(false);
    }
    if studio
        .data
        .0
        .head(PRIVATE)
        .await?
        .is_none_or(|head| head.etag() != draft_etag)
        || studio
            .data
            .0
            .put(PUBLIC, encode(&draft)?)
            .only_if(condition)
            .execute()
            .await?
            .is_none()
    {
        return show(
            studio,
            grant,
            409,
            Some("网站设置已变化，请核对后重试。"),
            None,
        )
        .await;
    }
    redirect("/studio/settings?status=published")
}
