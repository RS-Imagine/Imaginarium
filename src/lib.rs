#[cfg(not(target_arch = "wasm32"))]
pub mod cloudink_backup;
#[cfg(not(target_arch = "wasm32"))]
pub mod cloudink_convert;
#[cfg(any(
    not(target_arch = "wasm32"),
    all(feature = "studio-worker", not(feature = "studio-live-client"))
))]
mod cloudink_media;
#[cfg(not(target_arch = "wasm32"))]
pub mod cloudink_media_preflight;
#[cfg(any(
    test,
    not(target_arch = "wasm32"),
    all(
        target_arch = "wasm32",
        feature = "studio-worker",
        not(feature = "studio-live-client")
    )
))]
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
mod cloudink_r2;
#[cfg(any(
    test,
    not(target_arch = "wasm32"),
    all(
        target_arch = "wasm32",
        feature = "studio-worker",
        not(feature = "studio-live-client")
    )
))]
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
mod cloudink_reader;
#[cfg(any(
    test,
    all(
        target_arch = "wasm32",
        feature = "studio-worker",
        not(feature = "studio-live-client")
    )
))]
#[allow(dead_code)] // The pending takeover gate is not wired to public dispatch yet.
mod cloudink_takeover;
pub mod content;
#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "studio/dates.rs"]
mod date_tests;
pub mod deploy_origin;
#[path = "studio/image_format.rs"]
mod image_format;
#[cfg(any(
    not(target_arch = "wasm32"),
    all(feature = "studio-worker", not(feature = "studio-live-client"))
))]
pub mod imaginarium_backup;
#[cfg(target_arch = "wasm32")]
pub mod markdown;
#[cfg(not(all(target_arch = "wasm32", feature = "studio-live-client")))]
pub mod notes;
#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "studio/search_text.rs"]
mod search_tests;
#[cfg(all(target_arch = "wasm32", not(feature = "studio-live-client")))]
pub mod shorts_ui;
#[cfg(any(
    test,
    all(
        target_arch = "wasm32",
        feature = "studio-worker",
        not(feature = "studio-live-client")
    )
))]
#[path = "studio/icon.rs"]
mod site_icon;
#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "studio/site.rs"]
mod site_tests;
#[cfg(all(target_arch = "wasm32", not(feature = "studio-live-client")))]
pub mod studio;
#[cfg(target_arch = "wasm32")]
#[path = "studio/identifiers.rs"]
mod studio_identifiers;
#[cfg(all(target_arch = "wasm32", feature = "studio-live-client"))]
#[path = "studio/live_client.rs"]
mod studio_live_client;
#[cfg(not(all(target_arch = "wasm32", feature = "studio-live-client")))]
pub mod theme;
#[cfg(all(target_arch = "wasm32", not(feature = "studio-live-client")))]
pub mod ui;
