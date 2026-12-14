//! Explicit production handoff, separate from both public and native rehearsals.
use worker::{Env, Method, Response, Result, Url};

use crate::deploy_origin::{ReleaseHost, select_release_host};

use super::{BUCKET_BINDING, cloudink_source::Source, problem};

const RELEASE: &str = "IMAGINARIUM_CLOUDINK_RELEASE_READER";
const PREVIEW: &str = "IMAGINARIUM_CLOUDINK_READER_PREVIEW";
const ALIAS: &str = "IMAGINARIUM_CLOUDINK_RELEASE_WWW_REDIRECT";
const DOMAIN: &str = "IMAGINARIUM_CUSTOM_DOMAIN";
const REPORT_PIN: &str = "IMAGINARIUM_CLOUDINK_ATTESTATION_SHA256";
const REPORT_DIGEST: &str = "IMAGINARIUM_CLOUDINK_ATTESTATION_BY_DIGEST";

pub(super) enum Selection {
    Inactive,
    Invalid,
    Canonical,
    WwwAlias(String),
}

fn setting(env: &Env, name: &str) -> Option<String> {
    env.var(name).ok().map(|value| value.to_string())
}

fn enabled(env: &Env, name: &str) -> bool {
    setting(env, name).as_deref() == Some("true")
}

pub(super) fn select(env: &Env, url: &Url) -> Selection {
    match setting(env, RELEASE).as_deref() {
        None | Some("false" | "") => return Selection::Inactive,
        Some("true") => {}
        _ => return Selection::Invalid,
    }
    let Some(domain) = setting(env, DOMAIN) else {
        return Selection::Invalid;
    };
    match select_release_host(
        true,
        enabled(env, PREVIEW),
        &domain,
        url.scheme() == "https",
        url.port().is_some(),
        url.domain().unwrap_or_default(),
        enabled(env, ALIAS),
    ) {
        Some(ReleaseHost::Canonical) if ready(env, url) => Selection::Canonical,
        Some(ReleaseHost::WwwAlias) => Selection::WwwAlias(domain),
        _ => Selection::Invalid,
    }
}

fn ready(env: &Env, url: &Url) -> bool {
    let origin = url.origin().ascii_serialization();
    env.bucket(BUCKET_BINDING).is_ok()
        && env.bucket("CLOUDINK_ATTESTATIONS").is_ok()
        && enabled(env, REPORT_DIGEST)
        && setting(env, REPORT_PIN).is_some_and(|pin| {
            pin.len() == 64
                && pin
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        })
        && Source::configured(env).is_some_and(|source| source.origin() == Some(origin.as_str()))
}

pub(super) fn redirect_alias(url: &Url, canonical: &str, method: Method) -> Result<Response> {
    if !matches!(method, Method::Get | Method::Head) {
        let mut response = problem(405, "备用域名仅支持读取。请在正式域名中提交。")?;
        response.headers_mut().set("allow", "GET, HEAD")?;
        return Ok(response);
    }
    // Never use the input as a redirect base or forward a form body to the
    // canonical host. Preserve the URL-encoded path and query verbatim.
    let suffix = url.query().map_or(String::new(), |q| format!("?{q}"));
    let target = format!("https://{canonical}{}{suffix}", url.path());
    let mut response = Response::empty()?.with_status(301);
    response.headers_mut().set("location", &target)?;
    Ok(response)
}
