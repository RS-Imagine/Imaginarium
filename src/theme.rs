pub(crate) mod liquid_glass;
pub use liquid_glass::{FILTER_PATH as GLASS_FILTER_PATH, optics as glass_optics};
use std::fmt::{Display, Write};

mod list_marker;
pub use list_marker::{LIST_MARKER_PATH, list_marker_stylesheet};

#[derive(Clone, Copy)]
struct Color(u8, u8, u8);

impl Display for Color {
    fn fmt(&self, output: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(output, "#{:02x}{:02x}{:02x}", self.0, self.1, self.2)
    }
}

struct Elevation {
    color: Color,
    panel_opacity: f32,
    dock_opacity: f32,
}

struct Palette {
    paper: Color,
    surface: Color,
    rail: Color,
    ink: Color,
    muted: Color,
    accent: Color,
    on_accent: Color,
    line: Color,
    wash: Color,
    selected: Color,
    elevation: Elevation,
}

const LIGHT: Palette = Palette {
    paper: Color(250, 246, 240),
    surface: Color(255, 254, 252),
    rail: Color(243, 235, 225),
    ink: Color(43, 32, 25),
    muted: Color(107, 88, 73),
    accent: Color(111, 68, 42),
    on_accent: Color(255, 251, 245),
    line: Color(234, 223, 212),
    wash: Color(244, 236, 226),
    selected: Color(231, 217, 200),
    elevation: Elevation {
        color: Color(88, 58, 35),
        panel_opacity: 0.07,
        dock_opacity: 0.14,
    },
};
const DARK: Palette = Palette {
    paper: Color(23, 19, 16),
    surface: Color(35, 27, 22),
    rail: Color(52, 39, 31),
    ink: Color(247, 236, 225),
    muted: Color(207, 184, 163),
    accent: Color(240, 185, 144),
    on_accent: Color(64, 38, 23),
    line: Color(73, 55, 44),
    wash: Color(54, 40, 32),
    selected: Color(79, 57, 43),
    elevation: Elevation {
        color: Color(0, 0, 0),
        panel_opacity: 0.28,
        dock_opacity: 0.44,
    },
};

struct Shell {
    tablet_min_rem: u8,
    context_min_rem: u8,
    full_rail_min_rem: u8,
    compact_rail_px: u16,
    full_rail_px: u16,
    compact_context_px: u16,
    full_context_px: u16,
    full_gap_px: u8,
    mobile_header_px: u8,
    desktop_header_px: u8,
    dock_height_px: u8,
    dock_target_px: u8,
    dock_edge_px: u8,
    dock_offset_px: u8,
}

const SHELL: Shell = Shell {
    tablet_min_rem: 48,
    context_min_rem: 64,
    full_rail_min_rem: 80,
    compact_rail_px: 56,
    full_rail_px: 220,
    compact_context_px: 260,
    full_context_px: 304,
    full_gap_px: 22,
    mobile_header_px: 76,
    desktop_header_px: 80,
    dock_height_px: 62,
    dock_target_px: 52,
    dock_edge_px: 21,
    dock_offset_px: 21,
};

const TAP_TARGET_PX: u16 = 44;
const RAIL_GAP_PX: u16 = 4;
const DISPLAY_FACE: &str = "'Noto Serif CJK SC', 'Songti SC', 'Noto Serif SC', 'SimSun', serif";
const READING_FACE: &str = "var(--reading-override, var(--display-face))";
const BODY_FACE: &str =
    "system-ui, 'PingFang SC', 'Microsoft YaHei', 'Noto Sans CJK SC', sans-serif";

