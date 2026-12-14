//! Owner-only reader rehearsal from the active legacy release. This route
//! does not open draft keys, write storage, or opt the actual site into CloudInk.
use dioxus::prelude::*;
use worker::{Response, Result, Url};

use crate::{
    cloudink_media,
    cloudink_reader::{self, Catalog},
    markdown,
    studio_identifiers::{MediaRef, private_media},
};

use super::{
    Studio, cloudink_adopt,
    cloudink_source::{Failure, Source},
    missing,
    repository::Grant,
    screen_at,
};

pub(super) const PAGE: &str = "/studio/settings/cloudink-reader";
pub(super) const PREFIX: &str = "/studio/settings/cloudink-reader/";
const ARTICLE: &str = "/studio/settings/cloudink-reader/articles/";
const MEDIA: &str = "/studio/settings/cloudink-reader/media/";

fn issue(grant: &Grant, status: u16, message: &str) -> Result<Response> {
    screen_at(
        status,
        grant,
        None,
        "CloudInk 读者预览",
        rsx! {
            header { class: "studio-page-heading", h1 { "CloudInk 读者预览" } }
            section { class: "panel glass-surface studio-editor glass-reading",
                p { role: "alert", "{message}" }
                a { class: "studio-button", href: super::site::PAGE, "返回网站设置" }
            }
        },
    )
}

fn source_issue(grant: &Grant, failure: Failure) -> Result<Response> {
    match failure {
        Failure::Changed => issue(grant, 409, "旧站发布版本刚切换，请重新打开。"),
        Failure::TooLarge => issue(grant, 413, "旧站发布版本超出本次预览上限。"),
        Failure::Storage => issue(grant, 503, "暂时读不到 CloudInk 旧桶。"),
        _ => issue(
            grant,
            422,
            "缺少可读取的当前公开版本。未回退到草稿、历史或待发布版本。",
        ),
    }
}

pub(super) async fn page(
    studio: &Studio,
    grant: &Grant,
    url: &Url,
    head: bool,
    adopt_enabled: bool,
) -> Result<Response> {
    let Some(source) = &studio.cloudink_source else {
        return issue(grant, 412, "未绑定 CLOUDINK_SOURCE，无法读取旧桶。");
    };
    if let Some(path) = url.path().strip_prefix(MEDIA) {
        return picture(source, path, head).await;
    }
    let slug = if url.path() == PAGE {
        None
    } else if let Some(slug) = url.path().strip_prefix(ARTICLE).filter(|value| {
        (1..=100).contains(&value.len())
            && value
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    }) {
        Some(slug)
    } else {
        return issue(grant, 404, "找不到这篇已发布的文章。");
    };
    // The only format probe follows the well-known published pointer. An
    // incompatible bucket never falls back to probing drafts or history.
    let observed = match source.capture_current().await {
        Ok(observed) => observed,
        Err(failure) => return source_issue(grant, failure),
    };
    let release = &observed.active;
    let catalog = match cloudink_reader::project(release) {
        Ok(catalog) => catalog,
        Err(_) => {
            return issue(
                grant,
                422,
                "当前发布原稿含不兼容的数据，未跳过稿件或猜测替代内容。",
            );
        }
    };
    if let Err(failure) = source.finish_capture(&observed).await {
        return source_issue(grant, failure);
    }
    if let Some(slug) = slug {
        let article = catalog
            .articles
            .iter()
            .find(|post| post.slug == slug)
            .or_else(|| {
                catalog
                    .articles
                    .iter()
                    .find(|post| post.aliases.iter().any(|alias| alias == slug))
            });
        let Some(article) = article else {
            return issue(grant, 404, "此地址不属于当前公开版本。");
        };
        let heading = article.title.clone();
        let author = article.authors.join("、");
        let date = article.date.clone();
        let updated = article.updated.clone();
        let media_base = format!("{MEDIA}{}/article/{}/", release.id, article.slug);
        let body = book_body(
            article.markdown,
            &studio.origin,
            source.origin(),
            &media_base,
        );
        return screen_at(
            200,
            grant,
            None,
            &heading,
            rsx! {
                header { class: "studio-page-heading",
                    a { class: "studio-button", href: PAGE, "返回旧站文章" }
                    h1 { "{heading}" }
                    p { class: "studio-muted", "旧桶已发布版本 · 仅管理员预览" }
                    if adopt_enabled {
                        a { class: "studio-button", href: format!("{}article/{}", cloudink_adopt::PREFIX, article.slug), "复制成私有修改稿" }
                    }
                }
                article { class: "panel glass-surface studio-editor glass-reading",
                    p { "{author}" }
                    time { "{date}" }
                    if let Some(updated) = updated { p { "更新于 {updated}" } }
                    {body}
                }
            },
        );
    }
    index(
        studio,
        grant,
        url,
        &catalog,
        &release.id,
        source.origin(),
        adopt_enabled,
    )
}

