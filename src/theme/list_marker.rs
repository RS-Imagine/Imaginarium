//! Optional stylesheet loaded only by the two unfiltered Worker list documents.
use super::{SHELL, rule};
use std::fmt::Write;

pub const LIST_MARKER_PATH: &str = "/list-marker.css";
const STROKE: u16 = 16;
const STRIDE: u16 = super::TAP_TARGET_PX + super::RAIL_GAP_PX;
const EXTENT: u16 = STROKE + STRIDE;
const RAIL_MS: u16 = 320;
const DOCK_MS: u16 = 280; // Web approximation, not the reference spring.
const GROUP: &str = "::view-transition-group(list-marker)";
const PAIR: &str = "::view-transition-image-pair(list-marker)";

pub fn list_marker_stylesheet() -> String {
    let mut css = String::new();
    let out = &mut css;
    let current = ".primary-nav a[aria-current='page']";
    rule(
        out,
        current,
        &[
            ("position", "relative"),
            ("isolation", "isolate"),
            ("background", "transparent"),
        ],
    );
    rule(
        out,
        ".list-marker",
        &[
            ("display", "block"),
            ("position", "absolute"),
            ("inset", "0"),
            ("z-index", "-1"),
            ("pointer-events", "none"),
            ("border-radius", "inherit"),
            ("background", "var(--accent)"),
            ("opacity", ".14"),
        ],
    );
    writeln!(out, "@media (min-width: {}rem) {{", SHELL.tablet_min_rem).unwrap();
    rule(
        out,
        current,
        &[
            ("background", "var(--selected)"),
            (
                "background-color",
                "color-mix(in srgb, var(--ink) 8%, transparent)",
            ),
        ],
    );
    rule(out, &format!("{current}::before"), &[("content", "none")]);
    rule(
        out,
        ".list-marker",
        &[
            ("inset", "0 auto 0 0"),
            ("margin-block", "auto"),
            ("width", "3px"),
            ("height", &format!("{STROKE}px")),
            ("border-radius", "3px"),
            ("opacity", "1"),
        ],
    );
    out.push_str("}\n");
    out.push_str("@media (forced-colors: active) {\n");
    rule(
        out,
        &format!("{current}:not(:focus-visible)"),
        &[
            ("outline", "2px solid Highlight"),
            ("outline-offset", "-2px"),
        ],
    );
    out.push_str("}\n");
    writeln!(
        out,
        "@media (prefers-reduced-motion: no-preference) and (forced-colors: none) {{"
    )
    .unwrap();
    let support = [
        "(view-transition-name: list-marker)",
        "selector(::view-transition-image-pair(list-marker))",
        "(animation-timing-function: linear(0, 1))",
    ];
    writeln!(out, "@supports {} {{", support.join(" and ")).unwrap();
    rule(out, "@view-transition", &[("navigation", "auto")]);
    // Desktop keeps content live. Mobile can opt into isolated viewport snapshots.
    rule(out, ":root", &[("view-transition-name", "none")]);
    rule(
        out,
        ".list-marker",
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
            ("animation-duration", &format!("{DOCK_MS}ms")),
            ("animation-timing-function", "cubic-bezier(.2,0,0,1)"),
        ],
    );
    writeln!(out, "@media (min-width: {}rem) {{", SHELL.tablet_min_rem).unwrap();
    rail_motion(out);
    out.push_str("}\n");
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

// Solve x(u) by bisection and evaluate y(u) for the two reference curves.
fn ease(t: f64, [x1, y1, x2, y2]: [f64; 4]) -> f64 {
    if t <= 0.0 || t >= 1.0 {
        return t.clamp(0.0, 1.0);
    }
    let cubic = |u: f64, a: f64, b: f64| 3.0 * u * (1.0 - u) * ((1.0 - u) * a + u * b) + u * u * u;
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..24 {
        let u = (lo + hi) / 2.0;
        if cubic(u, x1, x2) < t {
            lo = u;
        } else {
            hi = u;
        }
    }
    cubic((lo + hi) / 2.0, y1, y2)
}

fn edges(t: f64) -> (f64, f64) {
    (
        ease(t / 0.60, [0.215, 0.61, 0.355, 1.0]),
        ease((t - 0.35) / 0.65, [0.645, 0.045, 0.355, 1.0]),
    )
}

fn rail_motion(css: &mut String) {
    // Both transparent envelopes end at the bottom of the real stroke. Extend
    // the lower one upward by a row. The UA now interpolates 16 ↔ 64 only when
    // the selection changes. A second click on the same URL can also start a
    // transition, but its constant envelope leaves no room to stretch.
    rule(
        css,
        ".list-marker",
        &[
            ("inset-block", &format!("auto calc(50% - {}px)", STROKE / 2)),
            ("margin", "0"),
            ("background", "transparent"),
        ],
    );
    rule(
        css,
        &format!(
            ".primary-nav a[href='{}'] .list-marker",
            crate::notes::SHORTS_URL
        ),
        &[("height", &format!("{EXTENT}px"))],
    );
    rule(
        css,
        ".list-marker::before",
        &[
            ("content", "''"),
            ("position", "absolute"),
            ("inset", "auto 0 0"),
            ("height", &format!("{STROKE}px")),
            ("border-radius", "inherit"),
            ("background", "var(--accent)"),
        ],
    );
    // Midpoint and edge separation are direction-independent. The browser
    // supplies direction and position; never infer a previous route.

    let mut centers = Vec::new();
    writeln!(css, "@keyframes list-stretch {{").unwrap();
    for step in 0..=20 {
        let (lead, trail) = edges(f64::from(step) / 20.0);
        centers.push(format!("{:.5}", (lead + trail) / 2.0));
        let height = f64::from(STROKE) + f64::from(STRIDE) * (lead - trail);
        rule(
            css,
            &format!("{}%", step * 5),
            &[("height", &format!("{height:.3}px"))],
        );
    }
    css.push_str("}\n");
    rule(
        css,
        GROUP,
        &[
            ("animation-duration", &format!("{RAIL_MS}ms")),
            (
                "animation-timing-function",
                &format!("linear({})", centers.join(",")),
            ),
        ],
    );
    // At a midpoint, neither edge can pass the nearest endpoint. Clamp
    // the extension to twice that distance (zero for a stationary group).
    rule(
        css,
        "::view-transition-new(list-marker)",
        &[("opacity", "0")],
    );
    let limit = format!("calc({STROKE}px + 2 * min(100% - {STROKE}px, {EXTENT}px - 100%))");
    rule(
        css,
        PAIR,
        &[
            ("background", "var(--accent)"),
            ("border-radius", "3px"),
            ("inset", "100% 0 auto"),
            (
                "transform",
                &format!("translateY(calc(-50% - {}px))", STROKE / 2),
            ),
            ("max-height", &limit),
            (
                "animation",
                &format!("list-stretch {RAIL_MS}ms linear both"),
            ),
        ],
    );
}
