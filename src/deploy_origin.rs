//! Custom hostname validation for the deployment generator.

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
