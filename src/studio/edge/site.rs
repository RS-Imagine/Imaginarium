//! Save and publish are separate R2 compare-and-set operations.
use imaginarium_ui::{Glyph, OutlineIcon};
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};
use worker::{Request, Response, Result, Url};

use super::{
    Studio, accepts_csrf, authors, backup, invalid_form, read_form, redirect,
    repository::{Grant, absent, encode, invalid_object, matching},
    screen_at, site_icons, unauthorized,
};
use crate::{
    markdown,
    site::{ReadingFont, SiteSettings},
    studio::ui::{PublishAction, media_picker},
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
    let record = studio.data.record_at_most::<Version>(key, LIMIT).await?;
    if record
        .as_ref()
        .is_some_and(|(_, row)| row.revision == 0 || row.settings.validate().is_err())
    {
        return Err(invalid_object());
    }
    Ok(record)
}

pub(super) async fn gallery_settings(
    studio: &Studio,
    public: bool,
) -> Result<Option<(String, SiteSettings)>> {
    Ok(version(studio, if public { PUBLIC } else { PRIVATE })
        .await?
        .map(|(etag, row)| (etag, row.settings)))
}

pub(super) async fn published(studio: &Studio) -> Result<SiteSettings> {
    Ok(version(studio, PUBLIC)
        .await?
        .map(|(_, row)| row.settings)
        .unwrap_or_default())
}

pub(super) fn render_about(
    source: &str,
    base: &Url,
) -> std::result::Result<markdown::Markdown, &'static str> {
    markdown::render_public(source, &|link| super::media::private_link(base, link))
}

#[derive(Default)]
pub(super) struct Branding {
    pub(super) title: Option<String>,
    pub(super) icon: Option<String>,
}

impl Branding {
    pub(super) fn from_settings(
        draft: Option<&SiteSettings>,
        public: Option<&SiteSettings>,
    ) -> Self {
        Self {
            title: draft.or(public).map(|s| s.title.clone()),
            icon: public.and_then(|s| s.icon_id.clone()),
        }
    }
}

// In-place navigation keeps the existing shell. Only full Studio documents
// need a branding read; the settings screen already has the public revision.
pub(super) async fn published_brand(studio: &Studio) -> Branding {
    if studio.swap {
        return Branding::default();
    }
    Branding::from_settings(None, published(studio).await.ok().as_ref())
}

// The editor can preview the draft font and offer its default author. Only the
// public site supplies the shell icon; selecting no byline still posts no names.
pub(super) async fn preview_style(studio: &Studio) -> Result<(ReadingFont, Branding, String)> {
    let (settings, brand) = if studio.swap {
        (draft_settings(studio).await?, Branding::default())
    } else {
        let (draft, public) = futures_util::join!(version(studio, PRIVATE), published(studio));
        let draft = draft?.map(|(_, row)| row.settings);
        let brand = Branding::from_settings(draft.as_ref(), public.as_ref().ok());
        (
            match draft {
                Some(s) => s,
                None => public?,
            },
            brand,
        )
    };
    Ok((settings.reading_font, brand, settings.default_author))
}

pub(super) async fn page(studio: &Studio, grant: &Grant, url: &Url) -> Result<Response> {
    let (open, notice) = if url.path() == authors::PAGE {
        let saved = url.query_pairs().find(|(key, _)| key == "saved");
        (
            "byline",
            match saved.as_ref().map(|(_, value)| value.as_ref()) {
                Some("added") => Some("作者已添加。"),
                Some("removed") => Some("作者已移出名单。已有署名和头像已保留。"),
                Some("exists") => Some("作者已在名单中，原头像未改变。"),
                Some("1") => Some("头像设置已保存。"),
                _ => None,
            },
        )
    } else {
        let flag = url.query_pairs().find(|(k, _)| k == "status");
        match flag.as_ref().map(|(_, value)| value.as_ref()) {
            Some("backup") => ("backup", None),
            Some("saved") => ("", Some("网站信息已保存为草稿，公开站点未改变。")),
            Some("icon") => ("appearance", Some("图标已保存到草稿，发布后读者可见。")),
            Some("icon-unchanged") => ("appearance", Some("图标与草稿一致，无需更改。")),
            Some("icon-reset") => (
                "appearance",
                Some("图标已从草稿移除，发布后公开图标才会消失。"),
            ),
            _ => ("", None),
        }
    };
    show(studio, grant, 200, notice, None, open).await
}

