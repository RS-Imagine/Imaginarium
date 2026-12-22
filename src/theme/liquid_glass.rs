//! Reader and Studio share the same opaque capsule, split action and moving
//! selection. Keep the old filter asset available for already-cached shells.
use super::rule;
use std::fmt::Write;

pub const FILTER_PATH: &str = "/reader-glass.svg";

pub fn append(css: &mut String, breakpoint: &str) {
    surfaces(css);
    imaginarium_ui::dock::selection(css);
    imaginarium_ui::dock::actions(css, breakpoint, ".reader-site");
}

/// Keep the shared surface hooks for server-rendered pages, popovers and
/// the reader shell. Flat cards never sample the scrolling background.
fn surfaces(css: &mut String) {
    rule(
        css,
        ".glass-app",
        &[
            ("--im-release", "cubic-bezier(.2,1.18,.32,1)"),
            ("--im-ease", "cubic-bezier(.2,.7,.2,1)"),
            ("--im-edge", "var(--line)"),
            ("min-height", "100vh"),
        ],
    );
    rule(
        css,
        ".reader-site :is(.site-name,.workspace-brand,.home-heading h1)",
        &[("overflow-wrap", "anywhere")],
    );
    rule(
        css,
        ".site-footer",
        &[
            ("color", "var(--muted)"),
            ("font-size", "var(--meta-size)"),
            ("padding-block", ".75rem 1.5rem"),
        ],
    );
    css.push_str("@media (forced-colors: none) {\n");
    rule(
        css,
        ":where(.glass-app .glass-surface)",
        &[("background-color", "var(--surface)"), ("border", "0")],
    );
    rule(
        css,
        ".glass-floating:where(:popover-open,[open],.studio-quick-panel)",
        &[("box-shadow", "var(--dock-shadow)")],
    );
    rule(
        css,
        ".glass-app .calendar-drawer::backdrop",
        &[
            (
                "background",
                "color-mix(in srgb,var(--ink) 17%,transparent)",
            ),
            ("pointer-events", "none"),
        ],
    );
    writeln!(
        css,
        "@media (width < {}rem) {{",
        super::SHELL.tablet_min_rem
    )
    .unwrap();
    rule(
        css,
        ".glass-app .calendar-drawer::backdrop",
        &[(
            "mask-image",
            "linear-gradient(to bottom,#000 calc(100% - var(--dock-space) - 14px), transparent calc(100% - var(--dock-space) + 14px))",
        )],
    );
    css.push_str("}\n}\n");
    css.push_str("@media (prefers-reduced-motion: no-preference) {\n");
    let control = ".glass-app :is(.studio-button,.calendar-nav a,.narrow-calendar,.feature-read,.reader-button,.reader-search button,.studio-live-switch button,.dock-more,.search-entry)";
    rule(
        css,
        control,
        &[(
            "transition",
            "scale 220ms var(--im-release),background-color 140ms var(--im-ease)",
        )],
    );
    rule(
        css,
        &format!("{control}:not(:disabled):is(:active,[data-press])"),
        &[("scale", ".97"), ("transition-duration", "90ms")],
    );
    rule(
        css,
        ".glass-glint-track:is(button,a)",
        &[("transform-origin", "var(--im-local-glint-x,50%) center")],
    );
    rule(
        css,
        ".studio-quick-menu[open] > .studio-quick-panel",
        &[
            ("transform-origin", "top right"),
            ("animation", "im-surface-in 220ms var(--im-release) both"),
        ],
    );
    css.push_str("@keyframes im-surface-in {\n");
    rule(
        css,
        "from",
        &[
            ("opacity", "0"),
            ("transform", "translateY(-6px) scale(.97)"),
        ],
    );
    rule(css, "to", &[("opacity", "1"), ("transform", "none")]);
    css.push_str("}\n}\n");
    css.push_str("@media (forced-colors: active), (prefers-contrast: more) {\n");
    rule(
        css,
        ".glass-floating,.reader-glass-nav .dock-more",
        &[
            ("outline", "1px solid currentColor"),
            ("outline-offset", "-1px"),
        ],
    );
    css.push_str("}\n");
}
