mod content_motion;
pub(crate) mod liquid_glass;
mod search;
pub use liquid_glass::{FILTER_PATH as GLASS_FILTER_PATH, optics as glass_optics};
use std::fmt::Write;
pub(crate) mod nook;
mod tokens;
use tokens::*;

mod list_marker;
pub use list_marker::{LIST_MARKER_PATH, list_marker_stylesheet};

pub(crate) const READING_FACE: &str = "var(--reading-override, var(--display-face))";

pub fn stylesheet() -> String {
    let mut css = String::new();
    tokens::append(&mut css);
    shell_styles(&mut css);
    reading_link_surfaces(&mut css);
    reader_feedback(&mut css);
    page_styles(&mut css);
    author_styles(&mut css);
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
            ("background", "var(--accent-fill)"),
            ("color", "var(--accent-on-fill)"),
            ("cursor", "pointer"),
        ],
    );
    rule(
        &mut css,
        ".reader-search button:hover",
        &[("background", "var(--accent-hover)")],
    );
    rule(
        &mut css,
        ".reader-search :focus-visible",
        &[
            ("outline", "2px solid var(--accent-focus)"),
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
    // The compact rail shares the visible phone header, including its brand.
    rule(
        &mut css,
        ".reader-site .masthead .wordmark",
        &[("display", "none")],
    );
    css.push_str("}\n");
    writeln!(css, "@media (min-width: {}rem) {{", SHELL.full_rail_min_rem).unwrap();
    rule(
        &mut css,
        ".reader-site .workspace-header",
        &[("display", "none")],
    );
    rule(
        &mut css,
        ".reader-site main.frame",
        &[("padding-block-start", "clamp(24px,3vw,44px)")],
    );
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
        ".sidebar-intro, .wordmark .site-name, .masthead .nav-label",
        &[("display", "block")],
    );
    rule(
        &mut css,
        ".masthead .wordmark, .primary-nav a, .masthead .studio-tool",
        &[("justify-content", "flex-start")],
    );
    rule(&mut css, ".masthead", &[("padding-inline", "8px")]);
    rule(
        &mut css,
        ".masthead .wordmark, .primary-nav a, .masthead .studio-tool",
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
    rule(&mut css, ".article-reading", &[("padding", "38px 42px")]);
    css.push_str("}\n");

    css.push_str("@media (prefers-reduced-motion: no-preference) {\n");
    rule(
        &mut css,
        ".reader-button, .feature-read, .primary-nav a",
        &[("transition", "background-color 140ms ease")],
    );
    css.push_str("}\n");
    liquid_glass::append(&mut css, SHELL.tablet_min_rem);
    content_motion::append(&mut css);
    search::append(&mut css, SHELL.full_rail_min_rem);
    theme_control(&mut css);
    nook::append(&mut css);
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
            ("max-width", "1220px"),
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
            ("width", "26px"),
            ("height", "26px"),
            ("border-radius", ".6rem"),
            ("background", "var(--surface)"),
            ("color", "var(--accent)"),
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
    // One row on both surfaces, including the smaller local workspace.
    for count in 2..=NAV_CAPACITY {
        rule(
            css,
            &format!(".primary-nav[data-items='{count}']"),
            &[("--nav-count", &count.to_string())],
        );
    }
    rule(
        css,
        ".primary-nav",
        &[
            ("display", "grid"),
            (
                "grid-template-columns",
                "repeat(var(--nav-count), minmax(0, 1fr))",
            ),
            ("position", "fixed"),
            ("bottom", "var(--dock-bottom)"),
            (
                "inset-inline",
                "max(var(--dock-edge), env(safe-area-inset-left)) max(var(--dock-edge), env(safe-area-inset-right))",
            ),
            ("max-width", "calc(90px * var(--nav-count))"),
            ("margin-inline", "auto"),
            ("min-block-size", "var(--dock-height)"),
            ("background", "var(--surface)"),
            ("border", "0"),
            ("border-radius", "var(--pill)"),
            ("font-family", "var(--rounded)"),
            ("font-weight", "700"),
            ("box-shadow", "var(--dock-shadow)"),
            ("padding", "var(--dock-pad)"),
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
            ("font-size", "var(--tab-size)"),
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
        &[
            ("background", "var(--accent-quiet)"),
            ("color", "var(--accent)"),
        ],
    );
    rule(
        css,
        ".primary-nav a[aria-current]",
        &[
            ("background", "var(--accent-soft)"),
            ("color", "var(--accent)"),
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
            (
                "padding",
                "max(18px, env(safe-area-inset-top)) 8px max(24px, env(safe-area-inset-bottom))",
            ),
            ("background", "var(--rail)"),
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
        ".wordmark .site-name, .masthead .nav-label",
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
            ("margin", "14px 0 0"),
            ("min-block-size", "0"),
            ("--rail-gap", &format!("{RAIL_GAP_PX}px")),
            ("gap", "var(--rail-gap)"),
            ("flex", "none"),
            ("max-width", "none"),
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
            ("font-size", "var(--pill-name-size)"),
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
        ".panel, .home-intro",
        &[
            ("background", "var(--surface)"),
            ("border", "0"),
            ("border-radius", "var(--panel-radius)"),
            ("padding", "var(--inset)"),
            ("min-width", "0"),
        ],
    );
    rule(
        css,
        ".page-heading",
        &[("margin-block", "0 var(--stack-gap)")],
    );
    rule(
        css,
        ".page-heading h1, .panel-heading h1, .timeline-heading > h1",
        &[
            ("font-size", "var(--display-size)"),
            ("font-family", "var(--rounded)"),
            ("font-weight", "800"),
            ("line-height", "1.15"),
            ("letter-spacing", "-.025em"),
            ("text-wrap", "balance"),
        ],
    );
    rule(
        css,
        ".reader-kicker",
        &[
            ("font", "700 var(--eyebrow-size)/1.25 var(--rounded)"),
            ("color", "var(--muted)"),
            ("margin-block-end", "3px"),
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
        ".home-intro h2, .site-context h2, .more-articles h2",
        &[("font-size", "var(--card-title-size)")],
    );
    rule(
        css,
        ".home-intro .page-summary",
        &[("margin-top", "8px"), ("line-height", "1.6")],
    );
    rule(
        css,
        ".reader-site :is(.feature-panel:has(.feature-title),.more-articles,.home-short,.article-catalog,.shorts-layout .shorts-stream)",
        &[("background", "transparent"), ("padding", "0")],
    );
    rule(
        css,
        ".nook-highlight + .feature-panel",
        &[("margin-top", "-10px")],
    );
    rule(
        css,
        ".reader-site :is(.article-catalog,.more-articles) .article-list, .home-short, .note-feed, .note-group",
        &[
            ("display", "grid"),
            ("grid-template-columns", "minmax(0,1fr)"),
            ("gap", "var(--card-gap)"),
        ],
    );
    rule(
        css,
        ".article-list",
        &[("margin-block-start", "var(--card-gap)")],
    );
    rule(
        css,
        ".article-list li, .note-feed .note-card, .short-preview",
        &[
            ("min-width", "0"),
            ("padding", "var(--inset)"),
            ("border-radius", "var(--panel-radius)"),
            ("background", "var(--surface)"),
        ],
    );
    rule(
        css,
        ".article-list li:has(.nook-frame), .note-feed .note-card:has(.nook-entry), .short-preview:has(.nook-entry)",
        &[("padding", "0"), ("background", "transparent")],
    );
    rule(
        css,
        ".article-list li:has(.nook-frame) > :is(.article-link,.byline), .feature-description",
        &[("padding-inline", "4px")],
    );
    rule(
        css,
        ".feature-description, .article-list .nook-frame + .article-link",
        &[("margin-top", "var(--card-gap)")],
    );
    rule(
        css,
        ".note-day",
        &[
            ("font", "700 var(--day-size)/1.25 var(--rounded)"),
            ("letter-spacing", "-.02em"),
            ("margin-block-start", "12px"),
        ],
    );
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
        ".site-context .about-entry:hover",
        &[("text-decoration", "underline")],
    );
    rule(
        css,
        ".about-entry .ui-icon",
        &[("width", "16px"), ("height", "16px")],
    );
    // The desktop side card is narrower than most phone cards.
    rule(css, ".home-intro", &[("container-type", "inline-size")]);
    rule(
        css,
        ".home-actions",
        &[
            ("display", "grid"),
            ("gap", "8px"),
            ("margin-block-start", ".875rem"),
            ("max-inline-size", "24rem"),
        ],
    );
    rule(
        css,
        ".home-actions .reader-button",
        &[
            ("justify-content", "center"),
            ("gap", "6px"),
            ("padding-inline", ".25rem"),
        ],
    );
    css.push_str("@container (12rem <= width < 20rem) {\n");
    rule(
        css,
        ".home-actions",
        &[("grid-template-columns", "1fr 1fr")],
    );
    rule(
        css,
        ".home-actions > :first-child",
        &[("grid-column", "1 / -1")],
    );
    css.push_str("}\n@container (width >= 20rem) {\n");
    rule(
        css,
        ".home-actions",
        &[("grid-template-columns", "1.3fr 1fr 1fr")],
    );
    css.push_str("}\n");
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
            ("padding-bottom", "0"),
        ],
    );
    rule(css, ".panel-heading h2", &[("font-size", "1.0625rem")]);
    rule(
        css,
        ".panel-heading a",
        &[
            ("font-size", "var(--meta-size)"),
            ("text-decoration", "none"),
        ],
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
            ("font", "700 var(--card-title-size)/1.2 var(--rounded)"),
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
            ("font-family", "var(--rounded)"),
            ("font-size", "var(--hero-size)"),
            ("line-height", "1.28"),
            ("letter-spacing", "-.02em"),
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
            ("font-family", "var(--body-face)"),
            ("font-size", "var(--body-size)"),
            ("line-height", "1.6"),
            ("color", "var(--text)"),
            ("margin-block", "8px 10px"),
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
            ("background", "var(--accent-fill)"),
            ("color", "var(--accent-on-fill)"),
        ],
    );
    rule(
        css,
        ".feature-read:hover",
        &[("background", "var(--accent-hover)")],
    );

    rule(
        css,
        ".more-articles h2",
        &[("margin-bottom", "var(--card-gap)")],
    );
    rule(
        css,
        ".article-list, .article-archive-list, .contents ul",
        &[("list-style", "none"), ("padding", "0"), ("margin", "0")],
    );

    rule(
        css,
        ".article-link",
        &[
            ("display", "grid"),
            ("grid-template-columns", "minmax(0, 1fr) auto"),
            ("gap", "6px 12px"),
            ("padding-block", "0 6px"),
            ("min-block-size", &format!("{TAP_TARGET_PX}px")),
            ("text-decoration", "none"),
            ("color", "var(--ink)"),
        ],
    );
    article_link_title(css, "h3");
    rule(
        css,
        ".article-link p",
        &[
            ("grid-column", "1 / -1"),
            ("color", "var(--muted)"),
            ("font-size", ".8125rem"),
            ("line-height", "1.75"),
            ("max-width", "54em"),
        ],
    );
    rule(
        css,
        ".article-list > li > .byline:last-child",
        &[("padding-block-end", "0")],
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
@media (any-pointer: coarse), (width < 64rem) {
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

fn article_styles(css: &mut String) {
    rule(css, ".article-reading", &[("padding", "var(--inset)")]);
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
            ("padding-block", "12px 0"),
            ("margin-block-end", "clamp(1.375rem, 2vw, 1.75rem)"),
            ("border-bottom", "0"),
        ],
    );
    rule(
        css,
        ".article-headline h1, .about-reading h1",
        &[
            ("font-family", "var(--rounded)"),
            ("font-size", "var(--display-size)"),
            ("font-weight", "800"),
            ("line-height", "1.2"),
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
            ("font-family", "var(--body-face)"),
            ("font-size", "var(--body-size)"),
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
        ".article-headline .published-authors + .byline",
        &[("margin-block-start", "4px")],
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
    css.push_str(
        r#"
/* The desktop outline doubles as a narrow-screen sheet. Keep the inline
   disclosure for readers without scripting or native popovers. */
.article-context .contents {
  display: block; position: static; inset: auto; margin: 0;
  width: auto; height: auto; overflow: visible; color: var(--ink);
}
.contents-header { display: flex; align-items: center; justify-content: space-between; }
.article-context .contents a[aria-current=location] {
  color: var(--accent); background-color: var(--accent-soft);
  box-shadow: inset 3px 0 var(--accent-border);
}
.reading-actions {
  display: flex; flex-direction: column; gap: 12px; position: fixed; z-index: 4;
  right: max(18px, env(safe-area-inset-right));
  bottom: max(24px, env(safe-area-inset-bottom), calc(var(--dock-space) - 1rem));
}
.reading-actions[data-hidden]:not(:focus-within) { visibility: hidden; }
body:has(.dock-actions:popover-open) .reading-actions { visibility: hidden; }
@media (scripting: none) {
  .reading-actions[data-hidden]:not(:focus-within) { visibility: visible; }
  .reading-actions button[popovertarget] { display: none; }
}
:is(.reading-actions, .contents-header) .reader-button {
  justify-content: center; width: 44px; height: 44px; padding: 0;
  border: 1px solid var(--line); border-radius: 50%;
  background-color: var(--surface); color: var(--accent); cursor: pointer;
}
:is(.reading-actions, .contents-header) button { display: none; }
:is(.reading-actions, .contents-header) .ui-icon { width: 22px; height: 22px; }
@media (min-width: 64rem) and (min-height: 34rem) {
  .reading-actions { right: auto; left: calc(var(--rail-width) / 2 - 22px); }
  .reader-site:has(.article-layout) .sidebar-intro {
    padding-bottom: 0; margin-bottom: 56px; min-height: 0; overflow-y: auto;
  }
}
@media (min-width: 64rem) and (height < 34rem) {
  .article-layout .article-context { top: 12px; max-block-size: calc(100dvh - 90px); gap: 10px; }
  .article-layout .article-context .panel { padding: 12px; }
  .article-layout .article-info { max-block-size: 30dvh; }
}
@media (width < 64rem) {
  /* The narrow layout places sharing after the body, clear of the floating
     outline controls. Do not repeat the article header's metadata there. */
  .article-context { display: contents; }
  .article-context .contents, .article-context .article-info dl,
  .article-context .article-info:has(#article-copy[hidden]) { display: none; }
  .article-context .article-info { padding: 12px 64px 12px 18px; }
  .article-context .article-tools { margin: 0; }
  @supports selector(:popover-open) {
    html:has(#article_outline) { scrollbar-gutter: stable; }
    :is(.reading-actions, .contents-header) button { display: inline-flex; }
    .article-context .contents:popover-open {
      position: fixed; inset: auto 0 max(14px,env(safe-area-inset-bottom)); margin: 0 auto;
      width: min(26rem,calc(100% - 2 * max(14px,env(safe-area-inset-left),env(safe-area-inset-right))));
      max-height: min(78dvh,calc(100dvh - env(safe-area-inset-top) - env(safe-area-inset-bottom) - 30px));
      display: flex; flex-direction: column; padding: 14px; border-radius: 28px;
      background-color: var(--surface);
    }
    .article-context .contents-header { flex: none; margin: 0 0 8px 12px; }
    .article-context .contents-header h2 { margin: 0; }
    .article-context .contents ul { max-block-size: none; overscroll-behavior: contain; }
    .article-context .contents::backdrop { background: rgb(25 16 9 / .32); pointer-events: auto; }
    html:has(#article_outline:popover-open) { overflow: hidden; }
    @media (prefers-reduced-motion: no-preference) {
      .article-context .contents:popover-open { animation: reader-sheet-open 190ms ease-out; }
    }
  }
}
"#,
    );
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
.note-body table { display: block; overflow-x: auto; }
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
@media (min-width: 64rem) {
  .calendar-panel { position: sticky; inset-block-start: 24px; }
}
@media (min-width: 80rem) {
  .calendar-panel { padding: 20px 22px 22px; }
  .calendar-grid { gap: 5px; }
}
@media (width < 64rem) {
  main.frame:has(.reading-actions, .narrow-calendar) + .site-footer {
    padding-inline-end: calc(5rem + env(safe-area-inset-right));
  }
  .narrow-calendar {
    position: fixed; right: max(24px,env(safe-area-inset-right)); bottom: calc(80px + env(safe-area-inset-bottom));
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

fn theme_control(css: &mut String) {
    css.push_str(r#"
.theme-toggle, #theme-panel button {
  border: 0; background: var(--surface); font: inherit; cursor: pointer;
}
.theme-toggle {
  color: var(--ink);
  display: grid; place-items: center; flex: none; width: 44px; height: 44px;
  padding: 0; border-radius: 50%; anchor-name: --theme-trigger;
}
:root:not([data-theme-ready]) .theme-toggle { visibility: hidden; }
.theme-toggle .nav-label { display: none; }
.theme-toggle .ui-icon { grid-area: 1 / 1; opacity: calc(1 - var(--moon)); }
.theme-toggle .ui-icon + .ui-icon { opacity: var(--moon); }
.studio-mobile-bar .theme-toggle { margin-inline-start: auto; }
.studio-rail-footer .theme-toggle { margin: 0 auto .5rem; }
#theme-panel {
  display: none; position: fixed; inset: calc(var(--header-height) + env(safe-area-inset-top)) max(12px,env(safe-area-inset-right)) auto auto;
  margin: 0; padding: 6px; border-radius: 24px; width: min(11rem,100vw - 24px);
  max-height: calc(100dvh - var(--header-height) - env(safe-area-inset-top) - 12px);
  overflow-y: auto; transform-origin: top right;
}
#theme-panel:popover-open { display: grid; }
#theme-panel button {
  color: var(--accent);
  display: flex; gap: .6rem; align-items: center; min-height: 44px; padding: 6px 12px;
  border-radius: 18px; text-align: start; outline-offset: -3px;
}
#theme-panel button[aria-pressed=true] { color: var(--accent); background: var(--accent-soft); font-weight: 620; }
#theme-panel button[aria-pressed=true]::after { content: "✓"; margin-inline-start: auto; }
@media (hover: hover) {
  #theme-panel button[aria-pressed=false]:hover { background: var(--accent-quiet); }
}
@media (min-width: 48rem) {
  .studio #theme-panel {
    inset: auto auto 6rem calc(var(--rail-width) + 8px); transform-origin: bottom left;
  }
}
@media (min-width: 80rem) {
  .studio-rail-footer .theme-toggle .nav-label { display: block; }
  .studio-rail-footer .theme-toggle {
    width: 100%; justify-content: start; gap: 12px; grid-auto-flow: column;
    border-radius: 22px; padding-inline: 12px;
  }
  .reader-site #theme-panel {
    inset: 0 auto 0 calc(var(--rail-width) + 8px); margin-block: auto;
    transform-origin: left center;
  }
}
@supports (align-self: anchor-center) {
  #theme-panel { position-anchor: --theme-trigger; }
  @media (min-width: 48rem) {
    .studio #theme-panel { inset-block: auto; align-self: anchor-center; }
  }
  @media (min-width: 80rem) {
    .reader-site #theme-panel { inset-block: auto; align-self: anchor-center; }
  }
}
@media (prefers-reduced-motion: no-preference) {
  .theme-toggle .ui-icon {
    rotate: calc(var(--moon) * 80deg);
    transition: opacity 150ms ease, rotate 380ms var(--im-release), scale 260ms var(--im-release);
  }
  .theme-toggle .ui-icon + .ui-icon { rotate: calc((var(--moon) - 1) * 80deg); }
  .theme-toggle:is(:active,[data-press]) .ui-icon { scale: .78; transition-duration: 80ms; }
  #theme-panel:popover-open { animation: im-surface-in 220ms var(--im-release); }
}
@media (forced-colors: active) {
  .theme-toggle, #theme-panel { border: 1px solid CanvasText; }
}
"#);
}

pub(crate) fn rule(css: &mut String, selector: &str, declarations: &[(&str, &str)]) {
    writeln!(css, "{selector} {{").unwrap();
    for (property, value) in declarations {
        writeln!(css, "  {property}: {value};").unwrap();
    }
    css.push_str("}\n");
}
