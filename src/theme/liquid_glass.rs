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

pub fn append(css: &mut String, breakpoint: u8) {
    surfaces(css);
    dock(css, breakpoint);
    reader_actions(css, breakpoint);
}

/// One sliding well. A native link still carries its own current and focus
/// states without :has(), motion support, or the client shell.
fn dock(css: &mut String, breakpoint: u8) {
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
    writeln!(css, "@media (width < {breakpoint}rem) {{").unwrap();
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
    css.push_str("}\n}\n");
    writeln!(css, "@media (min-width: {breakpoint}rem) {{").unwrap();
    rule(
        css,
        ".primary-nav.reader-glass-nav",
        &[
            ("position", "relative"),
            ("inset", "auto"),
            ("width", "100%"),
            ("border-radius", "calc(var(--dock-height) / 2)"),
        ],
    );
    rule(
        css,
        well,
        &[
            ("inset", "var(--dock-pad) var(--dock-pad) auto"),
            (
                "height",
                "calc((var(--tab-room) + var(--rail-gap)) / var(--nav-count) - var(--rail-gap))",
            ),
            (
                "translate",
                "0 calc(var(--glass-selection) * (100% + var(--rail-gap)))",
            ),
        ],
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

/// Reader and Studio both keep their original actions. Older engines
/// without native popovers expose secondary links directly in the grid.
fn reader_actions(css: &mut String, breakpoint: u8) {
    rule(css, ".dock-more", &[("display", "none")]);
    rule(css, ".dock-actions", &[("display", "contents")]);
    rule(
        css,
        ".dock-actions > a",
        &[("position", "relative"), ("z-index", "2")],
    );
    css.push_str("@supports selector(:popover-open) {\n");
    rule(
        css,
        ".primary-nav.reader-dock[data-items]",
        &[("--nav-count", "3"), ("--split-gap", "var(--card-gap)")],
    );
    rule(
        css,
        ".reader-dock > button.dock-more",
        &[("--more-size", "48px")],
    );
    rule(
        css,
        ".reader-glass-nav .dock-more",
        &[
            ("position", "absolute"),
            ("width", "var(--dock-height)"),
            ("aspect-ratio", "1"),
            ("border-radius", "50%"),
            ("display", "grid"),
            ("place-items", "center"),
            ("padding", "0"),
            ("background", "var(--accent-fill)"),
            ("color", "var(--accent-on-fill)"),
            ("box-shadow", "var(--dock-shadow)"),
            ("cursor", "pointer"),
            ("touch-action", "manipulation"),
        ],
    );
    rule(
        css,
        ".dock-more:focus-visible",
        &[("outline-offset", "3px")],
    );
    // Use the small accent dot only for a selected secondary destination.
    // Don't imply that an unrelated page has unread activity.
    rule(
        css,
        ".reader-dock:has(:is(.dock-actions,.dock-more) a[aria-current]) .dock-more::after",
        &[
            ("content", "''"),
            ("position", "absolute"),
            ("inset", "0 0 auto auto"),
            ("width", "14px"),
            ("aspect-ratio", "1"),
            ("border-radius", "50%"),
            ("background", "var(--caramel)"),
            ("border", "2px solid var(--paper)"),
            ("pointer-events", "none"),
        ],
    );
    css.push_str(r#"
    .dock-more span, .dock-more span::before, .dock-more span::after {
      display: block; width: 5px; height: 5px; border-radius: 5px; background: currentColor;
    }
    .dock-more span::before, .dock-more span::after {
      content: ""; position: absolute; inset: 0; margin: auto; translate: -9px 0;
    }
    .dock-more span::after { translate: 9px 0; }
    @media (forced-colors: active) {
      .dock-more span { forced-color-adjust: none; color: ButtonText; }
    }
    .reader-dock:has(:popover-open) .dock-more span { background: transparent; }
    .reader-dock:has(:popover-open) .dock-more span::before,
    .reader-dock:has(:popover-open) .dock-more span::after {
      width: 23px; height: 2.5px; translate: 0; rotate: 45deg;
    }
    .reader-dock:has(:popover-open) .dock-more span::after { rotate: -45deg; }
    .dock-actions:not(:popover-open) { display: none; }
    .dock-actions:popover-open {
      position: fixed;
      display: grid; gap: 2px; padding: var(--dock-pad); margin: 0; border-radius: var(--tile-radius);
      max-height: calc(100dvh - var(--dock-space) - env(safe-area-inset-top) - 16px);
      overflow: auto; overscroll-behavior: contain;
    }
    .reader-dock .dock-actions > a {
      display: flex; flex-direction: row; justify-content: start; gap: .75rem;
      min-block-size: 46px; padding: 7px 15px; font: 700 var(--pill-name-size)/1.2 var(--rounded); border-radius: var(--pill); color: var(--ink);
    }
    .reader-dock .dock-actions > a[aria-current] {
      background: var(--accent-soft); color: var(--accent);
    }
    @media (hover: hover) and (pointer: fine) {
      .reader-glass-nav .dock-more:hover { background: var(--accent-hover); }
      .reader-dock .dock-actions > a:not([aria-current]):hover {
        background: var(--accent-quiet); color: var(--accent);
      }
    }
    .reader-glass-nav .dock-more:is(:active,[data-press]) { background: var(--accent-hover); }
    .reader-dock .dock-actions .ui-icon { width: 22px; height: 22px; }
    .reader-dock .dock-actions .nav-label { display: block; }
    @media (prefers-reduced-motion: no-preference) {
      .dock-more span::before, .dock-more span::after {
        transition: width 190ms, height 190ms, translate 240ms var(--im-release), rotate 240ms var(--im-release);
      }
      .dock-actions:popover-open { animation: dock-reveal 220ms var(--im-release); }
      @keyframes dock-reveal { from { opacity: 0; transform: translateY(8px) scale(.9); } }
    }
"#,
    );
    writeln!(css, "@media (width < {breakpoint}rem) {{").unwrap();
    rule(
        css,
        ".primary-nav.reader-dock",
        &[
            (
                "--split-width",
                "calc(96px * var(--nav-count) + var(--split-gap) + var(--dock-height))",
            ),
            (
                "--split-edge",
                "max(var(--dock-edge),env(safe-area-inset-left),env(safe-area-inset-right),(100% - var(--split-width)) / 2)",
            ),
            (
                "inset-inline",
                "var(--split-edge) calc(var(--split-edge) + var(--split-gap) + var(--dock-height))",
            ),
            ("max-width", "none"),
        ],
    );
    rule(
        css,
        ".dock-more",
        &[("top", "0"), ("left", "calc(100% + var(--split-gap))")],
    );
    // Center the smaller action in the original slot. The primary
    // tabs and their safe-area anchors do not move.
    rule(
        css,
        ".reader-dock > button.dock-more",
        &[
            ("width", "var(--more-size)"),
            ("top", "calc((var(--dock-height) - var(--more-size)) / 2)"),
            (
                "left",
                "calc(100% + var(--split-gap) + (var(--dock-height) - var(--more-size)) / 2)",
            ),
        ],
    );
    rule(
        css,
        ".dock-actions:popover-open",
        &[
            (
                "inset",
                "auto var(--split-edge) calc(var(--dock-bottom) + var(--dock-height) + var(--split-gap)) auto",
            ),
            ("width", "min(11rem,calc(100% - var(--split-edge) * 2))"),
            (
                "transform-origin",
                "calc(100% - var(--dock-height) / 2) bottom",
            ),
        ],
    );
    css.push_str("}\n");
    writeln!(css, "@media (min-width: {breakpoint}rem) {{").unwrap();
    rule(
        css,
        ".primary-nav.reader-dock",
        &[
            ("position", "relative"),
            ("inset", "auto"),
            (
                "margin-block-end",
                "calc(var(--dock-height) + var(--split-gap))",
            ),
        ],
    );
    rule(
        css,
        ".reader-glass-nav .dock-more",
        &[
            ("anchor-name", "--dock-more"),
            ("top", "calc(100% + var(--split-gap))"),
            ("width", "min(100%,var(--dock-height))"),
            ("left", "50%"),
            ("translate", "-50% 0"),
        ],
    );
    rule(
        css,
        ".reader-dock > button.dock-more",
        &[
            ("width", "min(100%,var(--more-size))"),
            (
                "top",
                "calc(100% + var(--split-gap) + (var(--dock-height) - var(--more-size)) / 2)",
            ),
            ("box-shadow", "none"),
        ],
    );
    rule(
        css,
        ".dock-actions:popover-open",
        &[
            (
                "inset",
                "0 auto 0 calc(var(--rail-width) + var(--split-gap))",
            ),
            ("margin-block", "auto"),
            ("width", "11rem"),
            ("transform-origin", "left center"),
        ],
    );
    css.push_str("@media (min-height: 30rem) {\n@supports (align-self: anchor-center) {\n");
    rule(
        css,
        ".dock-actions:popover-open",
        &[
            ("position-anchor", "--dock-more"),
            ("align-self", "anchor-center"),
            ("inset-block", "auto"),
            (
                "margin-block",
                "max(8px,env(safe-area-inset-top)) max(8px,env(safe-area-inset-bottom))",
            ),
        ],
    );
    css.push_str("}\n}\n}\n}\n");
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

/// Studio has one direct settings link in the detached disc instead of
/// Reader's two-item More popover. Both use the shared navigation component.
#[cfg(target_arch = "wasm32")]
pub(crate) fn studio(css: &mut String) {
    css.push_str("@supports not selector(:popover-open) {\n");
    rule(css, ".studio-nav .dock-more", &[("display", "contents")]);
    css.push_str("}\n@supports selector(:popover-open) {\n");
    rule(
        css,
        ".studio-nav .dock-more > a[href]",
        &[
            ("display", "grid"),
            ("place-content", "center"),
            ("place-self", "stretch"),
            ("min-block-size", "0"),
            ("width", "auto"),
            ("padding", "0"),
            ("border-radius", "50%"),
            ("color", "inherit"),
            ("background", "transparent"),
        ],
    );
    rule(
        css,
        ".studio-nav .dock-more > a:focus-visible",
        &[("outline-color", "currentColor")],
    );
    rule(
        css,
        ".studio-nav .dock-more > a .ui-icon",
        &[("width", "26px"), ("height", "26px")],
    );
    css.push_str("}\n");
}
