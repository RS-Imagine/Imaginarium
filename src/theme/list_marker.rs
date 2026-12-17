//! Optional stylesheet loaded only by the two unfiltered Worker list documents.
use super::{SHELL, rule};
use std::fmt::Write;

pub const LIST_MARKER_PATH: &str = "/list-marker.css";
const GROUP: &str = "::view-transition-group(list-marker)";

pub fn list_marker_stylesheet() -> String {
    let mut css = String::new();
    let out = &mut css;
    // Use the same rounded well on both axes, including cross-document
    // navigations. No second selection bar or stale marker on filtered lists.
    out.push_str("@media (prefers-reduced-motion: no-preference) and (forced-colors: none) {\n");
    let support = [
        "(view-transition-name: list-marker)",
        "selector(::view-transition-image-pair(list-marker))",
        "selector(:has(a))",
    ];
    writeln!(out, "@supports {} {{", support.join(" and ")).unwrap();
    rule(out, "@view-transition", &[("navigation", "auto")]);
    // Desktop keeps content live. Mobile can opt into isolated viewport snapshots.
    rule(out, ":root", &[("view-transition-name", "none")]);
    rule(
        out,
        ".reader-glass-nav:has(> a[aria-current=page] .list-marker) > .glass-track",
        &[("view-transition-name", "list-marker")],
    );
    rule(out, "::view-transition", &[("pointer-events", "none")]);
    rule(
        out,
        "::view-transition-old(list-marker)",
        &[("display", "none"), ("animation", "none")],
    );
    rule(
        out,
        "::view-transition-new(list-marker)",
        &[("animation", "none"), ("mix-blend-mode", "normal")],
    );
    rule(
        out,
        GROUP,
        &[
            ("animation-duration", "280ms"),
            ("animation-timing-function", "cubic-bezier(.2,0,0,1)"),
        ],
    );
    mobile_content(out);
    out.push_str("}\n}\n");
    css
}

// Name only main by its real SSR selection. A repeated selection creates a
// matched pair, while switching lists leaves the outgoing image an only child.
// Keep the incoming list underneath for a single source-over blend.
fn mobile_content(css: &mut String) {
    writeln!(css, "@media (width < {}rem) {{", SHELL.tablet_min_rem).unwrap();
    let support = [
        "selector(::view-transition-old(articles):only-child)",
        "selector(:has(:target))",
        "(overflow: clip)",
    ];
    writeln!(css, "@supports {} {{", support.join(" and ")).unwrap();
    // Capturing a root or dock removes links from hit testing. Clip list images
    // above the live dock and let the fixed marker escape that overflow clip.
    rule(
        css,
        "::view-transition",
        &[
            ("height", "calc(100% - var(--dock-space) + 16px)"),
            ("overflow", "clip"),
        ],
    );
    rule(css, GROUP, &[("position", "fixed"), ("z-index", "3")]);
    css.push_str("@keyframes list-out {\n");
    rule(css, "from", &[("opacity", "1")]);
    rule(css, "to", &[("opacity", "0")]);
    css.push_str("}\n");

    for name in ["articles", "shorts"] {
        let group = format!("::view-transition-group({name})");
        let old = format!("::view-transition-old({name})");
        rule(css, &group, &[("animation", "none"), ("z-index", "1")]);
        rule(
            css,
            &format!("::view-transition-image-pair({name}), ::view-transition-new({name})"),
            &[("animation", "none"), ("mix-blend-mode", "normal")],
        );
        rule(css, &old, &[("display", "none"), ("animation", "none")]);

        let current = format!(
            ":root:not(:has(:target)):has(.primary-nav a[aria-current='page'][href='/{name}/'])"
        );
        rule(
            css,
            &format!("{current} main"),
            &[("view-transition-name", name)],
        );
        rule(css, &format!("{current}{group}"), &[("z-index", "0")]);
        rule(
            css,
            &format!(":root:not(:has(:target)){old}:only-child"),
            &[
                ("display", "block"),
                ("mix-blend-mode", "normal"),
                ("animation", "list-out 220ms ease-in-out both"),
            ],
        );
    }
    css.push_str("}\n}\n");
}
