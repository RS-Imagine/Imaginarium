//! Authenticated Studio publication management and publish/withdraw actions.
use super::super::{
    model::{Kind, ListContext, valid_id},
    routes::{detail_path, list_path, valid_slug},
    ui::{self, DraftHeading},
};
use super::{
    Studio, accepts_csrf, invalid_form, media, missing,
    publications::Transition,
    read_form, redirect,
    repository::{Grant, invalid_object},
    screen, site, unauthorized,
};
use dioxus::prelude::*;
use futures_util::try_join;
use serde::Deserialize;
use worker::{Request, Response, Result};
const CONFLICT: &str = "草稿或发布状态已更新。请核对当前版本，再选择发布或撤回。";

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Action {
    Publish,
    Withdraw,
}

#[derive(Deserialize)]
struct PublicationForm {
    csrf: String,
    generation: u64,
    revision: Option<u64>,
    action: Action,
    slug: Option<String>,
    quick: Option<bool>,
}

pub(super) async fn manage(
    studio: &Studio,
    grant: &Grant,
    context: &ListContext,
    id: &str,
    notice: Option<(u16, &'static str)>,
) -> Result<Response> {
    let kind = context.kind;
    if !valid_id(id) {
        return missing();
    }
    let (state, draft) = try_join!(
        studio.data.publication(kind, id),
        studio.data.draft_header(kind, id)
    )?;
    let revision = draft.as_ref().map(|draft| draft.revision);
    if revision.is_none() && state.generation == 0 {
        return missing();
    }
    let live = state.visible.as_ref().map(|record| record.revision);
    let status = match (live, state.generation) {
        (Some(revision), _) => format!("已发布版本 {revision}"),
        (None, 0) => "尚未发布".to_owned(),
        (None, _) => "已撤回".to_owned(),
    };
    let publish_label = match (live, state.generation) {
        (Some(_), _) => "发布新版",
        (None, 0) => "发布已保存版本",
        (None, _) => "重新发布",
    };
    let publish_revision = revision.filter(|revision| Some(*revision) != live);
    let title = draft
        .as_ref()
        .map_or(kind.label(), |draft| kind.display_title(&draft.title));
    let short_body = if kind == Kind::Short
        && let Some(header) = &draft
    {
        studio
            .data
            .markdown(kind, id, header)
            .await?
            .map(|source| crate::markdown::preview(&source, true).html)
    } else {
        None
    };
    let heading = if kind == Kind::Short {
        "短记发布"
    } else {
        "管理发布"
    };
    let (back_href, back_label) = if kind == Kind::Short {
        (context.list_url(), "返回短记")
    } else if revision.is_some() {
        (context.preview_url(id), "返回预览")
    } else {
        (context.list_url(), "返回列表")
    };
    let endpoint = context.publication_url(id);
    let legacy_endpoint = format!("{}/{id}/legacy-link", kind.draft_base());
    let canonical = detail_path(kind, state.slug.as_deref().unwrap_or(id));
    screen(
        studio,
        notice.map_or(200, |(code, _)| code),
        grant,
        kind,
        heading,
        rsx! {
            DraftHeading {
                title: heading.to_owned(),
                back_href,
                back_label,
                if live.is_some() {
                    form { method: "post", action: "{endpoint}",
                        input { r#type: "hidden", name: "csrf", value: "{grant.csrf}" }
                        input { r#type: "hidden", name: "generation", value: "{state.generation}" }
                        button { class: "studio-button", r#type: "submit", name: "action", value: "withdraw", "撤回发布" }
                    }
                }
                if let Some(revision) = publish_revision {
                    form { id: "publish-form", method: "post", action: "{endpoint}",
                        input { r#type: "hidden", name: "csrf", value: "{grant.csrf}" }
                        input { r#type: "hidden", name: "generation", value: "{state.generation}" }
                        input { r#type: "hidden", name: "revision", value: "{revision}" }
                        ui::PublishAction { label: publish_label.to_owned() }
                    }
                }
            }
            section { class: "panel glass-surface studio-preview-panel studio-publication-panel glass-lifted", aria_labelledby: "publication-title",
                header { class: "studio-preview-heading",
                    h2 { id: "publication-title", "{title}" }
                    p { class: "studio-muted",
                        id: (live.is_none() && state.generation > 0).then_some("studio-withdraw-confirmation"),
                        "{status}"
                    }
                }
                if let Some((_, message)) = notice {
                    p { class: "studio-save-error", role: "alert", "{message}" }
                }
                if let Some(revision) = revision {
                    p {
                        match live {
                            Some(published) if published == revision => rsx! { "当前草稿与公开版本一致。" },
                            Some(_) => rsx! { "草稿版本 {revision} 待发布。" },
                            None => rsx! { "当前保存的草稿为版本 {revision}。发布只公开此处的保存版本。" },
                        }
                    }
                }
                if kind == Kind::Short {
                    if let Some(body) = short_body {
                        div { class: "prose markdown-body", dangerous_inner_html: body }
                    }
                    if revision.is_some() {
                        a { class: "studio-button", href: context.edit_url(id), "编辑短记" }
                    }
                } else {
                    if state.generation == 0 {
                        div { class: "studio-field",
                            label { r#for: "publication-slug", "公开地址 · {list_path(kind)}" }
                            input { id: "publication-slug", form: "publish-form", name: "slug", required: true,
                                value: draft.as_ref().and_then(|d| d.slug.as_deref()).unwrap_or_default(),
                                maxlength: "64", placeholder: "rainy-day", autocomplete: "off", aria_describedby: "slug-help" }
                            p { id: "slug-help", class: "studio-muted", "用小写英文或数字，可用连字符分隔。撤回后地址仍保留。" }
                        }
                    } else {
                        p { "公开地址 " code { "{canonical}" } }
                        if let Some(slug) = draft.as_ref().and_then(|d| d.slug.as_deref())
                            && Some(slug) != state.slug.as_deref() {
                            p { "发布新版后改为 " code { "{list_path(kind)}{slug}/" } "。旧地址仍可访问。" }
                        }
                    }
                    div { class: "studio-actions",
                        if revision.is_some() {
                            a { class: "studio-button", href: context.edit_url(id), "继续编辑" }
                        }
                        a { class: "studio-button", href: context.list_url(), "返回文章列表" }
                        if live.is_some() {
                            a { class: "studio-button", href: "{canonical}", "查看公开版本" }
                        }
                    }
                    details {
                    summary { class: "studio-back", "登记旧链接" }
                    form { class: "studio-login-form", method: "post", action: "{legacy_endpoint}",
                        input { r#type: "hidden", name: "csrf", value: "{grant.csrf}" }
                        div { class: "studio-field",
                            label { r#for: "legacy-address", "旧链接的末段" }
                            input { id: "legacy-address", name: "alias", required: true, maxlength: "100", placeholder: "Old_Post_2024", aria_describedby: "legacy-address-help" }
                            small { id: "legacy-address-help", class: "studio-muted", "仅填旧链接最后一段，不填完整网址。保留原大小写；已属于其他稿件的地址不会被覆盖。" }
                        }
                        imaginarium_ui::ActionButton { class: "studio-button", submit: true, "登记旧链接" }
                    }
                    }
                }
            }
        },
        site::published_brand(studio).await,
    )
}

/// Only a just-committed POST can issue a receipt. Read through the same
/// snapshot and ETag checks as a reader; a concurrent withdrawal or newer
/// release must not make this action look successful.
pub(super) async fn acknowledge(
    studio: &Studio,
    kind: Kind,
    id: &str,
    revision: u64,
    prior: u64,
    mut response: Response,
) -> Result<Response> {
    let generation = prior.checked_add(1).ok_or_else(invalid_object)?;
    if response.status_code() == 200
        && let Some((_, snapshot)) = studio
            .data
            .published_at_generation(kind, id, Some(generation))
            .await?
        && snapshot.revision == revision
    {
        response.headers_mut().set(
            "X-Imaginarium-Published",
            &format!("{}/{id}:{revision}:{generation}", kind.segment()),
        )?;
    }
    Ok(response)
}

pub(super) async fn change(
    request: &mut Request,
    studio: &Studio,
    grant: &Grant,
    context: &ListContext,
    id: &str,
    token_hash: &str,
) -> Result<Response> {
    let kind = context.kind;
    if !valid_id(id) {
        return missing();
    }
    let form: PublicationForm = match read_form(request, 4096).await {
        Ok(form) => form,
        Err(error) => return error.response(),
    };
    if !accepts_csrf(grant, &form.csrf) {
        return invalid_form();
    }
    let draft = match form.action {
        Action::Withdraw => None,
        Action::Publish => {
            if kind == Kind::Article
                && form.generation == 0
                && !form.slug.as_deref().is_some_and(valid_slug)
            {
                return manage(
                    studio,
                    grant,
                    context,
                    id,
                    Some((
                        422,
                        "请填写有效的公开地址，不能使用保留字 calendar 或稿件 ID。",
                    )),
                )
                .await;
            }
            let Some(draft) = studio.data.get(kind, id).await? else {
                return missing();
            };
            if form.revision != Some(draft.revision) {
                return manage(studio, grant, context, id, Some((409, CONFLICT))).await;
            }
            if let Err(message) = draft.fields.validate_write(kind) {
                return manage(studio, grant, context, id, Some((422, message))).await;
            }
            let images = match media::validate_public_images(studio, &draft.fields.markdown)? {
                Ok(images) => images,
                Err(message) => {
                    return manage(studio, grant, context, id, Some((422, message))).await;
                }
            };
            Some((draft, images))
        }
    };
    let slug = if kind == Kind::Article && matches!(form.action, Action::Publish) {
        if form.generation == 0 {
            form.slug
        } else {
            draft
                .as_ref()
                .and_then(|(draft, _)| draft.fields.slug.clone())
        }
    } else {
        None
    };
    match studio
        .data
        .change_publication(kind, id, form.generation, draft, slug, token_hash)
        .await?
    {
        Transition::Committed if studio.swap && matches!(form.action, Action::Publish) => {
            let response = if kind == Kind::Short && form.quick == Some(true) {
                super::list(studio, grant, context.clone(), &request.url()?, true).await?
            } else {
                manage(studio, grant, context, id, None).await?
            };
            acknowledge(
                studio,
                kind,
                id,
                form.revision.ok_or_else(invalid_object)?,
                form.generation,
                response,
            )
            .await
        }
        Transition::Committed if kind == Kind::Short && form.quick == Some(true) => {
            redirect(&context.list_url())
        }
        Transition::Committed => redirect(&context.publication_url(id)),
        Transition::Conflict => manage(studio, grant, context, id, Some((409, CONFLICT))).await,
        Transition::Taken => {
            manage(
                studio,
                grant,
                context,
                id,
                Some((409, "此公开地址已被占用，请换一个地址。")),
            )
            .await
        }
        Transition::Image(reason) => manage(studio, grant, context, id, Some((422, reason))).await,
        Transition::Revoked => unauthorized(false),
    }
}
