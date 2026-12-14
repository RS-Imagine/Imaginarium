//! The checked-in deploy generator and the Worker agree on custom host
//! syntax. An explicit cutover may only select the authoritative HTTPS URL.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReleaseHost {
    Canonical,
    WwwAlias,
}

pub fn valid_custom_domain(domain: &str) -> bool {
    domain.len() <= 253
        && domain != "workers.dev"
        && !domain.ends_with(".workers.dev")
        && domain.rsplit_once('.').is_some_and(|(_, tld)| {
            tld.len() >= 2
                && tld.bytes().all(|b| b.is_ascii_lowercase())
                && !matches!(tld, "invalid" | "localhost" | "local" | "test" | "example")
        })
        && domain.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
}

/// Pass fields from the Worker-provided request URL, not forwarding headers.
/// An optional `www` alias is fixed to the configured canonical hostname.
pub fn select_release_host(
    explicit_release: bool,
    preview: bool,
    canonical: &str,
    https: bool,
    custom_port: bool,
    hostname: &str,
    www_alias: bool,
) -> Option<ReleaseHost> {
    if !explicit_release || preview || !https || custom_port || !valid_custom_domain(canonical) {
        return None;
    }
    if hostname == canonical {
        Some(ReleaseHost::Canonical)
    } else if www_alias
        && !canonical.starts_with("www.")
        && hostname.strip_prefix("www.") == Some(canonical)
    {
        Some(ReleaseHost::WwwAlias)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cutover_never_activates_on_a_preview_or_mismatched_origin() {
        let domain = "notes.example.org";
        let choose = |flag, preview, https, port, host, www| {
            select_release_host(flag, preview, domain, https, port, host, www)
        };
        assert_eq!(
            choose(true, false, true, false, domain, false),
            Some(ReleaseHost::Canonical)
        );
        assert_eq!(
            choose(true, false, true, false, "www.notes.example.org", true),
            Some(ReleaseHost::WwwAlias)
        );
        for refused in [
            choose(false, false, true, false, domain, true),
            choose(true, true, true, false, domain, true),
            choose(true, false, false, false, domain, true),
            choose(true, false, true, true, domain, true),
            choose(true, false, true, false, "www.notes.example.org", false),
            choose(
                true,
                false,
                true,
                false,
                "notes.example.org.other.org",
                true,
            ),
            choose(true, false, true, false, "docs.notes.example.org", true),
            choose(true, false, true, false, "127.0.0.1", true),
        ] {
            assert_eq!(refused, None);
        }
    }

    #[test]
    fn only_normalized_public_custom_hostnames_are_valid() {
        assert!(valid_custom_domain("forimagine.eu.org"));
        for refused in [
            "https://forimagine.eu.org",
            "ForImagine.eu.org",
            "forimagine.eu.org:443",
            "forimagine.eu.org/path",
            "user@forimagine.eu.org",
            "test.workers.dev",
            "127.0.0.1",
            "notes..example.org",
            "www.example.org.",
            "localhost",
        ] {
            assert!(!valid_custom_domain(refused), "{refused}");
        }
    }
}
