//! Destination policy shared by the editor command and both Markdown renderers.
//! Publication also checks the resolved URL against the private Studio origin.

pub(crate) fn anchor(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

pub(crate) fn email(address: &str) -> bool {
    address.split_once('@').is_some_and(|(user, domain)| {
        !user.is_empty()
            && !domain.is_empty()
            && user
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b".!#$&'*+-/=_^`{|}~".contains(&b))
            && domain
                .chars()
                .all(|c| c.is_alphanumeric() || c == '.' || c == '-')
    })
}

pub(crate) fn safe(url: &str) -> bool {
    if url.chars().any(|c| {
        (c.is_whitespace() && c != ' ') || c.is_control() || matches!(c, '\\' | '<' | '>' | '"')
    }) {
        return false;
    }
    if let Some(fragment) = url.strip_prefix('#') {
        return anchor(fragment);
    }
    if let Some(path) = url.strip_prefix('/') {
        let path = path.split(['?', '#']).next().unwrap_or_default();
        return !path.starts_with('/')
            && path != "studio"
            && !path.starts_with("studio/")
            && !path.split('/').any(|p| matches!(p, "." | ".."));
    }
    let Some((scheme, tail)) = url.split_once(':') else {
        return false;
    };
    if scheme.eq_ignore_ascii_case("mailto") {
        return email(tail);
    }
    if !scheme.eq_ignore_ascii_case("https") && !scheme.eq_ignore_ascii_case("http") {
        return false;
    }
    let Some(authority) = tail
        .strip_prefix("//")
        .and_then(|s| s.split(['/', '#', '?']).next())
    else {
        return false;
    };
    !authority.is_empty() && !authority.starts_with(':') && !authority.contains(['@', '%', ' '])
}
