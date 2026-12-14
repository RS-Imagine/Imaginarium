//! Read-only restore preview. Neither uploaded archives nor plans are stored.
use std::{collections::BTreeMap, io::Cursor};

use dioxus::prelude::*;
use sha2::{Digest, Sha256};
use worker::{
    FormEntry, Headers, Method, Request, RequestInit, Response, Result, js_sys::Uint8Array,
};

use crate::imaginarium_backup::{
    MAX_ARCHIVE_BYTES, MAX_RECORD_BYTES, VerifiedBackup, is_record_path, preview,
};

use super::{
    Studio, accepts_csrf, backup::backup_metadata, invalid_form, problem, read_body,
    repository::Grant, screen_at, unauthorized,
};

pub(super) const PAGE: &str = "/studio/settings/backup-preview";

enum Change {
    Same,
    New,
    Conflict,
}

fn notice_label(code: &str) -> &str {
    match code {
        "missing_draft_body" => "找不到草稿正文",
        "missing_public_snapshot" => "找不到已发布版本",
        "snapshot_revision_mismatch" => "稿件和公开版本的修订号不一致",
        "missing_public_media" | "missing_avatar_media" => "找不到引用的图片",
        "missing_site_icon" => "找不到引用的站点图标",
        "media_signature_mismatch" => "图片内容与扩展名不符",
        "missing_canonical_claim" | "canonical_claim_owner_mismatch" => {
            "公开地址登记缺失或不属于这篇稿件"
        }
        "missing_address_claim_owner" | "unbound_canonical_claim" => "旧地址没有可关联的稿件",
        "unclaimed_public_media_reference" | "unreferenced_public_media_claim" => {
            "正文引用与公开图集不一致"
        }
        "original_publication_date_mismatch" => "原始发布时间不一致",
        "publication_metadata_mismatch" | "publication_visibility_mismatch" => {
            "公开状态或列表信息不一致"
        }
        "too_many_public_images" => "一篇稿件的图片超过当前上限",
        "unreferenced_body" | "unreferenced_public_snapshot" | "unreferenced_site_icon" => {
            "此旧版本没有被当前记录引用"
        }
        _ => "记录结构或引用不符合预期",
    }
}

impl Change {
    fn label(&self) -> &'static str {
        match self {
            Self::Same => "相同",
            Self::New => "可新增",
            Self::Conflict => "冲突",
        }
    }
}

async fn compare(studio: &Studio, report: &VerifiedBackup) -> Result<Vec<(String, Change)>> {
    let mut rows = Vec::with_capacity(report.records.len());
    for record in &report.records {
        if !is_record_path(&record.path) {
            return Err(super::repository::invalid_object());
        }
        let current = studio.data.0.get(record.path.clone()).execute().await?;
        let change = match current {
            None => Change::New,
            Some(object)
                if object.size() != record.size as u64
                    || object.size() > MAX_RECORD_BYTES as u64 =>
            {
                Change::Conflict
            }
            Some(object) => {
                let actual = backup_metadata(&record.path, object.custom_metadata()?);
                if actual != record.custom_metadata {
                    Change::Conflict
                } else {
                    let data = object
                        .body()
                        .ok_or_else(super::repository::invalid_object)?
                        .bytes()
                        .await?;
                    if format!("{:x}", Sha256::digest(&data)) == record.sha256 {
                        Change::Same
                    } else {
                        Change::Conflict
                    }
                }
            }
        };
        rows.push((record.path.clone(), change));
    }
    Ok(rows)
}