fn index(
    studio: &Studio,
    grant: &Grant,
    url: &Url,
    catalog: &Catalog<'_>,
    release_id: &str,
    old_origin: Option<&str>,
    adopt_enabled: bool,
) -> Result<Response> {
    let shorts = url.query_pairs().any(|(k, v)| k == "view" && v == "shorts");
    let size = if shorts { 3 } else { 10 };
    let number = url
        .query_pairs()
        .find(|(k, _)| k == "page")
        .map(|(_, value)| value.parse::<usize>().ok().filter(|p| *p >= 1))
        .unwrap_or(Some(1));
    let total = if shorts {
        catalog.shorts.len()
    } else {
        catalog.articles.len()
    };
    let pages = total.div_ceil(size).max(1);
    let Some(number) = number.filter(|page| *page <= pages) else {
        return issue(grant, 404, "找不到这一页。");
    };
    let view = if shorts { "shorts" } else { "articles" };
    let prev = number
        .checked_sub(1)
        .filter(|p| *p > 0)
        .map(|p| format!("{PAGE}?view={view}&page={p}"));
    let next = (number < pages).then(|| format!("{PAGE}?view={view}&page={}", number + 1));
    let start = (number - 1) * size;
    let end = (start + size).min(total);
    let mut blocks = Vec::new();
    if shorts {
        for short in &catalog.shorts[start..end] {
            let author = short.authors.join("、");
            let date = short.date.clone();
            let media_base = format!("{MEDIA}{release_id}/short/{}/", short.slug);
            let adoption = format!("{}short/{}", cloudink_adopt::PREFIX, short.slug);
            let body = book_body(short.markdown, &studio.origin, old_origin, &media_base);
            blocks.push(rsx! {
                article { class: "panel glass-surface studio-editor glass-reading",
                    h2 { time { "{date}" } }
                    p { "{author}" }
                    if adopt_enabled { a { href: "{adoption}", class: "studio-button", "复制成私有修改稿" } }
                    {body}
                }
            });
        }
    } else {
        for article in &catalog.articles[start..end] {
            let title = article.title.clone();
            let date = article.date.clone();
            let summary = article.summary.clone();
            let author = article.authors.join("、");
            let href = format!("{ARTICLE}{}", article.slug);
            blocks.push(rsx! {
                article { class: "panel glass-surface studio-editor glass-reading",
                    h2 { a { href, "{title}" } }
                    p { "{summary}" }
                    p { "{author} " time { "{date}" } }
                }
            });
        }
    }
    screen_at(
        200,
        grant,
        None,
        "CloudInk 读者预览",
        rsx! {
            header { class: "studio-page-heading", h1 { "CloudInk 读者预览" } }
            section { class: "panel glass-surface studio-editor glass-reading",
                p { class: "studio-muted", "仅管理员可见。内容直接来自旧桶当前发布版本，不读取草稿或切换正式网站。" }
                if adopt_enabled {
                    a { class: "studio-button", href: cloudink_adopt::PREFIX, "选择旧稿并建立私有修改稿" }
                }
                nav { aria_label: "CloudInk 已发布内容",
                    a { class: "studio-button", href: PAGE, "文章" }
                    a { class: "studio-button", href: "/studio/settings/cloudink-reader?view=shorts", "短记" }
                    a { class: "studio-button", href: super::site::PAGE, "返回网站设置" }
                }
            }
            if total == 0 { p { "这个栏目还没有已发布内容。" } }
            for block in blocks { {block} }
            if pages > 1 {
                nav { aria_label: "翻页",
                    if let Some(prev) = prev { a { class: "studio-button", href: prev, "上一页" } }
                    span { "第 {number} / {pages} 页" }
                    if let Some(next) = next { a { class: "studio-button", href: next, "下一页" } }
                }
            }
        },
    )
}

