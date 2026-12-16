//! Shared Imaginarium glass. Chromium can remap actual backdrop pixels using the SVG
//! filter. Engines without that capability retain the native blurred surface.
use std::{collections::BTreeMap, fmt::Write};

pub const FILTER_PATH: &str = "/reader-glass.svg";

pub fn optics() -> String {
    // The RG channels encode the normal of a rounded rectangle. A shallow
    // center preserves legibility; the bevel gathers the surrounding scene.
    let mut document = String::from(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"128\" height=\"128\"><defs>",
    );
    for (name, width, height, radius, scale) in [
        ("dock", 112, 22, 10.5, 0.10),
        ("lens", 44, 30, 13.5, 0.23),
        ("panel", 96, 52, 8., 0.054),
    ] {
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
        write!(document, r#"<filter id="{name}" x="0%" y="0%" width="100%" height="100%" primitiveUnits="objectBoundingBox" color-interpolation-filters="sRGB"><feImage href="data:image/svg+xml,{encoded}" x="0" y="0" width="1" height="1" preserveAspectRatio="none" result="normals"/><feDisplacementMap in="SourceGraphic" in2="normals" scale="{scale}" xChannelSelector="R" yChannelSelector="G"/></filter>"#).unwrap();
    }
    document.push_str("</defs></svg>");
    document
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
    system(css);
    reader_actions(css, breakpoint);
    css.push_str(
        r#"
@media (forced-colors: none) {
  .reader-glass-nav {
    --glass-x: calc(100% * (var(--glass-hot,var(--glass-selection)) + .5) / var(--nav-count));
    --glass-tint: var(--im-fixed,var(--im-lifted));
    --glass-rim: var(--im-rim);
    --glass-edge: var(--im-edge);
    --glass-gleam: var(--im-gleam);
    --glass-lens: var(--im-lens);
    --glass-selection: 0;
  }
  .reader-glass-nav > .glass-track { display: none; pointer-events: none; }
  .reader-glass-nav > a { position: relative; z-index: 2; }
  .reader-glass-nav > a:focus-visible { z-index: 3; }
"#,
    );
    // Share the lens position between vertical rails and horizontal docks.
    for slot in 1..=super::NAV_CAPACITY {
        let index = slot - 1;
        writeln!(css, "  .reader-glass-nav:has(> a:nth-of-type({slot})[aria-current]) {{ --glass-selection: {index}; }}").unwrap();
        writeln!(css, "  .reader-glass-nav:has(> a:nth-of-type({slot}):is(:active,[data-press])) {{ --glass-hot: {index}; }}").unwrap();
    }
    css.push_str("  @media (hover: hover) and (pointer: fine) {\n");
    for slot in 1..=super::NAV_CAPACITY {
        writeln!(
            css,
            "    .reader-glass-nav:has(> a:nth-of-type({slot}):hover) {{ --glass-hot: {}; }}",
            slot - 1
        )
        .unwrap();
    }
    css.push_str(
        r#"  }
  .reader-glass-nav > a:is(:active,[data-press]) > .ui-icon { scale: .89; }
  .primary-nav.reader-glass-nav > a:is(:active,[data-press])[href]:not(:focus-visible) {
    background-color: color-mix(in srgb,var(--accent) 15%,transparent);
    box-shadow: inset 0 1px 0 var(--glass-rim), inset 0 -1px 2px var(--glass-edge);
  }
  @media (prefers-reduced-motion: no-preference) {
    .reader-glass-nav > a > .ui-icon { transition: scale 350ms cubic-bezier(.22,1.5,.4,1); }
    .reader-glass-nav > a:is(:active,[data-press]) > .ui-icon { transition-duration: 100ms; }
    .reader-glass-nav > .glass-track {
      transition: translate 430ms cubic-bezier(.22,1.13,.37,1), opacity 160ms ease;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .reader-glass-nav > a:is(:active,[data-press]) > .ui-icon { scale: 1; }
  }
}
.glass-track[hidden] { display: none; }
"#,
    );
    writeln!(
        css,
        "@media (width < {breakpoint}rem) and (forced-colors: none) {{"
    )
    .unwrap();
    css.push_str(r#"
  /* Scrolling panels only cover a soft gradient. Keep their translucent
     tint, bevel and glint; reserve live sampling for the Dock and overlays. */
  #main :is(.glass-frosted,.glass-sheen,.feature-panel) {
    -webkit-backdrop-filter: none;
    backdrop-filter: none;
  }
  .masthead:has(.reader-glass-nav)::after {
    background: linear-gradient(to top, color-mix(in srgb,var(--paper) 62%,transparent),transparent);
  }
  @supports ((backdrop-filter: blur(1px)) or (-webkit-backdrop-filter: blur(1px))) {
    .primary-nav.reader-glass-nav {
      background: var(--glass-tint);
      border-color: var(--glass-edge);
      box-shadow: 0 12px 32px light-dark(rgb(43 24 36 / .17),rgb(0 0 0 / .45)), 0 3px 8px var(--glass-edge);
    }
    .reader-glass-nav::before, .reader-glass-nav::after {
      content: ''; position: absolute; inset: 0; border-radius: inherit; pointer-events: none;
    }
    .reader-glass-nav::before {
      inset: -1px; z-index: -1;
      -webkit-backdrop-filter: saturate(1.48) blur(15px);
      backdrop-filter: saturate(1.48) blur(15px);
    }
    .reader-glass-nav::after {
      z-index: 1;
      background: radial-gradient(ellipse at center top,var(--glass-gleam),transparent 69%);
      background-size: 63% 128%; background-repeat: no-repeat;
      background-position: var(--glass-pointer-x,var(--glass-x)) -22px;
      opacity: .72; box-shadow: inset 0 1px 1px var(--glass-rim), inset 0 -1px 1px var(--glass-edge);
    }
    }
  @supports selector(.reader-glass-nav:has(a)) {
    .primary-nav.reader-glass-nav:has(> a:is([aria-current],[aria-busy])) > .glass-track[hidden] {
      display: block; position: absolute; z-index: 1; inset: 4px auto 4px 4px;
      width: calc((100% - 8px) / var(--nav-count)); border-radius: 32px;
      translate: calc(100% * var(--glass-selection)) 0;
      background: linear-gradient(162deg,var(--glass-lens),color-mix(in srgb,var(--accent) 14%,transparent));
      box-shadow: inset 0 1px 0 var(--glass-rim), inset 0 -1px 2px var(--glass-edge), 0 2px 7px var(--glass-edge);
    }
    /* WebKit rounds the lens box before percentage translation. Measure
       against the entire grid so fractional cell widths never accumulate. */
    @supports (width: 1cqw) {
      .primary-nav.reader-glass-nav { container-type: inline-size; }
      .primary-nav.reader-glass-nav:has(> a:is([aria-current],[aria-busy])) > .glass-track[hidden] {
        translate: calc(100cqw * var(--glass-selection) / var(--nav-count)) 0;
      }
    }
    .reader-glass-nav:has(> a[aria-current]) > a[aria-current]:not(:active):not([data-press]) {
      background: transparent;
    }
    .reader-glass-nav .list-marker { opacity: 0; }
  }
  /* Only promote the tested Chromium rendering path. Some engines parse
     URL filters yet drop the whole backdrop chain, including the blur. */
  @supports (backdrop-filter: url("/reader-glass.svg#dock")) and (app-region: drag) {
    .reader-glass-nav::before {
      backdrop-filter: blur(8px) saturate(1.46) url("/reader-glass.svg#dock");
    }
    .primary-nav.reader-glass-nav > .glass-track[hidden] {
      backdrop-filter: url("/reader-glass.svg#lens");
    }
  }
  @media (prefers-reduced-motion: no-preference) {
    .reader-glass-nav::after { transition: background-position 330ms cubic-bezier(.2,.8,.2,1); }
  }
  @media (prefers-reduced-motion: reduce) {
    .reader-glass-nav::after { background-position: 32% -22px; }
  }
  @media (prefers-reduced-transparency: reduce), (prefers-contrast: more) {
    .primary-nav.reader-glass-nav { background: var(--surface); border-color: var(--ink); }
    .reader-glass-nav::before, .reader-glass-nav::after { display: none; }
    .reader-glass-nav > .glass-track[hidden] { backdrop-filter: none !important; }
  }
}
"#);
    writeln!(
        css,
        "@media (min-width: {breakpoint}rem) and (forced-colors: none) {{"
    )
    .unwrap();
    css.push_str(r#"
  .masthead:has(.reader-glass-nav) {
    background: linear-gradient(154deg,var(--im-rail-glint),transparent 48%),var(--im-rail);
    -webkit-backdrop-filter: blur(20px) saturate(1.3);
    backdrop-filter: blur(20px) saturate(1.3);
    box-shadow: inset -1px 0 0 light-dark(rgb(255 255 255 / .66),rgb(255 255 255 / .08)), 6px 0 28px light-dark(rgb(60 40 55 / .05),rgb(0 0 0 / .22));
  }
  @media (prefers-reduced-transparency: reduce), (prefers-contrast: more) {
    .masthead:has(.reader-glass-nav) { background: var(--rail); backdrop-filter: none; -webkit-backdrop-filter: none; }
  }
  @supports selector(.reader-glass-nav:has(a)) {
    .primary-nav.reader-glass-nav { position: relative; inset: auto; width: 100%; }
    .primary-nav.reader-glass-nav:has(> a:is([aria-current],[aria-busy])) > .glass-track[hidden] {
      display: block; position: absolute; z-index: 1; inset: 0 0 auto;
      height: calc((100% + var(--rail-gap)) / var(--nav-count) - var(--rail-gap));
      translate: 0 calc(var(--glass-selection) * (100% + var(--rail-gap)));
      border-radius: var(--rail-radius,13px);
      background: linear-gradient(145deg,var(--glass-lens),color-mix(in srgb,var(--accent) 10%,transparent));
      box-shadow: inset 0 1px 0 var(--glass-rim), inset 0 -1px 1px var(--glass-edge), 0 2px 10px var(--glass-edge);
    }
    .reader-glass-nav > a[aria-current]:not(:active):not([data-press]) { background: transparent; }
    @supports (backdrop-filter: saturate(1.2)) {
      .reader-glass-nav > .glass-track[hidden] { backdrop-filter: saturate(1.22) blur(6px); }
    }
    @supports (backdrop-filter: url("/reader-glass.svg#lens")) and (app-region: drag) {
      .reader-glass-nav > .glass-track[hidden] { backdrop-filter: blur(4px) url("/reader-glass.svg#lens"); }
    }
    .reader-glass-nav a[aria-current]::before, .reader-glass-nav .list-marker { display: none; }
    .reader-glass-nav::after {
      content: ''; pointer-events: none; position: absolute; z-index: 1; inset: 0;
      background: radial-gradient(ellipse at left center,var(--glass-gleam),transparent 71%) no-repeat;
      background-size: 90% 46%; background-position: 0 var(--glass-pointer-y,var(--glass-x));
      opacity: .38;
    }
    @media (prefers-reduced-motion: no-preference) {
      .reader-glass-nav::after { transition: background-position 350ms cubic-bezier(.2,.8,.2,1); }
    }
    @media (prefers-reduced-motion: reduce) {
      .reader-glass-nav::after { background-position: 0 0; }
    }
    @media (prefers-reduced-transparency: reduce), (prefers-contrast: more) {
      .reader-glass-nav::after { display: none; }
      .reader-glass-nav > .glass-track[hidden] { backdrop-filter: none; }
    }
  }
}
"#);
    css.push_str(
        r#"
@media (forced-colors: none) {
  /* Keep the moving lens, rim and glint, but avoid sampling scrolling text
     through a blur or displacement map on every frame of a long read.
     Open sheets still use live glass. */
  .reader-site:has(.article-layout,.shorts-layout) {
    --im-fixed: color-mix(in srgb,var(--surface) 85%,var(--im-rail));
  }
  .reader-site:has(.article-layout,.shorts-layout) .reader-glass-nav::before {
    content: none;
  }
  .reader-site:has(.article-layout,.shorts-layout) :is(
      .masthead,.reader-glass-nav > .glass-track[hidden],.dock-more,.narrow-calendar,
      .shorts-stream,.calendar-panel:not(:popover-open)) {
    -webkit-backdrop-filter: none;
    backdrop-filter: none;
  }
}
"#,
    );
}

/// Both orientations use the same native popover, even without Wasm.
/// In older browsers the two secondary links join the primary grid.
fn reader_actions(css: &mut String, breakpoint: u8) {
    css.push_str(
        r#"
.dock-more { display: none; }
.dock-actions { display: contents; }
.dock-actions > a { position: relative; z-index: 2; }
@supports selector(:popover-open) {
    .primary-nav.reader-dock[data-items] {
      --nav-count: 3;
      --split-gap: 12px;
    }
    .reader-site .dock-more { --im-layer: var(--im-fixed,var(--im-lifted)); }
    .dock-more {
      position: absolute; width: var(--more-size,var(--dock-height)); aspect-ratio: 1; border-radius: 50%;
      display: grid; place-items: center; padding: 0; color: var(--accent);
      cursor: pointer; touch-action: manipulation;
    }
    .dock-more:focus-visible { outline-offset: -4px; }
    .dock-more span, .dock-more span::before, .dock-more span::after {
      display: block; width: 5px; height: 5px; border-radius: 5px; background: currentColor;
    }
    .dock-more span::before, .dock-more span::after {
      content: ""; position: absolute; inset: 0; margin: auto; translate: -9px 0;
    }
    .dock-more span::after { translate: 9px 0; }
    .reader-dock:has(.dock-actions a[aria-current], :popover-open) .dock-more:not(:focus-visible) {
      background-color: var(--selected); outline: 1px solid var(--accent); outline-offset: -5px;
    }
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
      display: grid; gap: 2px; padding: 6px; margin: 0; border-radius: 27px;
      max-height: calc(100dvh - var(--dock-space) - env(safe-area-inset-top) - 16px);
      overflow: auto; overscroll-behavior: contain;
    }
    .reader-dock .dock-actions > a {
      display: flex; flex-direction: row; justify-content: start; gap: .75rem;
      min-block-size: 46px; padding: 7px 15px; font-size: .94rem; color: var(--ink);
    }
    .reader-dock .dock-actions .ui-icon { width: 22px; height: 22px; }
    .reader-dock .dock-actions .nav-label { display: block; }
    @media (prefers-reduced-motion: no-preference) {
      .dock-more span::before, .dock-more span::after {
        transition: width 190ms, height 190ms, translate 240ms var(--im-release), rotate 240ms var(--im-release);
      }
      .dock-more:is(:active,[data-press]) { scale: .94; }
      .dock-actions:popover-open { animation: dock-reveal 220ms var(--im-release); }
      @keyframes dock-reveal { from { opacity: 0; transform: translateY(8px) scale(.9); } }
    }
"#,
    );
    writeln!(css, "  @media (width < {breakpoint}rem) {{").unwrap();
    css.push_str(r#"
    .primary-nav.reader-dock {
      --split-width: calc(90px * var(--nav-count) + var(--split-gap) + var(--dock-height));
      --split-edge: max(var(--dock-edge),env(safe-area-inset-left),env(safe-area-inset-right),(100% - var(--split-width)) / 2);
      inset-inline: var(--split-edge) calc(var(--split-edge) + var(--split-gap) + var(--dock-height));
    }
    .dock-more { top: -1px; left: calc(100% + var(--split-gap) + 1px); }
    .dock-actions:popover-open {
      inset: auto var(--split-edge) calc(var(--dock-bottom) + var(--dock-height) + 10px) auto;
      width: min(11rem,calc(100% - var(--split-edge) * 2));
      transform-origin: calc(100% - var(--dock-height) / 2) bottom;
    }
  }
"#);
    writeln!(css, "  @media (min-width: {breakpoint}rem) {{").unwrap();
    css.push_str(
        r#"
    .primary-nav.reader-dock {
      --more-size: 44px; --rail-radius: 22px;
      position: relative; inset: auto;
      margin-block-end: calc(var(--more-size) + var(--split-gap));
      border-radius: var(--rail-radius);
      background: var(--im-pane,var(--surface));
      box-shadow: inset 0 1px 0 var(--im-rim),0 2px 10px var(--im-shadow);
    }
    .reader-dock > a { border-radius: var(--rail-radius); }
    .dock-more {
      anchor-name: --dock-more;
      top: calc(100% + var(--split-gap)); left: 50%; translate: -50% 0;
    }
    .dock-actions:popover-open {
      inset: 0 auto 0 calc(var(--rail-width) + var(--split-gap)); margin-block: auto;
      width: 11rem; transform-origin: left center;
    }
    @supports (align-self: anchor-center) {
      .dock-actions:popover-open {
        position-anchor: --dock-more; align-self: anchor-center; inset-block: auto;
        margin-block: max(8px,env(safe-area-inset-top)) max(8px,env(safe-area-inset-bottom));
      }
    }
  }
}
"#,
    );
}