pub(super) async fn check(
    studio: &Studio,
    grant: &Grant,
    token: &str,
    request: &mut Request,
) -> Result<Response> {
    let Some(content_type) = request
        .headers()
        .get("content-type")?
        .filter(|tag| tag.len() <= 512 && tag.split(';').next() == Some("multipart/form-data"))
    else {
        return problem(415, "请通过网站设置选择一个 Imaginarium ZIP。");
    };
    let bytes = match read_body(request, MAX_ARCHIVE_BYTES + 4096).await {
        Ok(bytes) => bytes,
        Err(super::FormRejection::TooLarge) => return problem(413, "ZIP 超过预演接收上限。"),
        Err(other) => return other.response(),
    };
    let headers = Headers::new();
    headers.set("content-type", &content_type)?;
    let mut init = RequestInit::new();
    init.with_method(Method::Post)
        .with_headers(headers)
        .with_body(Some(Uint8Array::from(bytes.as_slice()).into()));
    let mut bounded = Request::new_with_init(request.url()?.as_str(), &init)?;
    let Ok(form) = bounded.form_data().await else {
        return problem(400, "无法读取 ZIP 上传表单。");
    };
    drop(bytes);
    let csrf = form.get_all("csrf").unwrap_or_default();
    if !matches!(csrf.as_slice(), [FormEntry::Field(value)] if accepts_csrf(grant, value)) {
        return invalid_form();
    }
    let files = form.get_all("archive").unwrap_or_default();
    let [FormEntry::File(file)] = files.as_slice() else {
        return problem(400, "请选择一个原生 Imaginarium ZIP 备份。");
    };
    if file.size() > MAX_ARCHIVE_BYTES {
        return problem(413, "ZIP 超过预演接收上限。");
    }
    let contents = file.bytes().await?;
    let report = match preview(Cursor::new(contents)) {
        Ok(report) => report,
        Err(error) => return preview_error(grant, &error.to_string()),
    };
    let graph = report
        .graph
        .as_ref()
        .ok_or_else(super::repository::invalid_object)?;
    let rows = if graph.ready {
        compare(studio, &report).await?
    } else {
        Vec::new()
    };
    if studio.data.session(token).await?.is_none() {
        return unauthorized(false);
    }
    let mut counts = BTreeMap::<&'static str, usize>::new();
    for (_, change) in &rows {
        *counts.entry(change.label()).or_default() += 1;
    }
    let same = counts.get("相同").copied().unwrap_or_default();
    let fresh = counts.get("可新增").copied().unwrap_or_default();
    let conflicts = counts.get("冲突").copied().unwrap_or_default();
    let files = report.records.len();
    screen_at(
        200,
        grant,
        None,
        "备份恢复预演",
        rsx! {
            header { class: "studio-page-heading",
                h1 { "备份恢复预演" }
                a { class: "studio-button", href: super::site::PAGE, "返回网站设置" }
            }
            section { class: "panel glass-surface studio-editor glass-reading", "data-backup-report": "true",
                p { role: "status", "只读预演，未写入、恢复或覆盖任何数据。" }
                p { class: "studio-muted", "ZIP 与 SHA-256 校验通过：{files} 个存档条目。当前库里独有的内容不参与比较，也不会被删除。" }
                if graph.ready {
                    h2 { "与当前库比较" }
                    ul {
                        li { "相同 {same}" }
                        li { "可新增 {fresh}" }
                        li { "冲突 {conflicts}" }
                    }
                    if conflicts > 0 {
                        p { "有冲突：路径相同但内容或备份元数据不同。不会自动选择保留哪一版。" }
                    }
                    details { open: true,
                        summary { "逐条比较" }
                        ul { class: "studio-media-reference",
                            for (path, change) in rows {
                                li { key: "{path}", "data-backup-change": change.label(),
                                    strong { "{change.label()} " }
                                    code { "{path}" }
                                }
                            }
                        }
                    }
                } else {
                    h2 { "备份引用有问题，未比较当前库" }
                }
                if !graph.notices.is_empty() {
                    ul { class: "studio-media-reference",
                        for notice in &graph.notices {
                            li {
                                strong { if notice.blocking { "阻止恢复：" } else { "需要留意：" } }
                                code { "{notice.path}" }
                                if let Some(target) = &notice.target {
                                    span { " → " }
                                    code { "{target}" }
                                }
                                small { class: "studio-muted", title: notice.code, "（{notice_label(notice.code)}）" }
                            }
                        }
                    }
                }
            }
        },
    )
}

fn preview_error(grant: &Grant, message: &str) -> Result<Response> {
    screen_at(
        422,
        grant,
        None,
        "备份恢复预演",
        rsx! {
            header { class: "studio-page-heading",
                h1 { "备份恢复预演" }
                a { class: "studio-button", href: super::site::PAGE, "返回网站设置" }
            }
            section { class: "panel glass-surface studio-editor glass-reading",
                p { role: "alert", "无法通过备份校验：{message}" }
                p { "未写入、恢复或覆盖任何数据。" }
            }
        },
    )
}