fn book_body(body: &str, origin: &str, old_origin: Option<&str>, media_base: &str) -> Element {
    let private = |href: &str| {
        let path = href.strip_prefix(origin).unwrap_or(href);
        path == "/studio" || path.starts_with("/studio/") || path.starts_with("/studio?")
    };
    let rendered =
        cloudink_media::rewrite_legacy_raster(body, old_origin).and_then(|(rewritten, allowed)| {
            markdown::render_public_media(&rewritten, &private, &mut |candidate| {
                let media = private_media(candidate)?;
                let grant = allowed.get(media.id)?;
                (grant.format == media.format).then(|| format!("{media_base}{}", media.filename()))
            })
        });
    match rendered {
        Ok(rendered) => {
            rsx! { div { class: "article-body article-body-text", dangerous_inner_html: rendered.html } }
        }
        Err(_) => rsx! {
            p { role: "status", "这篇含尚未接通的图片、链接或排版，先显示纯文本；没有加载外部资源。" }
            pre { "{body}" }
        },
    }
}

async fn picture(source: &Source, path: &str, head: bool) -> Result<Response> {
    let mut pieces = path.split('/');
    let (Some(release_id), Some(kind), Some(slug), Some(file), None) = (
        pieces.next(),
        pieces.next(),
        pieces.next(),
        pieces.next(),
        pieces.next(),
    ) else {
        return missing();
    };
    let Some(media) = MediaRef::parse(file) else {
        return missing();
    };
    if !matches!(kind, "article" | "short")
        || !(1..=100).contains(&slug.len())
        || !slug
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        || release_id.len() != 36
    {
        return missing();
    }
    let Ok(observed) = source.capture_current().await else {
        return missing();
    };
    let release = &observed.active;
    if release.id != release_id {
        return missing();
    }
    let Ok(catalog) = cloudink_reader::project(release) else {
        return missing();
    };
    let body = if kind == "article" {
        catalog
            .articles
            .iter()
            .find(|row| row.slug == slug)
            .map(|row| row.markdown)
    } else {
        catalog
            .shorts
            .iter()
            .find(|row| row.slug == slug)
            .map(|row| row.markdown)
    };
    let Some(body) = body else {
        return missing();
    };
    let Ok((_, grants)) = cloudink_media::rewrite_legacy_raster(body, source.origin()) else {
        return missing();
    };
    let Some(grant) = grants
        .get(media.id)
        .filter(|grant| grant.format == media.format)
    else {
        return missing();
    };
    let Ok(bytes) = source.allowed_raster(&observed, grant).await else {
        return missing();
    };
    let length = bytes.len().to_string();
    let mut response = if head {
        Response::empty()?
    } else {
        Response::from_bytes(bytes)?
    };
    response
        .headers_mut()
        .set("content-type", media.format.mime())?;
    response.headers_mut().set("content-length", &length)?;
    response
        .headers_mut()
        .set("content-disposition", "inline")?;
    Ok(response)
}
