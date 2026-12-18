//! Reader and Studio share the same opaque capsule, split action and moving
//! selection. Keep the old filter asset available for already-cached shells.
use super::rule;
use std::{collections::BTreeMap, fmt::Write};

pub const FILTER_PATH: &str = "/reader-glass.svg";

pub fn optics() -> String {
    // The RG channels encode the normal of a rounded rectangle. A shallow
    // center preserves legibility; the bevel gathers the surrounding scene.
    let (width, height, radius) = (96, 52, 8.);
    let mut map = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\" preserveAspectRatio=\"none\"><path fill=\"#808080\" d=\"M0 0H{width}V{height}H0z\"/>"
    );
    let mut shapes = BTreeMap::<(u8, u8), String>::new();
    for y in 0..height {
        for x in 0..width {
            let px = f64::from(x) + 0.5 - f64::from(width) / 2.;
            let py = f64::from(y) + 0.5 - f64::from(height) / 2.;
            if let Some(channels) = bend(px, py, f64::from(width), f64::from(height), radius) {
                write!(shapes.entry(channels).or_default(), "M{x} {y}h1v1h-1z").unwrap();
            }
        }
    }
    for ((red, green), path) in shapes {
        write!(
            map,
            r##"<path fill="#{red:02x}{green:02x}80" d="{path}"/>"##
        )
        .unwrap();
    }
    map.push_str("</svg>");
    let encoded = uri(&map);
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="128" height="128"><defs><filter id="panel" x="0%" y="0%" width="100%" height="100%" primitiveUnits="objectBoundingBox" color-interpolation-filters="sRGB"><feImage href="data:image/svg+xml,{encoded}" x="0" y="0" width="1" height="1" preserveAspectRatio="none" result="normals"/><feDisplacementMap in="SourceGraphic" in2="normals" scale="0.054" xChannelSelector="R" yChannelSelector="G"/></filter></defs></svg>"##
    )
}

fn bend(px: f64, py: f64, width: f64, height: f64, radius: f64) -> Option<(u8, u8)> {
    let qx = (px.abs() - (width / 2. - radius)).max(0.);
    let qy = (py.abs() - (height / 2. - radius)).max(0.);
    let length = qx.hypot(qy);
    let edge = radius - length;
    if !(0. ..5.5).contains(&edge) || length == 0. {
        return None;
    }
    let strength = 0.85 * (std::f64::consts::PI * edge / 5.5).sin().powf(0.8);
    let encode = |value: f64| (127.5 - 127.5 * strength * value / length).round() as u8;
    Some((encode(qx * px.signum()), encode(qy * py.signum())))
}

fn uri(svg: &str) -> String {
    svg.bytes().fold(String::new(), |mut escaped, b| {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            escaped.push(b as char);
        } else {
            write!(escaped, "%{b:02X}").unwrap();
        }
        escaped
    })
}

pub fn append(css: &mut String, breakpoint: &str) {
    surfaces(css);
    dock(css);
    reader_actions(css, breakpoint);
}

/// One sliding well. A native link still carries its own current and focus
/// states without :has(), motion support, or the client shell.
fn dock(css: &mut String) {
    rule(
        css,
        ".reader-glass-nav",
        &[
            ("--glass-selection", "0"),
            ("--tab-room", "calc(100% - 2 * var(--dock-pad))"),
        ],
    );
    rule(
        css,
        ".reader-glass-nav > a",
        &[
            ("position", "relative"),
            ("z-index", "2"),
            ("border-radius", "var(--pill)"),
        ],
    );
    rule(
        css,
        ".reader-glass-nav > a:focus-visible",
        &[("z-index", "3")],
    );
    rule(
        css,
        ".reader-glass-nav .ui-icon",
        &[("stroke-width", "2.15")],
    );
    rule(
        css,
        ".reader-glass-nav > a[aria-current] .ui-icon",
        &[("stroke-width", "2.45")],
    );
    rule(
        css,
        ".glass-track[hidden]",
        &[("display", "none"), ("pointer-events", "none")],
    );

    css.push_str("@media (forced-colors: none) {\n@supports selector(:has(a)) {\n");
    for slot in 1..=super::NAV_CAPACITY {
        rule(
            css,
            &format!(".reader-glass-nav:has(> a:nth-of-type({slot})[aria-current])"),
            &[("--glass-selection", &(slot - 1).to_string())],
        );
    }
    let well = ".reader-glass-nav:has(> a:is([aria-current],[aria-busy])) > .glass-track[hidden]";
    rule(
        css,
        well,
        &[
            ("display", "block"),
            ("position", "absolute"),
            ("z-index", "1"),
            ("background", "var(--accent-soft)"),
            ("border-radius", "var(--pill)"),
        ],
    );
    rule(
        css,
        ".reader-glass-nav:has(> a[aria-current]) > a[aria-current]",
        &[("background", "transparent")],
    );
    rule(
        css,
        well,
        &[
            (
                "inset",
                "var(--dock-pad) auto var(--dock-pad) var(--dock-pad)",
            ),
            ("width", "calc(var(--tab-room) / var(--nav-count))"),
            ("translate", "calc(100% * var(--glass-selection)) 0"),
        ],
    );
    // WebKit rounds the track before percentage translation. Use the
    // nav's content box so fractional column widths never accumulate.
    css.push_str("@supports (width: 1cqw) {\n");
    rule(
        css,
        ".reader-glass-nav",
        &[("container-type", "inline-size")],
    );
    rule(
        css,
        well,
        &[(
            "translate",
            "calc(100cqw * var(--glass-selection) / var(--nav-count)) 0",
        )],
    );
    css.push_str("}\n}\n}\n");
    css.push_str("@media (prefers-reduced-motion: no-preference) {\n");
    rule(
        css,
        ".reader-glass-nav > .glass-track",
        &[(
            "transition",
            "translate 320ms var(--im-release), opacity 140ms ease",
        )],
    );
    rule(
        css,
        ".reader-glass-nav > a .ui-icon",
        &[
            (
                "transform-origin",
                "var(--glass-pointer-x,50%) var(--glass-pointer-y,50%)",
            ),
            ("transition", "scale 260ms var(--im-release)"),
        ],
    );
    rule(
        css,
        ".reader-glass-nav > a:is(:active,[data-press]) .ui-icon",
        &[("scale", ".97"), ("transition-duration", "90ms")],
    );
    css.push_str("}\n");
    css.push_str("@media (forced-colors: active) {\n");
    rule(
        css,
        ".primary-nav.reader-glass-nav",
        &[("outline", "1px solid CanvasText")],
    );
    css.push_str("}\n");
}

