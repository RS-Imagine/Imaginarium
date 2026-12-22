//! Shared Rust design system. Call stylesheet() at build time or once per document.
//! Add the components feature to use the Dioxus HTML/WebView primitives.
#[cfg(feature = "components")]
mod appearance;
#[cfg(feature = "components")]
mod card;
#[cfg(feature = "components")]
mod controls;
#[cfg(feature = "components")]
pub use appearance::{ThemePanel, ThemeToggle};
pub mod foundation;
#[cfg(feature = "components")]
pub use card::PhotoCard;
pub mod dock;
#[cfg(feature = "components")]
mod navigation;
pub mod nook;
pub mod optics;
#[cfg(feature = "components")]
pub use navigation::{ListMarker, NavItem, navigation};
#[cfg(feature = "components")]
mod icons;
pub mod styles;
#[cfg(feature = "components")]
pub use controls::{ActionButton, PaneLayout, SupportingPane};
#[cfg(feature = "components")]
pub use icons::{Glyph, OutlineIcon};

/// A self-contained base sheet for a second application. No network or site assets.
pub fn stylesheet() -> String {
    use foundation::*;
    use styles::*;
    let mut css = String::new();
    append_palette(&mut css);
    css.push_str(":root {\n");
    for group in [SURFACE_TOKENS, SPACING_TOKENS, TYPE_TOKENS] {
        declarations(&mut css, group);
    }
    css.push_str("}\n");
    // The website composes the same primitives in its own Reader and Studio cascade.
    css.push_str(":root {\n");
    nook::geometry(&mut css);
    declarations(
        &mut css,
        &[
            ("--photo-hero", "34px"),
            ("--lead-height", "clamp(180px, 69cqi, 250px)"),
            ("--hero-height", "clamp(250px, 88cqi, 318px)"),
        ],
    );
    css.push_str("}\n");
    nook::frame(&mut css, true);
    nook::media(&mut css);
    nook::credit(&mut css);
    styles::appearance(&mut css, "", "");
    dock::base(&mut css); // includes the shared icon geometry
    dock::selection(&mut css);
    dock::actions(&mut css, "52.5rem", ".im-app");
    rule(
        &mut css,
        ".im-app",
        &[
            ("--header-height", "64px"),
            ("--dock-height", "64px"),
            ("--dock-target", "52px"),
            ("--dock-bottom", "max(27px,env(safe-area-inset-bottom))"),
            ("--dock-edge", "20px"),
            ("--page-max", "1160px"),
            ("--im-release", "ease-out"),
        ],
    );
    rule(
        &mut css,
        ".im-app .primary-nav .tap-link",
        &[("display", "inline-flex"), ("align-items", "center")],
    );
    rule(
        &mut css,
        ".im-app .primary-nav:has(.dock-more > a) .dock-more > a",
        &[("display", "grid")],
    );
    css.push_str("@media (min-width: 52.5rem) {\n");
    rule(
        &mut css,
        ".im-app .reader-dock",
        &[
            ("position", "relative"),
            ("inset", "auto"),
            ("margin", "0"),
            ("width", "min(70vw, calc(var(--nav-count) * 88px))"),
        ],
    );
    css.push_str("}\n");
    action_button(&mut css, ".im-action", "var(--surface)");
    panes(&mut css, ".im-panes", ".im-support");
    // Opt in at the application root; a library should not reset an existing host page.
    rule(
        &mut css,
        ".im-app",
        &[
            ("color", "var(--ink)"),
            ("background", "var(--paper)"),
            ("font-family", "var(--body-face)"),
        ],
    );
    css.push_str("@media (min-width: 52.5rem) {\n");
    rule(
        &mut css,
        ".im-panes",
        &[("grid-template-columns", "minmax(0, 2fr) minmax(0, 1fr)")],
    );
    css.push_str("}\n");
    rule(&mut css, ".im-action", &[("min-width", "44px")]);
    rule(
        &mut css,
        ".im-action:focus-visible",
        &[
            ("outline", "3px solid var(--accent-focus)"),
            ("outline-offset", "3px"),
        ],
    );
    rule(
        &mut css,
        ".im-action:disabled",
        &[("cursor", "default"), ("opacity", ".65")],
    );
    rule(
        &mut css,
        ".im-action[aria-busy=true]",
        &[("cursor", "progress")],
    );
    rule(
        &mut css,
        ".im-action[aria-busy=true]::after",
        &[
            ("content", "\"\""),
            ("width", ".8em"),
            ("height", ".8em"),
            ("border", "2px solid currentColor"),
            ("border-inline-end-color", "transparent"),
            ("border-radius", "50%"),
        ],
    );
    css.push_str("@media (prefers-reduced-motion: no-preference) {\n");
    rule(
        &mut css,
        ".im-action[aria-busy=true]::after",
        &[("animation", "im-ui-spin .75s linear infinite")],
    );
    css.push_str("@keyframes im-ui-spin {\n");
    rule(&mut css, "to", &[("transform", "rotate(360deg)")]);
    css.push_str("}\n}\n");
    css
}
