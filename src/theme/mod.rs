mod content_motion;
pub(crate) mod liquid_glass;
mod reader_pages;
mod search;
pub use imaginarium_ui::optics::optics as glass_optics;
pub use liquid_glass::FILTER_PATH as GLASS_FILTER_PATH;
use std::fmt::Write;
mod nook;
pub use imaginarium_ui::nook::masks as nook_masks;
mod tokens;
use tokens::*;

mod list_marker;
pub use list_marker::{LIST_MARKER_PATH, list_marker_stylesheet};

pub(crate) const READING_FACE: &str = "var(--reading-override, var(--display-face))";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Surface {
    Reader,
    Studio,
}

pub fn stylesheet_for(surface: Surface) -> String {
    let mut css = String::new();
    tokens::append(&mut css);
    shell_styles(&mut css);
    reading_link_surfaces(&mut css);
    reader_feedback(&mut css);
    page_styles(&mut css, surface);
    author_styles(&mut css);
    if surface == Surface::Reader {
        article_index_styles(&mut css);
    }
    markdown_styles(&mut css);
    article_styles(&mut css, surface);
    if surface == Surface::Reader {
        note_styles(&mut css);
        search::page(&mut css);
    }

    if surface == Surface::Reader {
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
    }
    let breakpoint = match surface {
        Surface::Reader => format!("{}px", SHELL.desktop_px),
        Surface::Studio => format!("{}rem", SHELL.tablet_min_rem),
    };
    writeln!(css, "@media (min-width: {breakpoint}) {{").unwrap();
    desktop_navigation(&mut css);
    if surface == Surface::Reader {
        rule(
            &mut css,
            ".reader-columns",
            &[("grid-template-columns", "var(--reading-columns)")],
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
        rule(&mut css, ".home-intro", &[("grid-area", "intro")]);
        rule(&mut css, ".compact-contents", &[("display", "none")]);
        rule(&mut css, ".article-reading", &[("padding", "30px")]);
        rule(&mut css, ".outline-jump", &[("display", "inline-flex")]);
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
            ".article-context .contents-header",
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
    }
    css.push_str("}\n");

    css.push_str("@media (prefers-reduced-motion: no-preference) {\n");
    rule(
        &mut css,
        ".reader-button, .feature-read, .primary-nav a",
        &[("transition", "background-color 140ms ease")],
    );
    css.push_str("}\n");
    liquid_glass::append(&mut css, &breakpoint);
    content_motion::append(&mut css);
    if surface == Surface::Reader {
        search::append(&mut css, &breakpoint);
    }
    imaginarium_ui::styles::appearance(
        &mut css,
        ":root:not([data-theme-ready]) .theme-toggle { visibility: hidden; }",
        ".studio-mobile-bar .theme-toggle { margin-inline-start: auto; }",
    );
    if surface == Surface::Reader {
        nook::append(&mut css);
    }
    css
}

fn reader_feedback(css: &mut String) {
    rule(
        css,
        "#view-status:not(:empty)",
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
    // Both shells inherit this through links, nested icons and native controls.
    // Keep system feedback in forced colors and leave text selection alone.
    css.push_str("@media not (forced-colors: active) {\n");
    rule(
        css,
        ".glass-app",
        &[
            ("-webkit-tap-highlight-color", "transparent"),
            ("accent-color", "var(--accent-fill)"),
        ],
    );
    rule(
        css,
        ":where(a[href], label[for]):is(:active, [data-press])",
        &[
            ("color", "var(--accent)"),
            ("text-decoration-thickness", ".14em"),
        ],
    );
    rule(
        css,
        ":is(.reader-button, .studio-button, .studio-tool, .studio-action, .studio-live-toolbar button, summary):not(:disabled):is(:active, [data-press])",
        &[("background-color", "var(--accent-soft)")],
    );
    rule(
        css,
        ":is(.feature-read, .studio-button.is-primary, .reader-search button):not(:disabled):is(:active, [data-press])",
        &[
            ("background-color", "var(--accent-hover)"),
            ("color", "var(--accent-on-fill)"),
        ],
    );
    css.push_str("}\n@media (any-pointer: coarse) and (forced-colors: none) {\n");
    rule(
        css,
        ".primary-nav a:not([aria-current]):hover",
        &[("background", "transparent"), ("color", "var(--muted)")],
    );
    css.push_str("}\n");
}

// The existing real links are the hit targets, even without Wasm.
fn reading_link_surfaces(css: &mut String) {
    rule(
        css,
        ".short-target",
        &[
            ("color", "inherit"),
            ("text-decoration", "none"),
            ("border-radius", "8px"),
            ("display", "inline-flex"),
            ("align-items", "center"),
            ("min-block-size", "44px"),
        ],
    );
    rule(
        css,
        ".short-target:is(:hover,:focus-visible)",
        &[("text-decoration", "underline")],
    );
    rule(
        css,
        "body:has(.primary-nav[data-shell=ready]) :is(.feature-panel:has(.feature-title), .short-preview, .article-list > li)",
        &[("cursor", "pointer")],
    );
}

fn shell_styles(css: &mut String) {
    rule(
        css,
        ":root",
        &[
            ("--header-height", &format!("{}px", SHELL.mobile_header_px)),
            // Targets plus equal insets on both sides.
            // Reserve one extra label line for the calendar and final link.
            (
                "--dock-height",
                &format!("max({}px, calc(48px + 1rem))", SHELL.dock_height_px),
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
                "max(var(--screen-bottom),calc(var(--dock-height) + var(--dock-bottom) + 1rem + 16px))",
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
            ("font-size", "var(--body-size)"),
            ("line-height", "1.5"),
            ("overflow-wrap", "anywhere"),
        ],
    );
    rule(css, "h1, h2, h3, p", &[("margin", "0")]);
    rule(
        css,
        ":where(h1,h2,h3, .wordmark, .workspace-brand, .reader-button, .author-chip)",
        &[("font-family", "var(--rounded)")],
    );
    rule(
        css,
        ":where(time, .item-count, .article-info, .note-day)",
        &[("font-variant-numeric", "tabular-nums")],
    );
    rule(
        css,
        ".reader-site :where(.wordmark,.workspace-brand)",
        &[("font-weight", "800")],
    );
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
            ("outline", "3px solid var(--accent-focus)"),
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
            ("max-width", "calc(var(--reading-max) + 2 * var(--gutter))"),
            ("margin-inline", "auto"),
            ("min-width", "0"),
            (
                "padding-inline",
                "max(var(--gutter), env(safe-area-inset-left)) max(var(--gutter), env(safe-area-inset-right))",
            ),
        ],
    );
    // Reserve the Dock below the whole page, including the optional footer.
    rule(
        css,
        ".reader-site",
        &[("padding-bottom", "var(--dock-space)")],
    );
    rule(css, "main.frame", &[("padding-bottom", "12px")]);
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
            ("gap", ".5rem"),
            ("font-size", "var(--hero-size)"),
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
            ("width", "40px"),
            ("height", "40px"),
            ("border-radius", "50%"),
            ("background", "var(--accent-fill)"),
            ("color", "var(--accent-on-fill)"),
            ("font-family", "var(--rounded)"),
            ("font-weight", "700"),
            ("flex", "none"),
        ],
    );
    rule(
        css,
        ".studio-brand-mark > img, .brand-mark > img",
        &[
            ("width", "100%"),
            ("height", "100%"),
            ("border-radius", "inherit"),
        ],
    );
    rule(
        css,
        ".masthead::after",
        &[
            ("content", "''"),
            ("position", "fixed"),
            ("inset", "auto 0 0"),
            (
                "height",
                "calc(var(--dock-fade) + env(safe-area-inset-bottom))",
            ),
            (
                "background",
                "linear-gradient(to bottom, transparent, var(--paper) 60%)",
            ),
            ("pointer-events", "none"),
            ("z-index", "3"),
        ],
    );
    imaginarium_ui::dock::base(css);
}