/// Material tiers share one palette and edge treatment. Keep the page scene
/// in CSS so the SSR pages need no client script for their glass surfaces.
fn system(css: &mut String) {
    css.push_str(r#"
@property --im-glint-x { syntax: "<percentage>"; inherits: false; initial-value: 22%; }
@property --im-glint-strength { syntax: "<number>"; inherits: false; initial-value: .2; }

.glass-app {
  /* Glass follows the warm palette shared by the reader and Studio.
     Do not override text, accent, or paper tokens from theme.rs here. */
  --im-sky: light-dark(color-mix(in srgb,var(--accent) 14%,var(--paper)),color-mix(in srgb,var(--accent) 13%,var(--paper)));
  --im-bloom: light-dark(color-mix(in srgb,var(--selected) 68%,var(--paper)),color-mix(in srgb,var(--selected) 58%,var(--paper)));
  --im-sun: light-dark(color-mix(in srgb,var(--accent) 8%,var(--rail)),color-mix(in srgb,var(--accent) 17%,var(--rail)));
  --im-rim: light-dark(rgb(255 255 255 / .95),color-mix(in srgb,var(--accent) 25%,transparent));
  --im-edge: light-dark(color-mix(in srgb,var(--accent) 22%,transparent),rgb(0 0 0 / .70));
  --im-gleam: light-dark(rgb(255 255 255 / .99),color-mix(in srgb,var(--accent) 39%,transparent));
  --im-lens: light-dark(rgb(255 255 255 / .62),color-mix(in srgb,var(--accent) 16%,transparent));
  --im-light: light-dark(rgb(255 255 255 / .80),color-mix(in srgb,var(--accent) 12%,transparent));
  --im-rail-glint: light-dark(rgb(255 255 255 / .65),color-mix(in srgb,var(--accent) 16%,transparent));
  --im-rail: light-dark(color-mix(in srgb,var(--rail) 64%,transparent),color-mix(in srgb,var(--rail) 74%,transparent));
  --im-lifted: light-dark(color-mix(in srgb,var(--surface) 60%,transparent),color-mix(in srgb,var(--surface) 65%,transparent));
  --im-pane: light-dark(color-mix(in srgb,var(--surface) 64%,transparent),color-mix(in srgb,var(--surface) 73%,transparent));
  --im-reading: light-dark(color-mix(in srgb,var(--surface) 84%,transparent),color-mix(in srgb,var(--surface) 90%,transparent));
  --im-floating: light-dark(color-mix(in srgb,var(--surface) 83%,transparent),color-mix(in srgb,var(--surface) 88%,transparent));
  --im-control: light-dark(color-mix(in srgb,var(--surface) 64%,transparent),color-mix(in srgb,var(--surface) 78%,transparent));
  --im-shadow: light-dark(color-mix(in srgb,var(--accent) 16%,transparent),rgb(0 0 0 / .40));
  --im-shadow-deep: light-dark(color-mix(in srgb,var(--accent) 23%,transparent),rgb(0 0 0 / .55));
  --im-release: cubic-bezier(.2,1.35,.32,1);
  --im-ease: cubic-bezier(.2,.7,.2,1);
  --im-sheen: linear-gradient(146deg,var(--im-light),transparent 43%);
  --im-ambient: radial-gradient(ellipse 77% 63% at 2% 8%,var(--im-sky),transparent 76%),
        radial-gradient(ellipse 62% 52% at 86% 20%,var(--im-bloom),transparent 79%),
        radial-gradient(ellipse 77% 66% at 96% 94%,var(--im-sun),transparent 74%);
  min-height: 100vh;
}
  .reader-site :is(.site-name,.workspace-brand,.home-heading h1) { overflow-wrap: anywhere; }
  .site-footer { color: var(--muted); font-size: .875rem; padding-block: .75rem 1.5rem; }
@media (forced-colors: none) {
  /* A fixed body background can repaint the full document on every scroll.
     Keep the same viewport-sized scene independent of the scrolling content. */
  body.glass-app { background: transparent; }
  body.glass-app::before {
    content: ""; position: fixed; inset: 0; z-index: -1; pointer-events: none;
    background: var(--im-ambient), var(--paper);
  }
  html:has(> body.glass-app) { background-color: var(--paper); }
  .reader-site .home-heading {
    margin-block: 12px clamp(18px,3vw,32px);
  }
  .reader-site .home-heading h1 {
    font-size: clamp(1.64rem,4vw,2.75rem);
    line-height: 1.16;
    letter-spacing: -.055em;
    font-family: inherit;
    font-weight: 740;
  }
  .reader-site .reader-kicker {
    font-weight: 680;
    font-size: .72rem;
    letter-spacing: .16em;
    line-height: 1.5;
    text-transform: uppercase;
    color: var(--muted);
    margin-block-end: 7px;
  }
  /* Resolve the animated glint on each surface, not on the ancestor body. */
  .glass-app :is(.glass-surface,.calendar-nav a,.calendar-cell a,.narrow-calendar,.feature-read,.reader-button,
                 .reader-search button,.studio-button,.studio-live-switch button) {
    --im-glint: radial-gradient(ellipse at var(--im-local-glint-x,var(--im-glint-x)) -16%,
      color-mix(in srgb,var(--im-gleam) calc(var(--im-glint-strength) * 100%),transparent),transparent 63%);
  }
  /* Add glass-surface to a new Dioxus surface, then opt into one material:
     reading (denser text bed), frosted (soft blur), sheen (stronger blur),
     lifted (optical highlight), or floating (overlays). Reading can pair
     with frosted. Use glass-glint-track to opt into reader pointer lighting.
     Border radii, spacing and layout belong to each component. */
  .glass-app .glass-surface {
    --im-layer: var(--im-pane);
    --im-depth: 0 11px 32px var(--im-shadow), 0 2px 6px var(--im-edge);
    background-color: var(--surface);
    background-image: var(--im-glint),var(--im-sheen);
    border: 1px solid var(--im-edge);
    box-shadow: inset 0 1px 0 var(--im-rim), inset 0 -1px 1px var(--im-edge), var(--im-depth);
  }
  .reader-site .home-intro {
    border-radius: var(--panel-radius);
    padding: clamp(14px,2.4vw,30px);
  }
  .reader-site .home-short .short-preview {
    padding: 10px 14px 12px;
    margin-block-start: 10px;
  }
  .glass-app .glass-reading {
    --im-layer: var(--im-reading);
    --im-glint-strength: .14;
  }
  .glass-app .glass-lifted {
    --im-layer: var(--im-lifted);
    --im-glint-strength: .64;
    --im-depth: 0 20px 56px var(--im-shadow), 0 4px 10px var(--im-shadow);
  }
  .glass-app .glass-floating {
    --im-layer: var(--im-floating);
    --im-glint-strength: .7;
    --im-depth: 0 24px 64px var(--im-shadow-deep), 0 3px 11px var(--im-edge);
  }
  .glass-app .calendar-drawer::backdrop {
    background: light-dark(color-mix(in srgb,var(--ink) 17%,transparent),rgb(0 0 0 / .38));
    pointer-events: none;
    -webkit-backdrop-filter: blur(5px);
    backdrop-filter: blur(5px);
  }
  @media (width < 48rem) {
    .glass-app .calendar-drawer::backdrop {
      mask-image: linear-gradient(to bottom,#000 calc(100% - var(--dock-space) - 14px),
        transparent calc(100% - var(--dock-space) + 14px));
    }
  }
  .glass-app :is(.short-preview,.empty-notes,.calendar-nav,.studio-live-switch,.studio-publication-filters) {
    background-color: color-mix(in srgb,var(--im-control) 75%,transparent);
    box-shadow: inset 0 1px 0 var(--im-rim),inset 0 0 0 1px var(--im-edge);
    border-radius: 16px;
  }
  .glass-app :is(.calendar-nav a,.calendar-cell a,.narrow-calendar,.feature-read,.reader-button,
      .reader-search button,.studio-button,.studio-live-switch button) {
    --im-glint-strength: .28;
    background-image: var(--im-glint),linear-gradient(145deg,var(--im-light),transparent 78%);
  }
  .glass-app :is(.feature-read,.reader-button,.narrow-calendar,.reader-search button,
      .studio-button:not(.is-primary):not(.is-danger)) {
    border-color: var(--im-edge);
    box-shadow: inset 0 1px 0 var(--im-rim),0 2px 10px var(--im-shadow);
  }
  .glass-app :is(.feature-read,.studio-button.is-primary,.reader-search button) {
    background-image: var(--im-glint);
    --im-gleam: light-dark(rgb(255 255 255 / .31),rgb(255 255 255 / .36));
    --im-glint-strength: .48;
    box-shadow: inset 0 1px 0 rgb(255 255 255 / .4), 0 4px 12px var(--im-shadow);
  }
  .glass-app :is(.reader-search input,.studio-field input:not([type=file]),.studio-field textarea,
      .studio-field select,.studio-list-query input,.studio-list-query select) {
    background-color: var(--im-reading);
    border-color: var(--im-edge);
    box-shadow: inset 0 1px 4px var(--im-shadow), 0 1px 0 var(--im-rim);
  }
  .glass-app :is(.studio-button,.reader-search button,.narrow-calendar,.feature-read,.reader-button):not(:disabled):is(:active,[data-press]) {
    --im-glint-x: 70%;
    --im-glint-strength: .87;
  }
  @media (hover: hover) and (pointer: fine) {
    .glass-app :is(.glass-glint-track,.glass-lifted,
       .studio-button,.calendar-nav a,.feature-read,.reader-button,.reader-search button):hover {
      --im-glint-x: 77%;
      --im-glint-strength: .84;
    }
  }
  .glass-app :is(.studio-button,.reader-search button,.feature-read,.reader-button):focus-visible,
  .glass-app :is(.glass-glint-track,.glass-lifted):has(:focus-visible) {
    --im-glint-x: 64%;
    --im-glint-strength: .76;
  }
  @media (prefers-reduced-motion: no-preference) {
    .glass-app :is(.glass-glint-track,.glass-lifted) {
      transition: --im-glint-x 520ms var(--im-ease),--im-glint-strength 260ms var(--im-ease);
    }
    .glass-app :is(.studio-button,.calendar-nav a,.narrow-calendar,.feature-read,.reader-button,
        .reader-search button,.studio-live-switch button) {
      transition: scale 280ms var(--im-release),--im-glint-x 360ms var(--im-ease),
        --im-glint-strength 220ms var(--im-ease),background-color 180ms var(--im-ease);
      /* A touch press can become a scroll. Don't repaint gradients during release. */
      @media (pointer: coarse) { transition-property: scale; }
    }
    .glass-app :is(.studio-button,.narrow-calendar,.feature-read,.reader-button,
        .reader-search button,.studio-live-switch button):not(:disabled):is(:active,[data-press]) {
      scale: .968; transition-duration: 95ms;
    }
    .glass-app .studio-quick-menu[open] > .studio-quick-panel {
      transform-origin: top right;
      animation: im-surface-in 260ms var(--im-release) both;
    }
    @keyframes im-surface-in {
      from { opacity: 0; transform: translateY(-6px) scale(.97); }
      to { opacity: 1; transform: none; }
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .glass-app :is(.glass-glint-track,.glass-lifted) {
      --im-glint-x: 22%;
      --im-local-glint-x: 22% !important;
    }
  }

  @supports ((backdrop-filter: blur(1px)) or (-webkit-backdrop-filter: blur(1px))) {
    .glass-app .glass-surface {
      background-color: var(--im-layer);
    }
    .glass-app .glass-frosted {
      -webkit-backdrop-filter: blur(13px) saturate(1.22);
      backdrop-filter: blur(13px) saturate(1.22);
    }
    .glass-app :is(.glass-sheen,.glass-lifted) {
      -webkit-backdrop-filter: blur(16px) saturate(1.32);
      backdrop-filter: blur(16px) saturate(1.32);
    }
    .glass-app .glass-floating {
      -webkit-backdrop-filter: blur(26px) saturate(1.44);
      backdrop-filter: blur(26px) saturate(1.44);
    }
    .glass-app :is(.narrow-calendar,.calendar-trigger) {
      background-color: var(--im-fixed,var(--im-floating));
      -webkit-backdrop-filter: blur(15px) saturate(1.3);
      backdrop-filter: blur(15px) saturate(1.3);
    }
  }
  @supports (backdrop-filter: url("/reader-glass.svg#panel")) and (app-region: drag) {
    .glass-app .glass-lifted {
      backdrop-filter: blur(13px) saturate(1.38) url("/reader-glass.svg#panel");
    }
    .glass-app .glass-floating {
      backdrop-filter: blur(21px) saturate(1.46) url("/reader-glass.svg#panel");
    }
    .glass-app :is(.narrow-calendar,.calendar-trigger) {
      backdrop-filter: blur(11px) saturate(1.34) url("/reader-glass.svg#lens");
    }
  }
  @media (prefers-reduced-transparency: reduce), (prefers-contrast: more) {
    body.glass-app { background: var(--paper); }
    body.glass-app::before { content: none; }
    .glass-app :is(.glass-surface,.calendar-trigger,.narrow-calendar) {
      background: var(--surface);
      border-color: var(--ink);
      -webkit-backdrop-filter: none;
      backdrop-filter: none;
    }
    .glass-app .calendar-drawer::backdrop { -webkit-backdrop-filter: none; backdrop-filter: none; }
    .glass-app :is(.studio-field input:not([type=file]),.studio-field textarea,.studio-field select,
        .studio-list-query input,.studio-list-query select,.reader-search input) {
      background-color: var(--surface);
    }
  }
}
"#)
}

/// Studio uses the same scene, bevel and material tiers as the reader.
#[cfg(target_arch = "wasm32")]
pub(crate) fn studio(css: &mut String) {
    css.push_str(
        r#"
@media (forced-colors: none) {
  .studio.glass-app .studio-page-heading :is(h1,h2),
  .studio.glass-app .studio-login-panel h1 {
    letter-spacing: -.04em;
    font-weight: 720;
  }
  .studio.glass-app .studio-draft-row:not(:last-child) { border-color: var(--im-edge); }
  .studio.glass-app .studio-button.is-danger {
    border-color: color-mix(in srgb,#ab3c42 64%,var(--im-edge));
  }
}
"#,
    )
}
