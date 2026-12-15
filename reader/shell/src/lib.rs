//! Progressive navigation for the published reader; the server owns all page rendering.
#[cfg(target_arch = "wasm32")]
mod browser;

#[cfg(target_arch = "wasm32")]
fn legacy_note_href(path: &str, fragment: &str) -> Option<String> {
    let numbered = path.strip_prefix("/shorts/page/").is_some_and(|rest| {
        let rest = rest
            .strip_suffix("/index.html")
            .or_else(|| rest.strip_suffix('/'))
            .unwrap_or(rest);
        rest.parse::<usize>()
            .is_ok_and(|page| (1..=4000).contains(&page) && page.to_string() == rest)
    });
    if !numbered && !matches!(path, "/" | "/shorts" | "/shorts/" | "/shorts/index.html") {
        return None;
    }
    let slug = fragment.strip_prefix("#note:")?;
    ((1..=100).contains(&slug.len())
        && slug != "calendar"
        && slug
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-')))
    .then(|| format!("/shorts/{slug}/"))
}