// The same horizontal dock moves up into the document flow on wide screens.
fn desktop_navigation(css: &mut String) {
    rule(
        css,
        ":root",
        &[
            ("--header-height", &format!("{}px", SHELL.desktop_header_px)),
            ("--dock-space", "0px"),
            ("--gutter", "32px"),
            ("--tab-size", "var(--meta-size)"),
            ("--display-size", "clamp(2.125rem, 3.5vw, 2.5rem)"),
            ("--hero-size", "1.875rem"),
            ("--day-size", "1.5rem"),
            ("--tile-figure", "2rem"),
            ("--hero-height", "clamp(380px, 64cqi, 456px)"),
            ("--lead-height", "clamp(250px, 55cqi, 315px)"),
            ("--pair-height", "235px"),
            ("scrollbar-gutter", "stable"),
        ],
    );
    css.push_str(
        r#"
.masthead {
  display: flex; align-items: center; gap: var(--inset);
  max-width: var(--page-max); margin-inline: auto;
  width: calc(100% - 2 * var(--gutter));
  padding-block: max(24px,env(safe-area-inset-top)) 28px;
}
.masthead::after, .reader-site .workspace-header { display: none; }
.masthead .wordmark {
  display: flex; min-width: 0; margin-inline-end: auto;
  font: 800 clamp(1.1rem,2vw,1.75rem)/1.25 var(--rounded);
}
.wordmark .site-name { white-space: nowrap; text-overflow: ellipsis; overflow: hidden; }
.primary-nav.reader-dock {
  position: relative; inset: auto; flex: none;
  width: calc(var(--nav-count) * clamp(56px, 7vw, 88px) + 2 * var(--dock-pad));
  margin: 0 calc(var(--dock-height) + var(--card-gap)) 0 0;
}
.reader-site .frame { max-width: calc(var(--page-max) + 2 * var(--gutter)); }
main.frame { padding-bottom: 24px; }
"#,
    );
}