fn heading(icon: Glyph, label: &str) -> Element {
    rsx! {
        summary {
            OutlineIcon { icon }
            strong { "{label}" }
        }
    }
}

async fn show(
    studio: &Studio,
    grant: &Grant,
    status: u16,
    notice: Option<&str>,
    entered: Option<Version>,
    open: &str,
) -> Result<Response> {
    // Fetch profile metadata with the site and byline indexes. Only the
    // legacy profile lookup needs their resolved names.
    let (versions, known, profiles) = futures_util::join!(
        async { futures_util::try_join!(version(studio, PUBLIC), version(studio, PRIVATE)) },
        authors::known_bylines(studio),
        authors::profiles(studio, None)
    );
    let (published, draft) = versions?;
    let published = published.map(|(_, v)| v);
    let draft = draft.map(|(_, v)| v);
    let public_revision = published.as_ref().map_or(0, |row| row.revision);
    let brand = Branding::from_settings(
        draft.as_ref().map(|row| &row.settings),
        published.as_ref().map(|row| &row.settings),
    );
    let public_author = published
        .as_ref()
        .map(|v| v.settings.default_author.clone())
        .unwrap_or_default();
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
    let (manager, backup) = futures_util::join!(
        authors::manager(
            studio,
            grant,
            known,
            profiles,
            &site.default_author,
            &public_author
        ),
        backup::controls(studio, grant, open == "backup")
    );
    let can_publish = revision > public_revision && status == 200;
    screen_at(
        studio,
        status,
        grant,
        None,
        "网站设置",
        rsx! {
            section { class: "studio-settings", aria_labelledby: "site-identity",
                h1 { id: "site-identity", "网站设置" }
                if let Some(notice) = notice {
                    p { class: "studio-setting-notice", "data-saved-group": "{open}",
                        role: if status == 200 { "status" } else { "alert" }, "{notice}"
                    }
                }
                // The eight text and font controls share a single versioned draft.
                // Separate forms for icons, avatars and backup never nest inside it.
                div { class: "panel glass-surface glass-reading studio-setting-list",
                    details { id: "site-basic", open: open == "basic",
                        {heading(Glyph::Home, "基本信息")}
                        div { class: "studio-setting-fields",
                            div { class: "studio-field studio-setting-row",
                                label { r#for: "site-title", "网站标题" }
                                input { id: "site-title", form: "site-form", name: "title", required: true, maxlength: "120", value: "{site.title}" }
                            }
                            div { class: "studio-setting-pair", role: "group", aria_label: "首页文案",
                                div { class: "studio-field",
                                    label { r#for: "site-headline", "首页大标题" }
                                    input { id: "site-headline", form: "site-form", name: "headline", maxlength: "160", value: "{site.headline}" }
                                }
                                div { class: "studio-field",
                                    label { r#for: "site-subtitle", "首页副标题" }
                                    input { id: "site-subtitle", form: "site-form", name: "subtitle", maxlength: "240", value: "{site.subtitle}" }
                                }
                            }
                            div { class: "studio-setting-pair", role: "group", aria_label: "网站描述与页脚",
                                div { class: "studio-field",
                                    label { r#for: "site-description", "网站描述" }
                                    input { id: "site-description", form: "site-form", name: "description", maxlength: "400", value: "{site.description}" }
                                }
                                div { class: "studio-field",
                                    label { r#for: "site-footer", "页脚文字" }
                                    input { id: "site-footer", form: "site-form", name: "footer", maxlength: "240", value: "{site.footer}" }
                                }
                            }
                        }
                    }
                    details { id: "site-appearance", open: open == "appearance",
                        {heading(Glyph::Image, "外观与图标")}
                        div { class: "studio-setting-fields",
                            div { class: "studio-field studio-setting-row",
                                label { r#for: "reading-font", "阅读字体" }
                                select { id: "reading-font", form: "site-form", name: "reading_font", aria_describedby: "reading-font-help",
                                    option { value: ReadingFont::Serif.key(), selected: site.reading_font == ReadingFont::Serif, "经典衬线（默认）" }
                                    option { value: ReadingFont::Sans.key(), selected: site.reading_font == ReadingFont::Sans, "简洁无衬线" }
                                }
                                small { id: "reading-font-help", class: "studio-muted",
                                    "用于前台标题和正文。"
                                }
                            }
                            div { class: "studio-icon-setting", role: "group", aria_labelledby: "site-icon-title",
                                div { class: "studio-icon-current",
                                    h3 { id: "site-icon-title", "网站图标" }
                                    if site.icon_id.is_some() {
                                        img { src: site_icons::PREVIEW, alt: "当前网站图标草稿", width: "56", height: "56" }
                                    } else {
                                        span { role: "img", aria_label: "暂未设置网站图标",
                                            OutlineIcon { icon: Glyph::Image }
                                        }
                                    }
                                }
                                div { class: "studio-icon-actions",
                                    form { id: "site-icon-form", method: "post", action: site_icons::UPLOAD, enctype: "multipart/form-data",
                                        input { r#type: "hidden", name: "csrf", value: "{grant.csrf}" }
                                        input { r#type: "hidden", name: "revision", value: "{revision}" }
                                        input { id: "site-icon-source", r#type: "hidden", name: "source", value: "" }
                                        {super::media::file_choice("site-icon-upload", "icon", crate::image_format::ICON_ACCEPT, "选择本地图片", "site-icon-rules site-icon-status")}
                                        button { id: "site-icon-gallery", class: "studio-button", r#type: "button", aria_haspopup: "dialog", "从图库选择" }
                                        imaginarium_ui::ActionButton { class: "studio-button", submit: true, primary: true, "保存图标草稿" }
                                    }
                                    if site.icon_id.is_some() {
                                        form { method: "post", action: site_icons::RESET,
                                            input { r#type: "hidden", name: "csrf", value: "{grant.csrf}" }
                                            input { r#type: "hidden", name: "revision", value: "{revision}" }
                                            imaginarium_ui::ActionButton { class: "studio-button", submit: true, "移除图标" }
                                        }
                                    }
                                    small { id: "site-icon-status", class: "studio-muted", role: "status" }
                                    small { id: "site-icon-rules", class: "studio-muted", "原图 ≤ 50 KiB · 居中裁切" }
                                }
                            }
                        }
                    }
                    details { id: "site-about-page",
                        {heading(Glyph::Read, "关于页面")}
                        div { class: "studio-setting-fields",
                            div { class: "studio-field",
                                label { r#for: "site-about", "正文（Markdown）" }
                                textarea { id: "site-about", form: "site-form", name: "about", rows: "8", maxlength: "6144", "{site.about}" }
                            }
                        }
                    }
                    details { id: "site-byline", open: open == "byline",
                        {heading(Glyph::About, "作者与署名")}
                        div { class: "studio-setting-fields",
                            div { class: "studio-field studio-setting-row",
                                label { r#for: "site-default-author", "默认作者" }
                                input { id: "site-default-author", form: "site-form", name: "default_author", maxlength: "80", aria_describedby: "site-author-help", value: "{site.default_author}" }
                                small { id: "site-author-help", class: "studio-muted", "文章或短记未署名时使用。" }
                            }
                            {manager}
                        }
                    }
                    details { id: "site-backup", open: open == "backup",
                        {heading(Glyph::Article, "备份与安全")}
                        div { class: "studio-setting-fields",
                            p { "ZIP 含草稿和私有原图，未加密。请暂停编辑并妥善保管。" }
                            {backup}
                        }
                    }
                }
                div { class: "studio-setting-actions", role: "group", aria_label: "网站设置操作",
                    p { class: "studio-setting-state studio-muted",
                        span {
                            if status != 200 { "请核对后保存" }
                            else if can_publish { "草稿待发布" }
                            else if revision > 0 && revision == public_revision { "已发布" }
                            else { "未发布" }
                        }
                        span { "修改未保存" }
                    }
                    form { id: "site-form", method: "post", action: PAGE, novalidate: true,
                        input { r#type: "hidden", name: "csrf", value: "{grant.csrf}" }
                        input { r#type: "hidden", name: "revision", value: "{revision}" }
                        button {
                            class: if can_publish { "studio-button" } else { "studio-button is-primary" },
                            r#type: "submit", "保存草稿"
                        }
                    }
                    if can_publish {
                        form { method: "post", action: "/studio/settings/publish",
                            input { r#type: "hidden", name: "csrf", value: "{grant.csrf}" }
                            input { r#type: "hidden", name: "revision", value: "{revision}" }
                            input { r#type: "hidden", name: "public_revision", value: "{public_revision}" }
                            PublishAction { label: "发布网站信息" }
                        }
                    }
                }
                {media_picker()}
            }
        },
        brand,
    )
}

async fn persist(
    studio: &Studio,
    token: &str,
    key: &str,
    v: &Version,
    condition: worker::Conditional,
    source: Option<&str>,
) -> Result<super::media_usage::Commit> {
    use super::media_usage;
    let mut refs = media_usage::images(&v.settings.about)?;
    if let Some(id) = &v.settings.icon_id
        && let Some(source) = media_usage::icon_source(&studio.data, id).await?
    {
        refs.add(source);
    }
    let put = studio
        .data
        .0
        .put(key.to_owned(), encode(v)?)
        .only_if(condition)
        .execute();
    let current = async {
        match source {
            Some(etag) => Ok(studio
                .data
                .0
                .head(PRIVATE)
                .await?
                .is_some_and(|head| head.etag() == etag)),
            None => Ok(true),
        }
    };
    studio.data.commit_media(&refs, token, current, put).await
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
            "basic",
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
            "",
        )
        .await;
    }
    let condition = current.map_or_else(absent, |(etag, _)| matching(etag));
    let revision = form.revision.checked_add(1).ok_or_else(invalid_object)?;
    use super::media_usage::Commit;
    let result = persist(
        studio,
        token,
        PRIVATE,
        &Version { revision, settings },
        condition,
        None,
    )
    .await?;
    match result {
        Commit::Saved => (),
        Commit::Revoked => return unauthorized(false),
        Commit::Image(reason) => return super::problem(422, reason),
        Commit::Conflict => {
            return show(
                studio,
                grant,
                409,
                Some("草稿已变化，请核对后重试。"),
                None,
                "",
            )
            .await;
        }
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
            "",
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
        return redirect("/studio/settings?status=icon-unchanged");
    }
    let status = if icon_id.is_some() {
        "icon"
    } else {
        "icon-reset"
    };
    settings.icon_id = icon_id;
    settings.validate().map_err(|_| invalid_object())?;
    let revision = expected.checked_add(1).ok_or_else(invalid_object)?;
    use super::media_usage::Commit;
    let result = persist(
        studio,
        token,
        PRIVATE,
        &Version { revision, settings },
        condition,
        None,
    )
    .await?;
    match result {
        Commit::Saved => (),
        Commit::Revoked => return unauthorized(false),
        Commit::Image(reason) => return super::problem(422, reason),
        Commit::Conflict => {
            return show(
                studio,
                grant,
                409,
                Some("网站设置已变化，请核对后重试。"),
                None,
                "",
            )
            .await;
        }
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
        return show(studio, grant, 409, Some("没有待发布的网站信息。"), None, "").await;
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
            "",
        )
        .await;
    }
    let base = Url::parse(&studio.origin).map_err(|_| invalid_object())?;
    if let Err(message) = render_about(&draft.settings.about, &base) {
        return show(studio, grant, 422, Some(message), None, "").await;
    }
    let condition = current.map_or_else(absent, |(etag, _)| matching(etag));
    use super::media_usage::Commit;
    let result = persist(studio, token, PUBLIC, &draft, condition, Some(&draft_etag)).await?;
    match result {
        Commit::Saved => (),
        Commit::Revoked => return unauthorized(false),
        Commit::Image(reason) => return super::problem(422, reason),
        Commit::Conflict => {
            return show(
                studio,
                grant,
                409,
                Some("网站设置已变化，请核对后重试。"),
                None,
                "",
            )
            .await;
        }
    }
    // Native form submissions retain PRG; the GET describes the actual
    // public state, never a success message supplied by its query string.
    if !studio.swap {
        return redirect(PAGE);
    }
    let mut response = show(studio, grant, 200, None, None, "").await?;
    // Only this successful CAS can issue a receipt, and only while readers
    // still see the exact revision and settings submitted for publication.
    if response.status_code() == 200
        && let Some((_, live)) = version(studio, PUBLIC).await?
        && live.revision == draft.revision
        && live.settings == draft.settings
    {
        response.headers_mut().set(
            "X-Imaginarium-Published",
            &format!("settings:{}:{previous}", draft.revision),
        )?;
    }
    Ok(response)
}
