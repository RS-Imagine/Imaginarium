//! Explicit address aliases. A claim routes only through a visible publication gate.
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};
use worker::{Request, Response, Result};

use super::super::{
    model::{Kind, ListContext, valid_id},
    routes::valid_legacy_slug,
};
use super::{
    Studio, accepts_csrf, invalid_form, missing, problem,
    publications::slug_key,
    read_form,
    repository::{Grant, Repository, absent, encode, matching},
    screen, unauthorized,
};

/// Old canonical claims were stored as a bare ID; new legacy claims are deliberately distinct.
#[derive(Deserialize, Serialize)]
#[serde(untagged)]
pub(super) enum AddressClaim {
    Canonical(String),
    Legacy { legacy_owner: String },
}

impl AddressClaim {
    pub(super) fn owner(&self) -> &str {
        match self {
            Self::Canonical(id) | Self::Legacy { legacy_owner: id } => id,
        }
    }

    pub(super) fn legacy(&self) -> bool {
        matches!(self, Self::Legacy { .. })
    }
}

impl Repository {
    pub(super) async fn retain_address(&self, kind: Kind, slug: &str, id: &str) -> Result<bool> {
        let key = slug_key(kind, slug);
        let Some((etag, claim)) = self.record::<AddressClaim>(&key).await? else {
            return Ok(false);
        };
        if claim.owner() != id {
            return Ok(false);
        }
        if claim.legacy() {
            return Ok(true);
        }
        let alias = AddressClaim::Legacy {
            legacy_owner: id.to_owned(),
        };
        Ok(self
            .0
            .put(&key, encode(&alias)?)
            .only_if(matching(etag))
            .execute()
            .await?
            .is_some())
    }
}

#[derive(Deserialize)]
struct Form {
    csrf: String,
    alias: String,
}

pub(super) async fn save(
    request: &mut Request,
    studio: &Studio,
    grant: &Grant,
    context: &ListContext,
    id: &str,
    token: &str,
) -> Result<Response> {
    if !valid_id(id) {
        return missing();
    }
    let form: Form = match read_form(request, 2048).await {
        Ok(form) => form,
        Err(rejection) => return rejection.response(),
    };
    if !accepts_csrf(grant, &form.csrf) {
        return invalid_form();
    }
    let alias = form.alias.trim();
    if !valid_legacy_slug(alias) {
        return problem(
            422,
            "旧地址仅支持 1–100 个英文字母、数字、下划线或连字符；不能占用保留地址或稿件 ID。",
        );
    }
    let kind = context.kind;
    let header = studio.data.draft_header(kind, id).await?;
    if header.is_none() && studio.data.publication(kind, id).await?.generation == 0 {
        return missing();
    }
    if studio.data.session(token).await?.is_none() {
        return unauthorized(false);
    }
    let key = slug_key(kind, alias);
    let claim = AddressClaim::Legacy {
        legacy_owner: id.to_owned(),
    };
    if studio
        .data
        .0
        .put(&key, encode(&claim)?)
        .only_if(absent())
        .execute()
        .await?
        .is_none()
        && studio
            .data
            .record::<AddressClaim>(&key)
            .await?
            .is_none_or(|(_, found)| found.owner() != id)
    {
        return problem(409, "这个旧地址已经属于另一篇稿件，未覆盖原有映射。");
    }

    let old_path = match kind {
        Kind::Article => format!("/posts/{alias}/"),
        Kind::Short => format!("/shorts/{alias}/"),
    };
    screen(
        studio,
        200,
        grant,
        kind,
        "旧链接已登记",
        rsx! {
            section { class: "panel glass-surface studio-editor glass-reading",
                h1 { id: "studio-alias-confirmation", "旧链接已登记" }
                p { role: "status", code { "{old_path}" } }
                p { "仅当这篇稿件已发布，旧链接才会跳到当前公开地址。撤回后旧链接也不会暴露内容。" }
                a { class: "studio-button", href: context.publication_url(id), "返回管理发布" }
            }
        },
        super::site::published_brand(studio).await,
    )
}