fn page_styles(css: &mut String, surface: Surface) {
    if surface == Surface::Reader {
        reader_pages::reader_columns(css);
    }
    rule(
        css,
        if surface == Surface::Reader {
            ".panel, .home-intro"
        } else {
            ".panel"
        },
        &[
            ("background", "var(--surface)"),
            ("border", "0"),
            ("border-radius", "var(--panel-radius)"),
            ("padding", "var(--inset)"),
            ("min-width", "0"),
        ],
    );
    if surface == Surface::Reader {
        reader_pages::reader_cards(css);
    }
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
            ("border", "0"),
            ("border-radius", "var(--pill)"),
            ("line-height", "1.5"),
            ("overflow-wrap", "anywhere"),
        ],
    );
    rule(
        css,
        ".reader-button",
        &[
            ("gap", ".5rem"),
            ("border-radius", "var(--pill)"),
            ("padding-inline", "14px"),
            ("background", "var(--accent-soft)"),
            ("color", "var(--accent)"),
            ("text-decoration", "none"),
        ],
    );
    css.push_str("@media (hover: hover) and (pointer: fine) {\n");
    rule(
        css,
        ".reader-button:hover",
        &[("background-color", "var(--accent-quiet)")],
    );
    css.push_str("}\n");
}

fn author_styles(css: &mut String) {
    css.push_str(
        r#"
.article-filters, .short-filters, .published-authors {
  gap: 4px 6px; max-inline-size: 100%; margin-block: 5px;
}
.published-author-avatar {
  inline-size: 20px; block-size: 20px; border-radius: 50%; object-fit: cover; flex: none;
}
/* Draw the pill inside its link, leaving the full touch target clickable. */
a.author-chip:where(:not(.nook-credit)) {
  --chip-inset: 0px;
  position: relative; isolation: isolate; gap: 4px; justify-content: center;
  min-inline-size: 28px; max-inline-size: 100%; min-block-size: 28px;
  padding: calc(4px + var(--chip-inset)) 7px; border: 0; border-radius: 14px; text-decoration: none;
}
a.author-chip:where(:not(.nook-credit))::before {
  content: ""; position: absolute; inset: var(--chip-inset) 0; z-index: -1;
  background: var(--paper); border-radius: inherit;
}
.published-authors .author-chip { padding-inline-start: 4px; }
.note-header .author-chip {
  font-size: .8125rem; font-weight: 600; color: var(--ink);
}
.note-header .author-chip::before { border-color: transparent; }
@media (hover: hover) and (pointer: fine) {
  a.author-chip:where(:not(.nook-credit)):hover::before { background: var(--wash); }
}
a.author-chip:where(:not(.nook-credit)):is([aria-pressed="true"], :focus-visible, :active, [data-press])::before {
  background: var(--selected);
}
:is(.article-filters,.short-filters) a.author-chip {
  --chip-inset: 3px; min-height: 44px; padding-inline: 6px 13px; gap: 6px; border-radius: var(--pill);
  color: var(--accent); font-size: var(--pill-name-size); font-weight: 700;
}
:is(.article-filters,.short-filters).byline {
  flex-wrap: nowrap; overflow-x: auto; scrollbar-width: thin; padding: 5px; margin: 5px -5px 9px;
  max-inline-size: calc(100% + 10px); font-weight: 600;
}
:is(.article-filters,.short-filters) > * { flex: none; }
:is(.article-filters,.short-filters) a.author-chip span {
  display: grid; place-items: center; width: 26px; height: 26px; border-radius: 50%; flex: none;
  background: var(--accent-soft); color: var(--accent); font-size: var(--chip-size);
}
:is(.article-filters,.short-filters) a.author-chip::before { background: var(--surface); }
:is(.article-filters,.short-filters) a.author-chip[aria-pressed="true"] {
  color: var(--accent-on-fill);
}
:is(.article-filters,.short-filters) a.author-chip[aria-pressed="true"]::before {
  background: var(--accent-fill);
}
:is(.article-filters,.short-filters) a.author-chip[aria-pressed="true"]:is(:hover,:active,[data-press])::before {
  background: var(--accent-hover);
}
:is(.article-filters,.short-filters) a.author-chip[aria-pressed="false"]:hover::before {
  background: var(--accent-quiet);
}
@media (forced-colors: active) {
  :is(.article-filters,.short-filters) a.author-chip[aria-pressed="true"]:not(:focus-visible) {
    outline: 2px solid Highlight; outline-offset: -3px;
  }
}

@media (prefers-reduced-motion: no-preference) {
  :is(.article-filters,.short-filters) a.author-chip::before {
    transition: background-color .17s var(--im-release);
  }
}
@media (any-pointer: coarse), (width < 1100px) {
  a.author-chip:where(:not(.nook-credit)) { --chip-inset: 8px; min-inline-size: 44px; min-block-size: 44px; }
  .published-authors { margin-block: 0; row-gap: 0; }
}
"#,
    );
}