pub fn stylesheet() -> String {
    let mut css = String::new();
    palettes(&mut css, ":root", &LIGHT, &DARK);

    // Only editorial content uses this token. The brand, navigation, metadata
    // and editor controls retain their original faces in either mode.
    rule(&mut css, ":root", &[("--display-face", DISPLAY_FACE)]);
    rule(
        &mut css,
        "[data-reading-font=sans]",
        &[("--reading-override", BODY_FACE)],
    );
    shell_styles(&mut css);
    reading_link_surfaces(&mut css);
    reader_feedback(&mut css);
    page_styles(&mut css);
    article_index_styles(&mut css);
    markdown_styles(&mut css);
    article_styles(&mut css);
    note_styles(&mut css);
    rule(
        &mut css,
        ".reader-search",
        &[
            ("display", "grid"),
            ("gap", "8px"),
            ("margin-block-start", "18px"),
        ],
    );
    rule(
        &mut css,
        ".reader-search div",
        &[
            ("display", "grid"),
            ("grid-template-columns", "minmax(0,1fr) auto"),
            ("gap", "8px"),
        ],
    );
    rule(
        &mut css,
        ".reader-search input, .reader-search button",
        &[
            ("min-width", "0"),
            ("font", "inherit"),
            ("font-size", "1rem"),
            ("padding", "0 14px"),
            ("border", "1px solid var(--line)"),
            ("border-radius", "12px"),
            ("background", "var(--surface)"),
            ("color", "var(--ink)"),
            ("min-height", &format!("{TAP_TARGET_PX}px")),
        ],
    );
    rule(
        &mut css,
        ".reader-search button",
        &[
            ("background", "var(--accent)"),
            ("color", "var(--surface)"),
            ("cursor", "pointer"),
        ],
    );
    rule(
        &mut css,
        ".reader-search :focus-visible",
        &[
            ("outline", "2px solid var(--accent)"),
            ("outline-offset", "2px"),
        ],
    );

    writeln!(css, "@media (width < {}rem) {{", SHELL.tablet_min_rem).unwrap();
    rule(
        &mut css,
        ".article-link p",
        &[
            ("display", "-webkit-box"),
            ("-webkit-box-orient", "vertical"),
            ("-webkit-line-clamp", "2"),
            ("overflow", "hidden"),
        ],
    );
    css.push_str("}\n");

    writeln!(css, "@media (min-width: {}rem) {{", SHELL.tablet_min_rem).unwrap();
    desktop_navigation(&mut css);
    rule(
        &mut css,
        ".home .page-heading h1",
        &[("font-size", "1.25rem")],
    );
    rule(&mut css, ".feature-title", &[("font-size", "2.125rem")]);
    rule(&mut css, ".article-link h3", &[("font-size", "1.25rem")]);
    css.push_str("}\n");

    writeln!(css, "@media (min-width: {}rem) {{", SHELL.context_min_rem).unwrap();
    rule(
        &mut css,
        ":root",
        &[
            ("--context", &format!("{}px", SHELL.compact_context_px)),
            ("--column-gap", "18px"),
        ],
    );
    rule(
        &mut css,
        ".reader-columns",
        &[("grid-template-columns", "minmax(0, 1fr) var(--context)")],
    );
    rule(
        &mut css,
        ".home-columns",
        &[
            ("grid-template-areas", "'writing intro' 'writing updates'"),
            ("grid-template-rows", "auto 1fr"),
        ],
    );
    rule(&mut css, ".home-writing", &[("grid-area", "writing")]);
    rule(&mut css, ".home-context", &[("grid-area", "updates")]);
    rule(&mut css, ".home-heading", &[("margin-block-end", "16px")]);
    rule(
        &mut css,
        ".home-intro",
        &[
            ("grid-area", "intro"),
            ("background", "var(--surface)"),
            ("border", "1px solid var(--line)"),
            ("border-radius", "var(--panel-radius)"),
            ("padding", "var(--inset)"),
            ("box-shadow", "var(--panel-shadow)"),
        ],
    );
    rule(
        &mut css,
        ".home-intro h2",
        &[("display", "block"), ("font-size", "1.0625rem")],
    );
    rule(
        &mut css,
        ".home-intro .page-summary",
        &[
            ("font-family", READING_FACE),
            ("line-height", "1.75"),
            ("font-size", ".9375rem"),
            ("margin-block-start", ".5rem"),
        ],
    );
    rule(
        &mut css,
        ".context-first > .reader-context",
        &[("grid-area", "1 / 2")],
    );
    rule(
        &mut css,
        ".context-first > .shorts-stream",
        &[("grid-area", "1 / 1")],
    );
    rule(
        &mut css,
        ".shorts-calendar-preview",
        &[("display", "block")],
    );
    rule(
        &mut css,
        ".narrow-calendar, .compact-contents",
        &[("display", "none")],
    );
    rule(&mut css, ".article-reading", &[("padding", "30px")]);
    rule(&mut css, ".outline-jump", &[("display", "inline-flex")]);
    rule(&mut css, ".article-context", &[("display", "grid")]);
    rule(&mut css, ".calendar-day", &[("min-block-size", "0")]);
    css.push_str("}\n");

    writeln!(
        css,
        "@media (min-width: {}rem) and (min-height: 520px) {{",
        SHELL.context_min_rem
    )
    .unwrap();
    rule(
        &mut css,
        ".article-context",
        &[
            ("position", "sticky"),
            ("inset-block-start", "24px"),
            (
                "max-block-size",
                "calc(100dvh - var(--header-height) - 24px)",
            ),
            ("display", "flex"),
            ("flex-direction", "column"),
            ("align-items", "stretch"),
        ],
    );
    rule(
        &mut css,
        ".article-context .contents",
        &[
            ("display", "flex"),
            ("flex-direction", "column"),
            ("min-block-size", "0"),
        ],
    );
    rule(
        &mut css,
        ".article-context .contents h2",
        &[("flex", "none")],
    );
    rule(
        &mut css,
        ".article-context .contents ul",
        &[("max-block-size", "none")],
    );
    rule(
        &mut css,
        ".article-info",
        &[
            ("flex", "none"),
            ("max-block-size", "35dvh"),
            ("overflow-y", "auto"),
        ],
    );
    rule(
        &mut css,
        ".shorts-calendar-preview",
        &[("position", "sticky"), ("inset-block-start", "24px")],
    );
    css.push_str("}\n");

    // Give the space released by the compact rail to the gutters, not the text.
    writeln!(
        css,
        "@media ({}rem <= width < {}rem) {{",
        SHELL.tablet_min_rem, SHELL.full_rail_min_rem
    )
    .unwrap();
    rule(
        &mut css,
        ":root",
        &[("--gutter", "calc(clamp(16px, 2vw, 32px) + 10px)")],
    );
    css.push_str("}\n");
    writeln!(css, "@media (min-width: {}rem) {{", SHELL.full_rail_min_rem).unwrap();
    rule(
        &mut css,
        ":root",
        &[
            ("--rail-width", &format!("{}px", SHELL.full_rail_px)),
            ("--context", &format!("{}px", SHELL.full_context_px)),
            ("--column-gap", &format!("{}px", SHELL.full_gap_px)),
        ],
    );
    rule(
        &mut css,
        ".sidebar-intro, .wordmark .site-name, .primary-nav .nav-label",
        &[("display", "block")],
    );
    rule(
        &mut css,
        ".masthead .wordmark, .primary-nav a",
        &[("justify-content", "flex-start")],
    );
    rule(&mut css, ".masthead", &[("padding-inline", "8px")]);
    rule(
        &mut css,
        ".masthead .wordmark, .primary-nav a",
        &[("padding-inline", "12px")],
    );
    rule(
        &mut css,
        ".primary-nav .nav-label",
        &[
            ("white-space", "nowrap"),
            ("text-overflow", "ellipsis"),
            ("line-height", "1.4"),
            ("text-align", "start"),
        ],
    );
    rule(&mut css, ".feature-title", &[("font-size", "2.25rem")]);
    rule(&mut css, ".article-reading", &[("padding", "38px 42px")]);
    css.push_str("}\n");

    css.push_str("@media (prefers-reduced-motion: no-preference) {\n");
    rule(
        &mut css,
        ".return-link, .feature-read, .primary-nav a",
        &[("transition", "background-color 140ms ease")],
    );
    css.push_str("}\n");
    liquid_glass::append(&mut css, SHELL.tablet_min_rem);
    // The CloudInk adapter shares palette and components, but keeps the
    // original reader's header and compact right rail.
    css.push_str(r#"
.reader-site.legacy-reader .workspace-header {
  display:flex; justify-content:space-between; gap: .6rem;
}
.reader-site.legacy-reader main.frame { padding-block-start:0; }
.legacy-header-actions {
  display:flex; align-items:center; gap:.5rem; flex:none;
}
.legacy-preview-pill {
  color:var(--muted); font-size:.75rem; white-space:nowrap;
  padding:.25rem .5rem; border:1px solid var(--line); border-radius:1rem;
}
.legacy-reader .legacy-welcome { margin-block:0 clamp(14px,2vw,22px); }
.legacy-reader .legacy-welcome h1 { font-size:1.25rem; line-height:1.45; }
.legacy-reader .legacy-welcome p { margin-block:.2rem 0; }
.legacy-reader .legacy-columns { align-items:start; }
.legacy-reader .legacy-main-stack, .legacy-reader .legacy-context { min-width:0; }
.legacy-reader .legacy-profile { padding:var(--inset); }
.legacy-reader .legacy-profile-heading { display:flex; gap:.8rem; align-items:center; min-width:0; }
.legacy-reader .legacy-profile-heading > div { min-width:0; overflow-wrap:anywhere; }
.legacy-reader .legacy-profile-avatar { width:52px; height:52px; border-radius:50%; object-fit:cover; flex:none; }
.legacy-reader .legacy-profile .return-link { margin-block-start:.75rem; }
.legacy-reader .short-preview-link { overflow-wrap:anywhere; line-height:1.7; }
.legacy-reader .short-preview { padding-block:.75rem; margin-block:.25rem; }
.legacy-reader .panel-heading { flex-wrap:wrap; }
.legacy-reader .legacy-list-heading { margin-block-end:1rem; align-items:baseline; }
.legacy-reader .legacy-author-filters { display:flex; flex-wrap:wrap; align-items:center; gap:.4rem; margin-block:0 1rem; }
.legacy-reader .legacy-author-filters > * { padding:.35rem .65rem; border:1px solid var(--line); border-radius:1rem; }
.legacy-reader .legacy-author-filters [aria-current] { background:var(--selected); }
.legacy-reader .legacy-shorts .shorts-results > .article-reading {
  padding:1.2rem 0; border:0; border-block-end:1px solid var(--line);
  border-radius:0; background:transparent; box-shadow:none;
  backdrop-filter:none; -webkit-backdrop-filter:none;
}
.legacy-reader .legacy-shorts .article-prose { font-size:1rem; line-height:1.8; min-width:0; }
.legacy-reader .legacy-shorts .article-prose p { margin-block:.3em; }
.legacy-reader .legacy-shorts .note-header { margin-block-end:.6rem; }
.legacy-reader .legacy-shorts .note-header h2 { font-size:.875rem; }
.legacy-reader .primary-nav.reader-glass-nav > .glass-track { display:none !important; }
.legacy-reader .primary-nav.reader-glass-nav > a[aria-current]:not(:active):not([data-press]) {
  background:var(--selected); background-color:color-mix(in srgb,var(--ink) 10%,transparent);
}
.legacy-reader .primary-nav.reader-glass-nav > a[aria-current]:focus-visible { outline:2px solid var(--accent); outline-offset:-3px; }
@media (width < 48rem) {
  .legacy-reader .primary-nav.reader-glass-nav { grid-template-columns:repeat(5,minmax(0,1fr)); }
  .legacy-reader .primary-nav.reader-glass-nav > a { min-width:0; padding-inline:.125rem; }
}
.legacy-reader :is(.article-link,.feature-title,.article-prose,.byline) { overflow-wrap:anywhere; }
.legacy-reader .legacy-header-actions .return-link { margin:0; white-space:nowrap; }
@media (prefers-reduced-motion: no-preference) {
  html[data-cloudink-shell-ready] main[data-reader-view] { view-transition-name:cloudink-main; }
  html[data-cloudink-shell-ready]::view-transition { pointer-events:none; }
  html[data-cloudink-shell-ready]::view-transition-group(root),
  html[data-cloudink-shell-ready]::view-transition-group(cloudink-main) { animation:none; }
  html[data-cloudink-shell-ready]::view-transition-old(root) { animation:none; opacity:0; }
  html[data-cloudink-shell-ready]::view-transition-new(root) { animation:none; }
  html[data-cloudink-shell-ready]::view-transition-old(cloudink-main) { animation:cloudink-old-view 180ms ease-out both; }
  html[data-cloudink-shell-ready]::view-transition-new(cloudink-main) { animation:cloudink-new-view 180ms ease-out both; }
}
@keyframes cloudink-old-view { from { opacity:1; } to { opacity:0; } }
@keyframes cloudink-new-view { from { opacity:0; } to { opacity:1; } }

@media (width < 40rem) {
  .legacy-reader .legacy-welcome { margin-inline:0; }
  .legacy-reader .legacy-preview-pill { padding-inline:.35rem; }
}
"#);
    css
}

fn reader_feedback(css: &mut String) {
    rule(
        css,
        "#view-status:not(:empty),#cloudink-view-status:not(:empty)",
        &[
            ("position", "fixed"),
            ("inset-block-start", "max(8px, env(safe-area-inset-top))"),
            ("inset-inline-end", "var(--gutter)"),
            ("z-index", "3"),
            ("max-inline-size", "55vw"),
            ("padding", "6px 12px"),
            ("border-radius", "14px"),
            ("background", "var(--surface)"),
            ("color", "var(--ink)"),
            ("box-shadow", "var(--dock-shadow)"),
            ("pointer-events", "none"),
        ],
    );
    // Chromium paints a square highlight on top of the rounded link. Leave
    // forced colors and all links outside the public navigation alone.
    css.push_str("@media (any-pointer: coarse) and (forced-colors: none) {\n");
    rule(
        css,
        ".primary-nav a",
        &[("-webkit-tap-highlight-color", "transparent")],
    );
    rule(
        css,
        ".primary-nav a:not([aria-current]):hover",
        &[("background", "transparent"), ("color", "var(--muted)")],
    );
    rule(
        css,
        ".primary-nav a:is(:active, [data-press])[href]",
        &[
            ("box-shadow", "inset 0 0 0 2px var(--accent)"),
            ("background-color", "var(--selected)"),
            ("color", "var(--accent)"),
            ("transition", "none"),
        ],
    );
    css.push_str("}\n");
}

// Keep feedback on real links. Note text, dates and any independent links
// stay outside the title target. Borrow horizontal room from the panel inset.
fn reading_link_surfaces(css: &mut String) {
    let article = ".shorts-stream > .article-list > li > a.article-link";
    let short = ".shorts-stream .note-group .note-title > a.tap-link";
    let links = format!(":is({article}, {short})");
    rule(
        css,
        &links,
        &[
            ("margin-inline", "-8px"),
            ("padding-inline", "8px"),
            ("border-radius", "12px"),
            ("outline-offset", "-3px"),
            (
                "background-color",
                "color-mix(in srgb, var(--wash) 32%, var(--surface))",
            ),
        ],
    );
    // Preserve the separator's pixel in layout; the tonal surfaces separate rows.
    css.push_str("@supports (background: color-mix(in srgb, red, blue)) {\n");
    rule(
        css,
        ".shorts-stream > .article-list > li + li",
        &[("border-top-color", "transparent")],
    );
    css.push_str("}\n");
    // The transparent edges and padding together retain the original 24px.
    rule(
        css,
        article,
        &[
            ("border-block", "6px solid transparent"),
            ("padding-block", "18px"),
            ("background-clip", "padding-box"),
            ("border-radius", "18px"),
        ],
    );
    rule(css, short, &[("max-inline-size", "calc(100% + 16px)")]);
    css.push_str("@media (hover: hover) and (pointer: fine) {\n");
    rule(
        css,
        &format!("{links}:hover"),
        &[("background-color", "var(--wash)")],
    );
    css.push_str("@media (prefers-reduced-motion: no-preference) and (forced-colors: none) {\n");
    rule(
        css,
        &links,
        &[("transition", "background-color 180ms ease-out")],
    );
    rule(
        css,
        &format!("{links}:active"),
        &[("transition-duration", "40ms")],
    );
    css.push_str("}\n}\n");
    // Keep the existing global 3px outline and never animate the focus cue.
    rule(
        css,
        &format!("{links}:focus-visible"),
        &[("background-color", "var(--wash)"), ("transition", "none")],
    );
    rule(
        css,
        &format!("{links}:active"),
        &[("background-color", "var(--selected)")],
    );
    css.push_str("@media (hover: none), (pointer: coarse) {\n");
    rule(
        css,
        &format!("{article}:hover:not(:active):not(:focus-visible) h2"),
        &[("color", "inherit"), ("text-decoration", "none")],
    );
    css.push_str("}\n");
}

fn shell_styles(css: &mut String) {
    rule(
        css,
        ":root",
        &[
            ("--gutter", "clamp(16px, 2vw, 32px)"),
            ("--inset", "clamp(20px, 2.4vw, 32px)"),
            ("--panel-radius", "32px"),
            ("--stack-gap", "20px"),
            ("--column-gap", "16px"),
            ("--header-height", &format!("{}px", SHELL.mobile_header_px)),
            // Four 52px targets, 4px padding and a 1px border on each side.
            // Reserve one extra label line for the calendar and final link.
            (
                "--dock-height",
                &format!("max({}px, calc(45px + 1rem))", SHELL.dock_height_px),
            ),
            (
                "--dock-bottom",
                "max(var(--dock-offset), env(safe-area-inset-bottom))",
            ),
            ("--dock-target", &format!("{}px", SHELL.dock_target_px)),
            ("--dock-edge", &format!("{}px", SHELL.dock_edge_px)),
            ("--dock-offset", &format!("{}px", SHELL.dock_offset_px)),
            (
                "--dock-space",
                "calc(var(--dock-height) + var(--dock-bottom) + 1rem + 16px)",
            ),
            ("scroll-padding-block-end", "var(--dock-space)"),
        ],
    );
    rule(css, "*", &[("box-sizing", "border-box")]);
    rule(
        css,
        "body",
        &[
            ("margin", "0"),
            ("background", "var(--paper)"),
            ("color", "var(--ink)"),
            ("font-family", BODY_FACE),
            ("font-size", "14px"),
            ("line-height", "1.5"),
            ("overflow-wrap", "anywhere"),
        ],
    );
    rule(css, "h1, h2, h3, p", &[("margin", "0")]);
    rule(
        css,
        "a",
        &[
            ("color", "var(--accent)"),
            ("text-underline-offset", ".22em"),
        ],
    );
    rule(
        css,
        ":focus-visible",
        &[
            ("outline", "3px solid var(--accent)"),
            ("outline-offset", "3px"),
        ],
    );
    rule(
        css,
        ".tap-link, .skip-link",
        &[
            ("display", "inline-flex"),
            ("align-items", "center"),
            ("min-block-size", &format!("{TAP_TARGET_PX}px")),
        ],
    );
    rule(
        css,
        ".skip-link",
        &[
            ("position", "fixed"),
            ("top", ".75rem"),
            ("left", "1rem"),
            ("z-index", "5"),
            ("border-radius", ".75rem"),
            ("background", "var(--surface)"),
            ("padding-inline", "1rem"),
            ("transform", "translateY(-200%)"),
        ],
    );
    rule(css, ".skip-link:focus", &[("transform", "none")]);
    rule(
        css,
        ".frame",
        &[
            ("max-width", "1880px"),
            ("margin-inline", "auto"),
            ("min-width", "0"),
            (
                "padding-inline",
                "max(var(--gutter), env(safe-area-inset-left)) max(var(--gutter), env(safe-area-inset-right))",
            ),
        ],
    );
    rule(
        css,
        "main.frame",
        &[("padding-bottom", "calc(var(--dock-space) + 12px)")],
    );
    rule(
        css,
        ".workspace-header",
        &[
            ("display", "flex"),
            ("align-items", "center"),
            (
                "min-block-size",
                "calc(var(--header-height) + env(safe-area-inset-top))",
            ),
            ("padding-top", "env(safe-area-inset-top)"),
        ],
    );
    rule(
        css,
        ".workspace-brand",
        &[
            ("font-size", "1.5rem"),
            ("font-weight", "700"),
            ("letter-spacing", "-.025em"),
            ("color", "var(--ink)"),
            ("text-decoration", "none"),
        ],
    );
    rule(
        css,
        ".masthead .wordmark, .sidebar-intro",
        &[("display", "none")],
    );
    rule(
        css,
        ".wordmark",
        &[
            ("gap", ".6rem"),
            ("color", "var(--ink)"),
            ("text-decoration", "none"),
            ("font-weight", "700"),
        ],
    );
    rule(
        css,
        ".brand-mark",
        &[
            ("display", "grid"),
            ("place-items", "center"),
            ("width", "26px"),
            ("height", "26px"),
            ("border-radius", ".6rem"),
            ("background", "var(--surface)"),
            ("color", "var(--accent)"),
            ("font-family", DISPLAY_FACE),
            ("font-weight", "700"),
            ("flex", "none"),
        ],
    );
    rule(
        css,
        ".masthead::after",
        &[
            ("content", "''"),
            ("position", "fixed"),
            ("inset", "auto 0 0"),
            ("height", "calc(var(--dock-space) - 1rem)"),
            (
                "background",
                "linear-gradient(to bottom, transparent, var(--paper) 60%)",
            ),
            ("pointer-events", "none"),
            ("z-index", "3"),
        ],
    );
    rule(
        css,
        ".primary-nav",
        &[
            ("display", "grid"),
            ("grid-template-columns", "repeat(4, minmax(0, 1fr))"),
            ("position", "fixed"),
            ("bottom", "var(--dock-bottom)"),
            (
                "inset-inline",
                "max(var(--dock-edge), env(safe-area-inset-left)) max(var(--dock-edge), env(safe-area-inset-right))",
            ),
            ("max-width", "360px"),
            ("margin-inline", "auto"),
            ("min-block-size", "var(--dock-height)"),
            ("background", "var(--surface)"),
            ("border", "1px solid var(--line)"),
            ("border-radius", "40px"),
            ("box-shadow", "var(--dock-shadow)"),
            ("padding", "4px"),
            ("z-index", "4"),
        ],
    );
    rule(
        css,
        ".primary-nav a",
        &[
            ("flex-direction", "column"),
            ("justify-content", "center"),
            ("justify-self", "center"),
            ("width", "100%"),
            ("min-block-size", "var(--dock-target)"),
            ("padding", "3px 1px"),
            ("gap", "1px"),
            ("border-radius", "28px"),
            ("text-decoration", "none"),
            ("font-size", ".75rem"),
            ("line-height", "1.3"),
            ("color", "var(--muted)"),
        ],
    );
    rule(
        css,
        ".ui-icon",
        &[
            ("display", "block"),
            ("width", "22px"),
            ("height", "22px"),
            ("flex", "none"),
        ],
    );
    rule(
        css,
        ".primary-nav .ui-icon",
        &[("width", "28px"), ("height", "28px")],
    );
    rule(
        css,
        ".primary-nav .nav-label",
        &[
            ("max-width", "100%"),
            ("min-width", "0"),
            ("line-height", "1rem"),
            ("text-align", "center"),
            ("overflow", "hidden"),
            ("display", "-webkit-box"),
            ("-webkit-box-orient", "vertical"),
            ("-webkit-line-clamp", "2"),
        ],
    );
    rule(
        css,
        ".primary-nav a:hover",
        &[("background", "var(--wash)"), ("color", "var(--accent)")],
    );
    rule(
        css,
        ".primary-nav a[aria-current]",
        &[
            ("background", "var(--wash)"),
            // Match the composited list marker on routes without its stylesheet.
            (
                "background-color",
                "color-mix(in srgb, var(--accent) 14%, transparent)",
            ),
            ("color", "var(--accent)"),
            ("font-weight", "600"),
        ],
    );
    rule(
        css,
        ".primary-nav a:focus-visible",
        &[("outline-offset", "-3px")],
    );
    css.push_str("@media (forced-colors: active) {\n");
    rule(
        css,
        ".primary-nav a[aria-current]:not(:focus-visible)",
        &[
            ("outline", "2px solid Highlight"),
            ("outline-offset", "-2px"),
        ],
    );
    css.push_str("}\n");
}

fn desktop_navigation(css: &mut String) {
    rule(
        css,
        ":root",
        &[
            ("--rail-width", &format!("{}px", SHELL.compact_rail_px)),
            ("--header-height", &format!("{}px", SHELL.desktop_header_px)),
            ("--dock-space", "0px"),
            ("scrollbar-gutter", "stable"),
        ],
    );
    rule(
        css,
        "body",
        &[("padding-inline-start", "var(--rail-width)")],
    );
    rule(css, "main.frame", &[("padding-bottom", "24px")]);
    rule(
        css,
        ".masthead",
        &[
            ("display", "flex"),
            ("flex-direction", "column"),
            ("position", "fixed"),
            ("inset", "0 auto 0 0"),
            ("width", "var(--rail-width)"),
            ("overflow-y", "auto"),
            ("scrollbar-width", "thin"),
            ("padding", "18px 4px 24px"),
            ("background", "var(--rail)"),
            ("border-inline-end", "1px solid var(--line)"),
        ],
    );
    rule(css, ".masthead::after", &[("display", "none")]);
    rule(
        css,
        ".masthead .wordmark",
        &[
            ("display", "inline-flex"),
            ("justify-content", "center"),
            ("padding-inline", "6px"),
        ],
    );
    rule(
        css,
        ".wordmark .site-name, .primary-nav .nav-label",
        &[("display", "none")],
    );
    rule(
        css,
        ".sidebar-intro",
        &[
            ("margin-top", "auto"),
            ("padding", "16px 12px 48px"),
            ("font-size", ".75rem"),
            ("color", "var(--muted)"),
        ],
    );
    rule(
        css,
        ".primary-nav",
        &[
            ("position", "static"),
            ("grid-template-columns", "minmax(0, 1fr)"),
            ("padding", "0"),
            ("margin", "14px 0 0"),
            ("min-block-size", "0"),
            ("gap", &format!("{RAIL_GAP_PX}px")),
            ("background", "transparent"),
            ("border", "0"),
            ("box-shadow", "none"),
        ],
    );
    rule(
        css,
        ".primary-nav a",
        &[
            ("position", "relative"),
            ("flex-direction", "row"),
            ("justify-content", "center"),
            ("padding-inline", "6px"),
            ("gap", "12px"),
            ("font-size", ".9375rem"),
            ("min-block-size", &format!("{TAP_TARGET_PX}px")),
            ("border-radius", "10px"),
        ],
    );
    rule(
        css,
        ".primary-nav .ui-icon",
        &[("width", "24px"), ("height", "24px")],
    );
    rule(
        css,
        ".primary-nav a[aria-current]",
        &[
            ("background", "var(--selected)"),
            (
                "background-color",
                "color-mix(in srgb, var(--ink) 8%, transparent)",
            ),
        ],
    );
    rule(
        css,
        ".primary-nav a[aria-current]::before",
        &[
            ("content", "''"),
            ("position", "absolute"),
            ("inset-inline-start", "0"),
            ("inset-block", "14px"),
            ("width", "3px"),
            ("border-radius", "3px"),
            ("background", "var(--accent)"),
        ],
    );
}

fn page_styles(css: &mut String) {
    rule(
        css,
        ".reader-columns, .reader-stack",
        &[
            ("display", "grid"),
            ("grid-template-columns", "minmax(0, 1fr)"),
            ("align-items", "start"),
            ("align-content", "start"),
            ("min-width", "0"),
        ],
    );
    rule(css, ".reader-columns", &[("gap", "var(--column-gap)")]);
    rule(css, ".reader-stack", &[("gap", "var(--stack-gap)")]);
    rule(
        css,
        ".panel",
        &[
            ("background", "var(--surface)"),
            ("border", "1px solid var(--line)"),
            ("border-radius", "var(--panel-radius)"),
            ("box-shadow", "var(--panel-shadow)"),
            ("padding", "var(--inset)"),
            ("min-width", "0"),
        ],
    );
    rule(css, ".page-heading", &[("margin-block", "0 16px")]);
    rule(
        css,
        ".page-heading h1, .panel-heading h1",
        &[
            ("font-size", "1.625rem"),
            ("line-height", "1.5"),
            ("letter-spacing", "-.025em"),
        ],
    );
    rule(
        css,
        ".page-summary",
        &[
            ("color", "var(--muted)"),
            ("margin-top", "4px"),
            ("font-size", ".875rem"),
            ("max-width", "44em"),
        ],
    );
    rule(
        css,
        ".home .page-heading h1",
        &[
            ("font-family", READING_FACE),
            ("font-size", "1.0625rem"),
            ("line-height", "1.6"),
        ],
    );
    rule(
        css,
        ".home .page-summary",
        &[
            ("margin-block-start", "0"),
            ("font-size", ".8125rem"),
            ("line-height", "1.5"),
        ],
    );
    rule(css, ".home-heading", &[("margin-block-end", "4px")]);
    rule(css, ".home-intro h2", &[("display", "none")]);
    rule(
        css,
        ".about-entry",
        &[
            ("gap", "6px"),
            ("font-size", ".8125rem"),
            ("font-weight", "600"),
            ("text-decoration", "none"),
        ],
    );
    rule(
        css,
        ".about-entry:hover",
        &[("text-decoration", "underline")],
    );
    rule(
        css,
        ".about-entry .ui-icon",
        &[("width", "16px"), ("height", "16px")],
    );
    rule(
        css,
        ".section-label",
        &[
            ("font-size", ".8125rem"),
            ("font-weight", "600"),
            ("color", "var(--accent)"),
        ],
    );
    rule(
        css,
        ".panel-heading",
        &[
            ("display", "flex"),
            ("align-items", "baseline"),
            ("justify-content", "space-between"),
            ("flex-wrap", "wrap"),
            ("gap", "0 12px"),
            ("padding-bottom", "8px"),
            ("border-bottom", "1px solid var(--line)"),
        ],
    );
    rule(css, ".panel-heading h2", &[("font-size", "1.0625rem")]);
    rule(
        css,
        ".panel-heading a",
        &[("font-size", ".75rem"), ("text-decoration", "none")],
    );
    rule(
        css,
        ".panel-heading a:hover",
        &[("text-decoration", "underline")],
    );
    rule(
        css,
        ".item-count",
        &[
            ("color", "var(--muted)"),
            ("font-size", ".75rem"),
            ("font-variant-numeric", "tabular-nums"),
        ],
    );

    rule(
        css,
        ".feature-kicker",
        &[
            ("display", "flex"),
            ("align-items", "center"),
            ("gap", "7px"),
            ("font-size", ".75rem"),
        ],
    );
    rule(
        css,
        ".feature-kicker .ui-icon, .calendar-title .ui-icon",
        &[("width", "16px"), ("height", "16px")],
    );
    rule(
        css,
        ".feature-title",
        &[
            ("font-family", READING_FACE),
            ("font-size", "1.625rem"),
            ("line-height", "1.35"),
            ("margin-top", "12px"),
            ("text-wrap", "balance"),
        ],
    );
    rule(
        css,
        ".feature-title a",
        &[("color", "var(--ink)"), ("text-decoration", "none")],
    );
    rule(
        css,
        ".feature-title a:hover",
        &[("text-decoration", "underline"), ("color", "var(--accent)")],
    );
    rule(
        css,
        ".feature-summary",
        &[
            ("max-width", "52ch"),
            ("font-family", READING_FACE),
            ("font-size", ".9375rem"),
            ("line-height", "1.75"),
            ("color", "var(--muted)"),
            ("margin-block", "12px 16px"),
        ],
    );
    rule(
        css,
        ".feature-read",
        &[
            ("gap", "8px"),
            ("border-radius", "24px"),
            ("margin-top", "20px"),
            ("padding-inline", "16px"),
            ("font-size", ".8125rem"),
            ("font-weight", "600"),
            ("text-decoration", "none"),
            ("background", "var(--accent)"),
            ("color", "var(--on-accent)"),
        ],
    );
    rule(
        css,
        ".feature-read:hover",
        &[(
            "background",
            "color-mix(in srgb, var(--accent) 92%, var(--ink))",
        )],
    );

    rule(css, ".more-articles", &[("padding-bottom", "12px")]);
    rule(
        css,
        ".article-list, .article-archive-list, .contents ul",
        &[("list-style", "none"), ("padding", "0"), ("margin", "0")],
    );
    rule(
        css,
        ".article-list li + li, .short-preview + .short-preview",
        &[("border-top", "1px solid var(--line)")],
    );
    rule(
        css,
        ".article-link",
        &[
            ("display", "grid"),
            ("grid-template-columns", "minmax(0, 1fr) auto"),
            ("gap", "6px 12px"),
            ("padding-block", "24px"),
            ("min-block-size", &format!("{TAP_TARGET_PX}px")),
            ("text-decoration", "none"),
            ("color", "var(--ink)"),
        ],
    );
    article_link_title(css, "h3");
    rule(css, ".article-card-details", &[("grid-column", "1 / -1")]);
    rule(
        css,
        ".article-link p",
        &[
            ("color", "var(--muted)"),
            ("font-size", ".8125rem"),
            ("line-height", "1.75"),
            ("max-width", "54em"),
        ],
    );
    rule(
        css,
        ".article-card-details .byline",
        &[("margin-top", "8px")],
    );
    rule(
        css,
        ".article-arrow",
        &[
            ("grid-area", "1 / 2"),
            ("color", "var(--accent)"),
            ("font-size", "1.125rem"),
        ],
    );
    rule(css, ".short-preview", &[("padding-block", "14px")]);
    rule(css, ".short-preview:last-child", &[("padding-bottom", "0")]);
    rule(
        css,
        ".short-preview-link",
        &[
            ("display", "grid"),
            ("align-content", "center"),
            ("gap", "4px"),
            ("line-height", "1.7"),
            ("margin-top", "4px"),
            ("color", "var(--ink)"),
            ("text-decoration", "none"),
        ],
    );
    rule(
        css,
        ".short-preview-link:hover",
        &[("text-decoration", "underline")],
    );
    rule(
        css,
        ".short-preview-link strong",
        &[("font-size", ".875rem")],
    );
    rule(
        css,
        ".context-link",
        &[
            ("gap", ".6rem"),
            ("padding", "14px 20px"),
            ("text-decoration", "none"),
            ("font-size", ".8125rem"),
            ("font-weight", "600"),
        ],
    );
    rule(
        css,
        ".context-link .ui-icon",
        &[("width", "18px"), ("height", "18px")],
    );
    rule(
        css,
        ".context-link span:last-child",
        &[("margin-inline-start", "auto")],
    );
    rule(css, ".context-link:hover", &[("background", "var(--wash)")]);

    rule(
        css,
        ".byline, .author-list",
        &[
            ("display", "flex"),
            ("align-items", "center"),
            ("flex-wrap", "wrap"),
        ],
    );
    rule(
        css,
        ".byline",
        &[
            ("gap", "4px 12px"),
            ("color", "var(--muted)"),
            ("font-size", ".75rem"),
            ("font-variant-numeric", "tabular-nums"),
        ],
    );
    rule(css, ".byline time", &[("white-space", "nowrap")]);
    rule(css, ".author-list", &[("gap", "4px 6px")]);
    rule(
        css,
        ".author-chip",
        &[
            ("padding", "2px 8px"),
            ("border", "1px solid var(--line)"),
            ("border-radius", "100vmax"),
            ("line-height", "1.5"),
            ("overflow-wrap", "anywhere"),
        ],
    );
    rule(css, ".example-label", &[("color", "var(--muted)")]);
    rule(
        css,
        ".return-link",
        &[
            ("gap", ".5rem"),
            ("border-radius", "14px"),
            ("padding-inline", "14px"),
            ("background", "var(--wash)"),
            ("text-decoration", "none"),
        ],
    );
    rule(
        css,
        ".return-link:hover",
        &[("background", "var(--selected)")],
    );
}

fn article_index_styles(css: &mut String) {
    rule(css, ".article-index", &[("max-inline-size", "54rem")]);
    rule(
        css,
        ".article-index .panel-heading",
        &[("padding-block-end", "0"), ("border-block-end", "0")],
    );
    rule(
        css,
        ".article-index-empty",
        &[("margin-block-start", "16px"), ("color", "var(--muted)")],
    );
    rule(css, ".article-month", &[("margin-block-start", "26px")]);
    rule(
        css,
        ".article-month h2",
        &[("font-size", "1.125rem"), ("margin-block-end", "8px")],
    );
    rule(
        css,
        ".article-archive-list > li",
        &[("border-block-end", "1px solid var(--line)")],
    );
    rule(
        css,
        ".article-archive-link",
        &[
            ("display", "grid"),
            ("grid-template-columns", "5ch minmax(0, 1fr)"),
            ("align-items", "baseline"),
            ("gap", "10px"),
            ("padding-block", "13px"),
            ("min-block-size", &format!("{TAP_TARGET_PX}px")),
            ("text-decoration", "none"),
            ("color", "var(--ink)"),
        ],
    );
    rule(
        css,
        ".article-archive-link time",
        &[
            ("color", "var(--muted)"),
            ("font-size", ".75rem"),
            ("font-variant-numeric", "tabular-nums"),
            ("white-space", "nowrap"),
        ],
    );
    rule(
        css,
        ".article-archive-link h3",
        &[
            ("font-family", READING_FACE),
            ("font-size", "1rem"),
            ("font-weight", "600"),
            ("line-height", "1.5"),
            ("overflow-wrap", "anywhere"),
        ],
    );
    rule(
        css,
        ".article-archive-link .byline",
        &[("margin-block-start", "4px")],
    );
    rule(
        css,
        ".article-archive-link:is(:hover, :focus-visible) h3",
        &[("text-decoration", "underline"), ("color", "var(--accent)")],
    );
    rule(
        css,
        ".article-archive-link:focus-visible",
        &[("outline-offset", "-3px")],
    );
}

pub fn article_link_title(css: &mut String, tag: &str) {
    rule(
        css,
        &format!(".article-link:is(:hover, :focus-visible) {tag}"),
        &[("text-decoration", "underline"), ("color", "var(--accent)")],
    );
    rule(
        css,
        &format!(".article-link {tag}"),
        &[
            ("font-family", READING_FACE),
            ("font-size", "1.0625rem"),
            ("line-height", "1.55"),
        ],
    );
}

fn article_styles(css: &mut String) {
    rule(
        css,
        ".article-reading",
        &[("padding", "28px clamp(18px, 5.65vw, 22px)")],
    );
    rule(
        css,
        ".article-inner",
        &[("max-inline-size", "45rem"), ("margin-inline", "auto")],
    );
    rule(
        css,
        ".article-reading.about-reading",
        &[("padding-block", "clamp(44px, 3.6vw, 51px)")],
    );
    rule(
        css,
        ".about-reading .prose",
        &[("margin-block-start", "24px")],
    );
    rule(
        css,
        ".about-reading li + li",
        &[("margin-block-start", ".6em")],
    );
    rule(
        css,
        ".site-context .page-summary",
        &[("font-family", READING_FACE), ("line-height", "1.75")],
    );
    rule(
        css,
        ".read-back",
        &[
            ("gap", ".375rem"),
            ("font-size", ".8125rem"),
            ("text-decoration", "none"),
            ("color", "var(--muted)"),
        ],
    );
    rule(
        css,
        ".read-back:hover",
        &[("color", "var(--accent)"), ("text-decoration", "underline")],
    );
    rule(
        css,
        ".article-headline",
        &[
            (
                "padding-block",
                "clamp(1.5rem, 2vw, 1.75rem) clamp(1.375rem, 2vw, 1.625rem)",
            ),
            ("margin-block-end", "clamp(1.375rem, 2vw, 1.75rem)"),
            ("border-bottom", "1px solid var(--line)"),
        ],
    );
    rule(
        css,
        ".article-headline h1, .about-reading h1",
        &[
            ("font-family", READING_FACE),
            ("font-size", "clamp(1.6875rem, 2.85vw, 2.125rem)"),
            ("font-weight", "600"),
            ("line-height", "1.5"),
            ("letter-spacing", "-.025em"),
            ("overflow-wrap", "anywhere"),
            ("text-wrap", "balance"),
        ],
    );
    rule(css, ".about-reading h1", &[("font-size", "1.8125rem")]);
    rule(
        css,
        ".article-deck",
        &[
            ("margin-block-start", "clamp(.75rem, 1.2vw, 1.0625rem)"),
            ("font-family", READING_FACE),
            ("font-size", "1.125rem"),
            ("line-height", "1.7"),
            ("color", "var(--muted)"),
        ],
    );
    rule(
        css,
        ".article-headline .byline",
        &[
            ("margin-block-start", "clamp(.875rem, 1.6vw, 1.4375rem)"),
            ("row-gap", "8px"),
        ],
    );
    rule(
        css,
        ".article-headline .author-list",
        &[("display", "contents")],
    );
    rule(
        css,
        ".author-credit",
        &[
            ("display", "inline-flex"),
            ("align-items", "center"),
            ("gap", "8px"),
            ("min-inline-size", "0"),
            ("max-inline-size", "100%"),
        ],
    );
    rule(
        css,
        ".author-credit .author-chip",
        &[("min-inline-size", "0")],
    );
    rule(
        css,
        ".author-initial",
        &[
            ("display", "inline-grid"),
            ("place-items", "center"),
            ("inline-size", "26px"),
            ("block-size", "26px"),
            ("flex", "none"),
            ("border-radius", "50%"),
            ("background", "var(--selected)"),
            ("color", "var(--accent)"),
            ("font-weight", "600"),
            ("overflow", "hidden"),
        ],
    );
    rule(
        css,
        ".prose",
        &[
            ("min-width", "0"),
            ("font-family", READING_FACE),
            ("line-height", "1.95"),
            ("font-size", "1.0625rem"),
        ],
    );
    rule(
        css,
        ".prose h2",
        &[
            ("font-size", "1.35em"),
            ("margin-bottom", ".7rem"),
            ("scroll-margin-top", "1rem"),
        ],
    );
    rule(
        css,
        ".article-prose p",
        &[
            ("text-align", "justify"),
            ("text-justify", "inter-ideograph"),
            ("text-align-last", "start"),
            ("text-wrap", "pretty"),
        ],
    );
    rule(
        css,
        ".article-prose > p + p",
        &[("margin-block-start", "1.35em")],
    );
    rule(
        css,
        ".article-prose > :is(h2, h3, h4, h5, h6)",
        &[
            ("font-weight", "600"),
            ("line-height", "1.55"),
            ("scroll-margin-top", "1.5rem"),
        ],
    );
    rule(css, ".article-prose > h2", &[("font-size", "1.4em")]);
    rule(css, ".article-prose > h3", &[("font-size", "1.25em")]);
    rule(
        css,
        ".article-prose > h2:not(:first-child)",
        &[("margin-block-start", "clamp(2.125rem, 3vw, 2.5rem)")],
    );
    rule(
        css,
        ".article-prose > h3:not(:first-child)",
        &[
            ("margin-block-start", "1.5em"),
            ("margin-block-end", ".7em"),
        ],
    );
    rule(
        css,
        ".article-footer",
        &[
            ("border-top", "1px solid var(--line)"),
            ("margin-top", "2rem"),
            ("padding-top", "1rem"),
        ],
    );
    rule(css, ".compact-contents", &[("margin-block-start", "18px")]);
    rule(
        css,
        ".compact-contents summary",
        &[
            ("gap", "8px"),
            ("padding-inline", "14px"),
            ("border-radius", "999px"),
            ("border", "1px solid var(--line)"),
            ("background", "var(--wash)"),
            ("color", "var(--accent)"),
            ("cursor", "pointer"),
        ],
    );
    rule(
        css,
        ".compact-contents summary::-webkit-details-marker",
        &[("display", "none")],
    );
    rule(
        css,
        ".compact-contents summary::after",
        &[("content", "'›'"), ("font-size", "1.15rem")],
    );
    rule(
        css,
        ".compact-contents[open] summary::after",
        &[("transform", "rotate(90deg)")],
    );
    rule(
        css,
        ".compact-contents .ui-icon",
        &[("width", "16px"), ("height", "16px")],
    );
    rule(
        css,
        ".compact-contents[open] ul",
        &[
            ("margin-block-start", "6px"),
            // Keep the disclosure inline and let scrolling chain to the article.
            ("max-block-size", "32vh"),
            ("max-block-size", "max(9rem, 32dvh)"),
            ("overflow-y", "auto"),
            ("scroll-padding-block", "6px"),
            ("background", "var(--wash)"),
            ("border-radius", "12px"),
        ],
    );
    rule(
        css,
        ".compact-contents a[data-heading-level='2']",
        &[("font-weight", "650"), ("color", "var(--ink)")],
    );
    rule(
        css,
        ".contents ul",
        &[
            ("display", "grid"),
            ("grid-template-columns", "minmax(0, 1fr)"),
            ("gap", "4px"),
            ("list-style", "none"),
            ("margin", "0"),
            ("padding", "0"),
        ],
    );
    rule(
        css,
        ".contents a",
        &[
            ("width", "100%"),
            ("padding-inline", "12px"),
            ("border-radius", "10px"),
            ("font-size", ".8125rem"),
            ("text-decoration", "none"),
            ("color", "var(--muted)"),
        ],
    );
    rule(
        css,
        ".contents a:not([data-heading-level='2'])",
        &[("padding-inline-start", "24px")],
    );
    rule(
        css,
        ".contents a:focus-visible",
        &[("outline-offset", "-3px")],
    );
    rule(
        css,
        ".contents a:hover",
        &[("background", "var(--wash)"), ("color", "var(--accent)")],
    );
    rule(
        css,
        ".article-context, .outline-jump",
        &[("display", "none")],
    );
    rule(
        css,
        ".article-context .contents ul",
        &[
            ("max-block-size", "55dvh"),
            ("overflow-y", "auto"),
            ("scrollbar-width", "thin"),
            ("scroll-padding-block", "6px"),
            ("padding-inline-end", "4px"),
        ],
    );
    rule(
        css,
        ".article-context .contents a",
        &[
            ("line-height", "1.55"),
            ("padding-block", "6px"),
            ("overflow-wrap", "anywhere"),
        ],
    );
    rule(
        css,
        ".article-context .contents a[data-heading-level='2']",
        &[
            ("font-weight", "650"),
            ("color", "var(--ink)"),
            ("font-size", ".9375rem"),
        ],
    );
    for level in 3..=6 {
        rule(
            css,
            &format!(".article-context .contents a[data-heading-level='{level}']"),
            &[("padding-inline-start", &format!("{}px", 12 * (level - 1)))],
        );
    }
    rule(
        css,
        ".article-context .contents a:is(:hover, :focus-visible)",
        &[("background", "var(--wash)"), ("color", "var(--accent)")],
    );
    rule(css, ".article-context .panel", &[("padding", "24px")]);
    rule(
        css,
        ".article-context h2",
        &[
            ("font-size", ".9375rem"),
            ("font-weight", "600"),
            ("margin-bottom", "12px"),
        ],
    );
    rule(
        css,
        ".article-info dl",
        &[
            ("display", "grid"),
            ("gap", "12px"),
            ("margin", "0"),
            ("font-size", ".8125rem"),
        ],
    );
    rule(
        css,
        ".article-info dl div",
        &[
            ("display", "grid"),
            ("grid-template-columns", "max-content minmax(0, 1fr)"),
            ("align-items", "baseline"),
            ("gap", "12px"),
        ],
    );
    rule(css, ".article-info dt", &[("color", "var(--muted)")]);
    rule(
        css,
        ".article-info dd",
        &[("margin", "0"), ("text-align", "end")],
    );
}

fn markdown_styles(css: &mut String) {
    rule(
        css,
        ".markdown-body > * + *",
        &[("margin-block-start", "1.1em")],
    );
    rule(
        css,
        ".markdown-body > h2:not(:first-child), .markdown-body > h3",
        &[
            ("margin-block-start", "1.75em"),
            ("scroll-margin-top", "1rem"),
        ],
    );
    rule(
        css,
        ".markdown-body img",
        &[
            ("display", "block"),
            ("max-width", "100%"),
            ("height", "auto"),
            ("border-radius", ".5rem"),
        ],
    );
    rule(
        css,
        ".markdown-body blockquote",
        &[
            ("margin-inline", "0"),
            ("border-inline-start", "3px solid var(--accent)"),
            ("padding-inline-start", "1rem"),
            ("color", "var(--muted)"),
        ],
    );
    rule(
        css,
        ".markdown-body ul, .markdown-body ol",
        &[("padding-inline-start", "1.65em")],
    );
    rule(
        css,
        ".markdown-body table",
        &[
            ("width", "100%"),
            ("border-collapse", "collapse"),
            ("table-layout", "fixed"),
        ],
    );
    rule(
        css,
        ".markdown-body th, .markdown-body td",
        &[
            ("border", "1px solid var(--line)"),
            ("padding", ".35rem .6rem"),
        ],
    );
    rule(css, ".markdown-body th", &[("background", "var(--wash)")]);
    rule(
        css,
        ".markdown-body pre",
        &[
            ("background", "var(--wash)"),
            ("border", "1px solid var(--line)"),
            ("border-radius", ".5rem"),
            ("padding", ".8rem 1rem"),
            ("white-space", "pre-wrap"),
            ("overflow-wrap", "anywhere"),
            ("line-height", "1.65"),
        ],
    );
    rule(css, ".markdown-body code", &[("font-size", ".92em")]);
    rule(
        css,
        ".markdown-body :not(pre) > code",
        &[("background", "var(--wash)"), ("padding-inline", ".2em")],
    );
    rule(
        css,
        ".language-rust .keyword, .language-rust .storage",
        &[("color", "var(--accent)"), ("font-weight", "700")],
    );
    rule(
        css,
        ".language-rust .string, .language-rust .comment",
        &[("color", "var(--muted)")],
    );
}

// A nonmodal calendar keeps the dock usable. Reserve the extra label line
// already accounted for by the shell and leave overflow inside the sheet.
fn mobile_calendar(css: &mut String) {
    writeln!(css, "@media (width < {}rem) {{", SHELL.tablet_min_rem).unwrap();
    rule(css, ".calendar-fallback", &[("display", "none")]);
    rule(css, ".calendar-trigger", &[("display", "inline-flex")]);
    let drawer = ".calendar-drawer";
    let open = ".calendar-drawer:popover-open";
    rule(
        css,
        drawer,
        &[
            (
                "--sheet-side",
                "max(12px, env(safe-area-inset-left), env(safe-area-inset-right))",
            ),
            ("--sheet-bottom", "calc(var(--dock-space) - 6px)"),
            ("inset", "auto 0 var(--sheet-bottom)"),
            (
                "inline-size",
                "min(30rem, calc(100% - 2 * var(--sheet-side)))",
            ),
            (
                "max-block-size",
                "min(85dvh, 36rem, calc(100dvh - var(--sheet-bottom) - env(safe-area-inset-top) - 10px))",
            ),
            ("border-radius", "24px"),
            ("box-shadow", "var(--dock-shadow)"),
        ],
    );
    rule(
        css,
        ".calendar-panel.calendar-drawer",
        &[("padding", "10px 12px 14px")],
    );
    rule(
        css,
        ".calendar-drawer .calendar-title",
        &[("font-size", "1rem")],
    );
    rule(
        css,
        ".calendar-drawer .calendar-nav",
        &[
            ("background", "var(--wash)"),
            ("border-radius", "14px"),
            ("margin-top", "6px"),
        ],
    );
    rule(
        css,
        ".calendar-drawer .timeline-intro",
        &[("font-size", ".75rem"), ("line-height", "1.5")],
    );
    rule(
        css,
        ".calendar-drawer::backdrop",
        &[("background", "rgb(0 0 0 / .25)")],
    );
    // Both discrete transitions are needed to keep the native top layer
    // through exit. Without them, use the browser's instant open and close.
    css.push_str("@media (prefers-reduced-motion: no-preference) and (forced-colors: none) {\n");
    css.push_str("@supports (overlay: auto) and (transition-behavior: allow-discrete) {\n");
    let closed = [("opacity", "0"), ("transform", "translateY(16px)")];
    rule(css, drawer, &closed);
    rule(
        css,
        drawer,
        &[
            (
                "transition-property",
                "opacity, transform, display, overlay",
            ),
            ("transition-duration", "180ms"),
            ("transition-timing-function", "ease-in"),
            ("transition-behavior", "allow-discrete"),
            ("pointer-events", "none"),
        ],
    );
    rule(
        css,
        open,
        &[
            ("opacity", "1"),
            ("transform", "translateY(0)"),
            ("transition-duration", "240ms"),
            ("transition-timing-function", "ease-out"),
            ("pointer-events", "auto"),
        ],
    );
    css.push_str("@starting-style {\n");
    rule(css, open, &closed);
    css.push_str("}\n}\n}\n}\n");
}

fn note_styles(css: &mut String) {
    rule(css, ".shorts-calendar-preview", &[("display", "none")]);
    rule(
        css,
        ".calendar-trigger, .calendar-drawer",
        &[("display", "none")],
    );
    rule(
        css,
        ".timeline-actions",
        &[
            ("display", "flex"),
            ("align-items", "center"),
            ("gap", "10px"),
        ],
    );
    rule(
        css,
        ".timeline-intro",
        &[
            ("margin-top", "10px"),
            ("color", "var(--muted)"),
            ("font-size", ".8125rem"),
        ],
    );
    rule(
        css,
        ".narrow-calendar",
        &[
            ("justify-content", "center"),
            ("inline-size", &format!("{TAP_TARGET_PX}px")),
            ("flex", "none"),
            ("border", "1px solid var(--line)"),
            ("border-radius", "50%"),
            ("background", "var(--surface)"),
            ("color", "var(--accent)"),
            ("padding", "0"),
            ("cursor", "pointer"),
            ("text-decoration", "none"),
        ],
    );
    rule(
        css,
        ".narrow-calendar:is(:hover, :focus-visible)",
        &[("background", "var(--wash)")],
    );
    rule(
        css,
        ".narrow-calendar:active",
        &[("background", "var(--selected)")],
    );
    rule(
        css,
        ".narrow-calendar .ui-icon",
        &[("width", "20px"), ("height", "20px")],
    );
    writeln!(css, "@media (width < {}rem) {{", SHELL.tablet_min_rem).unwrap();
    rule(
        css,
        ".narrow-calendar",
        &[
            ("position", "fixed"),
            (
                "inset-inline-end",
                "max(var(--dock-edge), env(safe-area-inset-right))",
            ),
            ("inset-block-end", "calc(var(--dock-space) - 6px)"),
            ("box-shadow", "var(--dock-shadow)"),
            ("z-index", "4"),
        ],
    );
    rule(
        css,
        "html:has(.narrow-calendar)",
        &[
            ("--shorts-dock-clearance", "calc(var(--dock-space) + 52px)"),
            ("scroll-padding-block-end", "var(--shorts-dock-clearance)"),
        ],
    );
    rule(
        css,
        "body:has(.narrow-calendar) .masthead::after",
        &[
            ("height", "var(--shorts-dock-clearance)"),
            (
                "background",
                "linear-gradient(to bottom, transparent, var(--paper) 12px)",
            ),
        ],
    );
    rule(
        css,
        "main.frame:has(.narrow-calendar)",
        &[("padding-bottom", "var(--shorts-dock-clearance)")],
    );
    css.push_str("}\n");

    writeln!(css, "@media (width < {}rem) {{", SHELL.context_min_rem).unwrap();
    css.push_str("@supports selector(:popover-open) {\n");
    rule(
        css,
        ".timeline-actions .calendar-fallback",
        &[("display", "none")],
    );
    rule(
        css,
        ".timeline-actions .calendar-trigger",
        &[("display", "inline-flex")],
    );
    rule(
        css,
        ".calendar-drawer",
        &[
            ("position", "fixed"),
            (
                "inset",
                "auto 0 calc(var(--dock-edge) + env(safe-area-inset-bottom))",
            ),
            ("margin", "0 auto"),
            (
                "inline-size",
                "min(30rem, calc(100% - 2 * var(--dock-edge)))",
            ),
            ("max-block-size", "min(80dvh, 36rem)"),
            ("overflow-y", "auto"),
            ("overscroll-behavior", "contain"),
            ("color", "var(--ink)"),
        ],
    );
    rule(
        css,
        ".calendar-drawer::backdrop",
        &[("background", "rgb(0 0 0 / .35)")],
    );
    rule(
        css,
        ".calendar-drawer:popover-open",
        &[("display", "block")],
    );
    mobile_calendar(css);
    rule(
        css,
        ".calendar-close",
        &[
            ("border", "0"),
            ("border-radius", "999px"),
            ("padding-inline", "12px"),
            ("background", "var(--wash)"),
            ("color", "var(--accent)"),
            ("font", "inherit"),
            ("cursor", "pointer"),
        ],
    );
    css.push_str("}\n}\n");

    rule(
        css,
        ".note-group:has(> .note-day)",
        &[("padding-block-start", "18px")],
    );
    rule(
        css,
        ".note-card + .note-card",
        &[("border-top", "1px solid var(--line)")],
    );
    rule(
        css,
        ".note-day",
        &[
            ("display", "flex"),
            ("align-items", "center"),
            ("gap", "12px"),
            ("font-size", ".875rem"),
            ("font-weight", "600"),
            ("color", "var(--muted)"),
            ("font-variant-numeric", "tabular-nums"),
        ],
    );
    rule(
        css,
        ".note-day::after",
        &[
            ("content", "''"),
            ("flex", "1"),
            ("border-top", "1px solid var(--line)"),
        ],
    );
    rule(
        css,
        ".note-card",
        &[
            ("padding-block", "10px 16px"),
            ("scroll-margin-top", "16px"),
        ],
    );
    rule(
        css,
        ".note-card:target",
        &[
            ("outline", "2px solid var(--accent)"),
            ("outline-offset", "5px"),
            ("border-radius", "8px"),
        ],
    );
    rule(css, ".note-header", &[("margin-bottom", "8px")]);
    rule(
        css,
        ".note-header .author-chip",
        &[
            ("border", "0"),
            ("padding", "0"),
            ("font-size", ".875rem"),
            ("font-weight", "600"),
            ("color", "var(--ink)"),
        ],
    );
    rule(
        css,
        ".note-header .author-list",
        &[("column-gap", "10px"), ("max-inline-size", "100%")],
    );
    rule(
        css,
        ".note-header .author-initial",
        &[
            ("inline-size", "28px"),
            ("block-size", "28px"),
            ("border-radius", "9px"),
            ("font-size", ".8125rem"),
        ],
    );
    rule(
        css,
        ".note-title",
        &[
            ("margin-top", "2px"),
            ("font-family", READING_FACE),
            ("font-size", "1.125rem"),
        ],
    );
    rule(css, ".note-card .prose", &[("font-size", "1rem")]);
    rule(
        css,
        ".note-card .prose p",
        &[
            ("text-align", "justify"),
            ("text-justify", "inter-ideograph"),
            ("text-align-last", "start"),
        ],
    );
    rule(
        css,
        ".note-permalink",
        &[
            ("min-inline-size", &format!("{TAP_TARGET_PX}px")),
            ("justify-content", "center"),
            ("order", "1"),
            ("margin-inline-start", "auto"),
            ("color", "var(--muted)"),
            ("text-decoration-style", "dotted"),
        ],
    );
    rule(
        css,
        ".note-permalink:is(:hover, :focus-visible), .note-card:target .note-permalink",
        &[
            ("color", "var(--accent)"),
            ("text-decoration-style", "solid"),
        ],
    );
    rule(
        css,
        ".empty-notes",
        &[
            ("padding", "14px"),
            ("border-radius", "12px"),
            ("background", "var(--wash)"),
            ("color", "var(--muted)"),
        ],
    );

    rule(
        css,
        ".calendar-panel",
        &[("padding", "20px clamp(12px, 3.2vw, 22px) 22px")],
    );
    rule(
        css,
        ".calendar-panel .panel-heading",
        &[("padding", "0"), ("border", "0"), ("align-items", "center")],
    );
    rule(
        css,
        ".panel-heading .calendar-title",
        &[
            ("display", "inline-flex"),
            ("align-items", "center"),
            ("gap", "6px"),
            ("font-size", ".875rem"),
        ],
    );
    rule(
        css,
        ".calendar-title .ui-icon",
        &[("inline-size", "16px"), ("block-size", "16px")],
    );
    rule(
        css,
        ".calendar-month-link",
        &[
            ("font-size", ".75rem"),
            ("font-variant-numeric", "tabular-nums"),
        ],
    );
    rule(
        css,
        ".calendar-nav, .calendar-grid",
        &[("max-inline-size", "24rem"), ("margin-inline", "auto")],
    );
    rule(
        css,
        ".calendar-nav",
        &[
            ("display", "grid"),
            ("grid-template-columns", "44px minmax(0, 1fr) 44px"),
            ("align-items", "center"),
            ("justify-items", "center"),
            ("gap", "4px"),
            ("font-size", ".8125rem"),
            ("font-variant-numeric", "tabular-nums"),
        ],
    );
    rule(
        css,
        ".month-step",
        &[
            ("width", "100%"),
            ("min-block-size", &format!("{TAP_TARGET_PX}px")),
            ("display", "grid"),
            ("place-items", "center"),
            ("border-radius", "12px"),
            ("text-decoration", "none"),
            ("font-size", "1.25rem"),
        ],
    );
    rule(
        css,
        "a.month-step:is(:hover, :focus-visible)",
        &[("background", "var(--wash)")],
    );
    rule(
        css,
        "a.month-step:active",
        &[("background", "var(--selected)")],
    );
    rule(
        css,
        ".inactive-month",
        &[("color", "var(--muted)"), ("opacity", ".55")],
    );
    rule(
        css,
        ".calendar-grid",
        &[
            ("display", "grid"),
            ("grid-template-columns", "repeat(7, minmax(0, 1fr))"),
            ("gap", "3px"),
            ("justify-items", "center"),
            ("text-align", "center"),
            ("margin-top", "8px"),
            ("font-variant-numeric", "tabular-nums"),
        ],
    );
    rule(
        css,
        ".weekday",
        &[("color", "var(--muted)"), ("font-size", ".6875rem")],
    );
    rule(
        css,
        ".calendar-day",
        &[
            ("display", "grid"),
            ("place-items", "center"),
            ("width", "100%"),
            ("aspect-ratio", "1 / 1"),
            ("min-block-size", &format!("{TAP_TARGET_PX}px")),
            ("border-radius", "50%"),
            ("font-size", ".75rem"),
            ("text-decoration", "none"),
        ],
    );
    rule(css, "span.calendar-day", &[("color", "var(--muted)")]);
    rule(
        css,
        "a.calendar-day",
        &[
            (
                "background",
                "color-mix(in srgb, var(--accent) 15%, var(--surface))",
            ),
            ("font-weight", "700"),
        ],
    );
    rule(
        css,
        "a.calendar-day:hover",
        &[("background", "var(--selected)")],
    );
    rule(
        css,
        "a.calendar-day:is(:active, [aria-current='date'])",
        &[
            ("background", "var(--accent)"),
            ("color", "var(--on-accent)"),
        ],
    );
    rule(
        css,
        ".calendar-day[data-calendar-today]",
        &[("box-shadow", "inset 0 0 0 2px var(--accent)")],
    );
    rule(
        css,
        "a.calendar-day[data-calendar-today][aria-current='date']",
        &[("box-shadow", "inset 0 0 0 2px var(--on-accent)")],
    );
}

fn palettes(css: &mut String, selector: &str, light: &Palette, dark: &Palette) {
    palette(css, selector, "light", light);
    css.push_str("@media (prefers-color-scheme: dark) {\n");
    palette(css, selector, "dark", dark);
    css.push_str("}\n");
}

fn palette(css: &mut String, selector: &str, scheme: &str, colors: &Palette) {
    writeln!(css, "{selector} {{\n  color-scheme: {scheme};").unwrap();
    for (name, value) in [
        ("paper", colors.paper),
        ("surface", colors.surface),
        ("rail", colors.rail),
        ("ink", colors.ink),
        ("muted", colors.muted),
        ("accent", colors.accent),
        ("on-accent", colors.on_accent),
        ("line", colors.line),
        ("wash", colors.wash),
        ("selected", colors.selected),
    ] {
        writeln!(css, "  --{name}: {value};").unwrap();
    }
    let elevation = &colors.elevation;
    let Color(r, g, b) = elevation.color;
    writeln!(
        css,
        "  --panel-shadow: 0 4px 20px rgb({r} {g} {b} / {});",
        elevation.panel_opacity
    )
    .unwrap();
    writeln!(
        css,
        "  --dock-shadow: 0 12px 36px rgb({r} {g} {b} / {});",
        elevation.dock_opacity
    )
    .unwrap();
    css.push_str("}\n");
}

pub(crate) fn rule(css: &mut String, selector: &str, declarations: &[(&str, &str)]) {
    writeln!(css, "{selector} {{").unwrap();
    for (property, value) in declarations {
        writeln!(css, "  {property}: {value};").unwrap();
    }
    css.push_str("}\n");
}