/// A single detached destination is always a normal link, even without popovers.
fn reader_actions(css: &mut String, breakpoint: &str) {
    css.push_str(
        r#"
.primary-nav.reader-dock { --split-gap: var(--card-gap); }
.dock-more {
  position: absolute; left: calc(100% + var(--split-gap)); top: 0;
  width: var(--dock-height); aspect-ratio: 1; border-radius: 50%;
  display: grid; background: var(--dock-fill); color: var(--paper);
  box-shadow: var(--dock-shadow);
}
.primary-nav .dock-more > a[href] {
  display: grid; place-content: center; padding: 0; border-radius: inherit;
  color: inherit; background: transparent;
}
.primary-nav .dock-more > a:focus-visible { outline-color: currentColor; }
.dock-more .ui-icon { width: 26px; height: 26px; }
.dock-more:has([aria-current])::after,
.reader-dock:has(.dock-actions [aria-current]) .dock-more::after {
  content: ""; position: absolute; inset: 0 0 auto auto; width: 14px;
  aspect-ratio: 1; background: var(--caramel); border: 2px solid var(--paper);
  border-radius: 50%; pointer-events: none;
}
button.dock-more {
  anchor-name: --reader-more; place-items: center; border: 0; padding: 0; cursor: pointer;
}
button.dock-more span {
  width: 5px; height: 5px; border-radius: 50%; background: currentColor;
  box-shadow: -9px 0, 9px 0;
}
.dock-actions:popover-open {
  display: grid; position: fixed; margin: 0; padding: 6px; gap: 3px;
  inset: 96px max(136px,calc((100% - var(--page-max)) / 2 + 114px)) auto auto;
  width: 10rem; border: none; border-radius: var(--tile-radius);
  background: var(--surface); color: var(--ink); box-shadow: var(--dock-shadow);
}
.primary-nav .dock-actions a {
  flex-direction: row; gap: 12px; font-size: 1rem; min-height: 46px;
}
@supports (top: anchor(bottom)) {
  .dock-actions:popover-open {
    position-anchor: --reader-more; top: calc(anchor(bottom) + 10px); right: anchor(right);
  }
}
@supports not selector(:popover-open) {
  button.dock-more { display: none; }
  .dock-actions { display: contents; }
  .reader-site .primary-nav.reader-dock { --nav-count: 5; margin-right: 0; }
}
@media (hover: hover) { .dock-more:hover { background: var(--accent-fill); } }
"#,
    );
    writeln!(css, "@media (width < {breakpoint}) {{").unwrap();
    css.push_str(r#"
.primary-nav.reader-dock {
  --split-edge: max(var(--dock-edge),env(safe-area-inset-left),env(safe-area-inset-right),(100% - 390px) / 2);
  inset-inline: var(--split-edge) calc(var(--split-edge) + var(--split-gap) + var(--dock-height));
  max-width: none;
}
.dock-actions:popover-open {
  inset: auto var(--split-edge) calc(var(--dock-bottom) + var(--dock-height) + 10px) auto;
}
@supports (top: anchor(bottom)) {
  .dock-actions:popover-open { bottom: calc(anchor(top) + 10px); right: anchor(right); }
}
@supports not selector(:popover-open) {
  .reader-site .primary-nav.reader-dock { inset-inline: var(--split-edge); margin-inline: auto; }
}
}
"#);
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