fn article_index_styles(css: &mut String) {
    css.push_str(
        r#"
.article-catalog .article-link h2 { font-size: var(--day-size); }
.article-info .article-tools {
  display: flex; align-items: center; justify-content: space-between; flex-wrap: wrap;
  gap: 4px 8px; margin-bottom: 10px;
}
.article-info .article-tools h2 { margin: 0; }
.article-tools button { border: none; cursor: pointer; font: inherit; font-size: .8125rem; color: var(--accent); min-height: 44px; }
#article-copy-result:not(:empty) { display: block; margin-block: 8px; font-size: .8125rem; color: var(--muted); }
.article-tools button[hidden], .article-info #article-progress[hidden] { display: none; }
#article-copy-result { overflow-wrap: anywhere; user-select: all; }
"#,
    );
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
        &[("border-block-end", "0")],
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
            ("font-family", "var(--rounded)"),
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
            ("font-family", "var(--rounded)"),
            ("font-size", "var(--card-title-size)"),
            ("line-height", "1.55"),
        ],
    );
}

fn article_styles(css: &mut String, surface: Surface) {
    if surface == Surface::Reader {
        reader_pages::reader_headline(css);
    }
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
    if surface == Surface::Reader {
        reader_pages::reader_article(css);
    }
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
            ("border-radius", "var(--tile-radius)"),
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
    css.push_str(r#"
.markdown-body p:has(a,code) { text-align: start; }
.markdown-body :is(ul,ol) :is(ul,ol) { margin-block: .2em; padding-inline-start: 1.45em; }
.markdown-body :is(li,blockquote) > * + * { margin-block-start: .55em; }
.markdown-body li:has(> input[type=checkbox], > p:first-child > input[type=checkbox]:first-child) { list-style: none; }
.markdown-body input[type=checkbox] {
  width: 1em; height: 1em; margin: 0 .4em 0 -1.4em; vertical-align: -.08em;
  accent-color: var(--accent-fill);
}
.markdown-body blockquote[class^=markdown-alert] {
  background: var(--accent-quiet); padding: .7em 1em; color: var(--text);
}
.markdown-body blockquote[class^=markdown-alert]::before { color: var(--accent); font-weight: 700; }
.markdown-alert-note::before { content: "说明"; }
.markdown-alert-tip::before { content: "提示"; }
.markdown-alert-important::before { content: "重要"; }
.markdown-alert-warning::before { content: "警告"; }
.markdown-alert-caution::before { content: "注意"; }
.markdown-body :is(pre,.md-table) {
  max-width: 100%; min-width: 0; overflow-x: auto; overscroll-behavior-x: contain;
  border: 1px solid var(--line); border-radius: var(--tile-radius);
}
.markdown-body table { width: 100%; border-collapse: collapse; line-height: 1.6; }
.markdown-body :is(th,td) {
  min-width: 5.5em; max-width: 32em; padding: .55em .8em;
  text-align: left; overflow-wrap: break-word; vertical-align: top;
}
.markdown-body :is(th,td) + :is(th,td) { border-inline-start: 1px solid var(--line); }
.markdown-body td { border-block-start: 1px solid var(--line); }
.markdown-body th { background: var(--accent-quiet); color: var(--ink); }
.markdown-body .md-center { text-align: center; }
.markdown-body .md-right { text-align: right; }
.markdown-body code { font-family: ui-monospace, SFMono-Regular, Consolas, monospace; }
.markdown-body :not(pre) > code {
  padding: .12em .35em; border-radius: .35em; font-size: .91em;
  background: var(--wash); color: var(--accent); overflow-wrap: anywhere;
}
.markdown-body pre {
  margin-inline: 0; padding: clamp(.75rem, 2vw, 1.1rem); background: var(--accent-quiet);
  white-space: pre; overflow-wrap: normal; tab-size: 4; text-align: left;
  font-size: clamp(.875rem, .84rem + .18vw, 1rem); line-height: 1.65; color: var(--text);
}
.markdown-body .md-keyword { color: var(--accent); font-weight: 700; }
.markdown-body .md-name { font-weight: 650; color: var(--ink); }
.markdown-body .md-number { color: var(--accent-focus); }
.markdown-body .md-comment { color: var(--muted); font-style: italic; }
.markdown-body .md-string { color: color-mix(in srgb, var(--text) 56%, var(--caramel-deep)); }
"#);
}

fn note_styles(css: &mut String) {
    css.push_str(
        r#"
.timeline-intro { margin-top: 10px; color: var(--muted); font-size: .8125rem; }
.empty-notes { padding: 14px; border-radius: 12px; background: var(--wash); color: var(--muted); }
.note-card { padding-block: 16px 20px; scroll-margin-top: 20px; }
.note-group + .note-group { margin-block-start: 12px; }
.note-group { scroll-margin-block-start: 22px; }
.note-header { justify-content: space-between; gap: 0 10px; margin-bottom: 8px; }
.note-title { margin-top: 2px; font-family: var(--rounded); font-size: var(--card-title-size); }
.note-card .prose { font-size: 1rem; }
.note-body {
  font-family: var(--reading-override, var(--display-face));
  line-height: 1.85; overflow-wrap: anywhere;
}
.note-body > :first-child { margin-block-start: 0; }
.note-body > :last-child { margin-block-end: 0; }
.note-body > * + * { margin-block-start: .85em; }
.note-body :is(h2,h3,h4,h5,h6) { font-size: 1.1em; }

.note-body p { text-align: justify; text-justify: inter-ideograph; text-align-last: start; }
.short-preview .note-card { padding-block: 0; }
.note-card:has(.nook-entry) .note-body { padding-inline: 4px; margin-top: var(--card-gap); }
.note-card:has(.nook-entry) { border-radius: var(--panel-radius); }
.short-preview .note-body { font-family: var(--body-face); line-height: 1.65; color: var(--text); }
.short-preview .note-body { font-size: .9375rem; }
.note-card:target, .note-group:target > .note-card:first-of-type { outline: 2px solid var(--accent); outline-offset: 5px; border-radius: 8px; }
@media (prefers-reduced-motion: no-preference) {
  @keyframes short-locate {
    0%,55% {
      background: color-mix(in srgb, var(--accent) 10%, transparent);
      box-shadow: 0 0 0 8px color-mix(in srgb, var(--accent) 10%, transparent);
    }
    to { background: transparent; box-shadow: none; }
  }
  .note-group:focus > .note-card:first-of-type, .note-feed .note-card:focus { animation: short-locate 1.5s ease-out; border-radius: 12px; }
  html:has(.note-group:focus) { scroll-behavior: smooth; }
}

/* One calendar: the desktop sidebar is also the narrow screen's top-layer sheet.
   Without the Popover API a normal link leads to the inline calendar. */
.shorts-context { align-self: stretch; }
.calendar-panel {
  display: block; position: static; inset: auto; margin: 0; width: auto; height: auto;
  padding: 18px 16px 20px; color: var(--ink); overflow: visible;
}
.calendar-panel .panel-heading { padding: 0; border: 0; align-items: center; gap: 4px; }
.panel-heading .calendar-title {
  display: inline-flex; align-items: center; gap: 6px; font-size: .875rem;
}
.calendar-title .ui-icon { width: 16px; height: 16px; }
.calendar-nav {
  display: inline-flex; align-items: center; margin-inline-start: auto;
  font-variant-numeric: tabular-nums; font-size: .75rem; color: var(--muted);
}
.calendar-month { padding-inline: 8px 2px; white-space: nowrap; }
.calendar-nav .month-step, .calendar-close {
  display: grid; place-items: center; border-radius: 50%; width: 28px; min-block-size: 28px;
  padding: 0; border: 0; font-size: 1.25rem; line-height: 1; color: var(--accent);
}
.calendar-nav .month-step[aria-disabled=true] { opacity: .35; cursor: default; }
.calendar-nav .month-step[href]:is(:hover,:focus-visible), .calendar-close:hover {
  text-decoration: none; background-color: var(--wash);
}
.calendar-grid {
  display: grid; grid-template-columns: repeat(7,minmax(0,1fr)); gap: 4px; align-items: center;
  justify-items: center; text-align: center; margin-top: 12px; font-variant-numeric: tabular-nums;
}
.weekday { color: var(--muted); font-size: .6875rem; }
.calendar-day {
  display: grid; place-items: center; width: 100%; aspect-ratio: 1; min-block-size: 0;
  border-radius: var(--day-radius); font-size: .75rem; text-decoration: none; color: var(--muted); background: var(--paper);
}
a.calendar-day {
  --heat: 15%; background: color-mix(in srgb, var(--accent-fill) var(--heat), var(--surface));
  font-weight: 600; color: var(--ink);
}
a.calendar-day[data-level="2"] { --heat: 32%; }
a.calendar-day[data-level="3"] { --heat: 50%; }
a.calendar-day[data-level="4"] { --heat: 92%; color: var(--accent-on-fill); }
a.calendar-day:is(:hover,:focus-visible) { filter: brightness(.93); }
a.calendar-day:is(:active,[data-press]) { background: var(--accent-fill); color: var(--accent-on-fill); }
.calendar-day[aria-current=date] { box-shadow: inset 0 0 0 2.5px var(--accent-border); }
a.calendar-day[aria-current=date] { box-shadow: 0 0 0 1.5px var(--surface),0 0 0 3px var(--accent-border); }
.calendar-close, .narrow-calendar { display: none; }
@media (min-width: 1100px) {
  .calendar-panel { position: sticky; inset-block-start: 24px; }
}
@media (min-width: 80rem) {
  .calendar-panel { padding: 20px 22px 22px; }
  .calendar-grid { gap: 5px; }
}
@media (width < 1100px) {
  main.frame:has(.reading-actions, .narrow-calendar) + .site-footer {
    padding-inline-end: calc(5rem + env(safe-area-inset-right));
  }
  .narrow-calendar {
    position: fixed; right: max(24px,env(safe-area-inset-right)); bottom: calc(var(--dock-bottom) + var(--dock-height) + var(--card-gap));
    justify-content: center; width: 44px; height: 44px; border: 0;
    border-radius: 50%; background: var(--surface); color: var(--accent); padding: 0;
    box-shadow: var(--dock-shadow); cursor: pointer; text-decoration: none; z-index: 4;
  }
  .narrow-calendar .ui-icon { width: 20px; height: 20px; }
  .calendar-fallback { display: inline-flex; }
  .calendar-panel { order: -1; }
  @supports selector(:popover-open) {
    .calendar-fallback, .calendar-panel:not(:popover-open) { display: none; }
    .calendar-trigger { display: inline-flex; }
    .calendar-close { display: grid; background: var(--wash); cursor: pointer; }
    .calendar-drawer:popover-open {
      position: fixed; inset: auto 0 calc(18px + env(safe-area-inset-bottom)); margin: 0 auto;
      inline-size: min(26rem, calc(100% - 2 * max(18px,env(safe-area-inset-left),env(safe-area-inset-right))));
      max-block-size: 78dvh; padding: 20px; overflow-y: auto; overscroll-behavior: contain;
      border-radius: 28px;
    }
    .calendar-grid { gap: 6px; }
    .calendar-day { font-size: .8125rem; }
    .calendar-nav .month-step, .calendar-close { width: 34px; min-block-size: 36px; }
    html:has(.calendar-drawer:popover-open) { overflow: hidden; }
    .glass-app .shorts-context .calendar-drawer::backdrop { pointer-events: auto; mask-image: none; }
    @media (prefers-reduced-motion: no-preference) {
      @keyframes reader-sheet-open { from { opacity: 0; transform: translateY(16px); } }
      .calendar-drawer:popover-open { animation: reader-sheet-open 220ms ease-out; }
    }
  }
}
@media (width < 48rem) {
  .narrow-calendar {
    right: max(18px,env(safe-area-inset-right));
    bottom: calc(152px + env(safe-area-inset-bottom));
  }
  html:has(.shorts-layout) { scroll-padding-block-end: calc(206px + env(safe-area-inset-bottom)); }
  .reader-site:has(.shorts-layout) { padding-bottom: calc(206px + env(safe-area-inset-bottom)); }
}
@media (width < 23rem) {
  .calendar-drawer:popover-open { padding-inline: 12px; }
  .calendar-title .ui-icon { display: none; }
  .calendar-month { font-size: .6875rem; padding-inline: 6px 0; }
  .calendar-nav .month-step { width: 32px; }
}
"#,
    );
}

pub(crate) use imaginarium_ui::styles::rule;
