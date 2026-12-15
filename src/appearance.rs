//! Presentation only: never interpret the Studio session or accept arbitrary CSS.
pub const COOKIE: &str = "__Host-imaginarium-theme";

pub fn preference(cookies: &str) -> &'static str {
    let mut values = cookies
        .split(';')
        .filter_map(|item| item.trim().split_once('='))
        .filter_map(|(key, value)| (key == COOKIE).then_some(value));
    match (values.next(), values.next()) {
        (Some("dark"), None) => "dark",
        (Some("light"), None) => "light",
        _ => "system",
    }
}
