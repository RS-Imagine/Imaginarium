use crate::theme::{self, rule};

pub(super) fn studio_stylesheet() -> String {
    let mut css = stylesheet();
    draft_heading(&mut css);
    live_editor(&mut css);
    draft_navigation(&mut css);
    article_filters(&mut css);
    article_status(&mut css);
    theme::liquid_glass::studio(&mut css);
    css
}

pub(super) fn stylesheet() -> String {
    // Reuse the reader’s light/dark palette without a Studio override.
    let mut css = theme::stylesheet();
    layout(&mut css);
    controls(&mut css);
    content(&mut css);

    css.push_str("@media (min-width: 48rem) {\n");
    rule(
        &mut css,
        ".studio-shell",
        &[("grid-template-columns", "13.75rem minmax(0, 1fr)")],
    );
    rule(
        &mut css,
        ".studio-shell > .studio-rail",
        &[
            ("position", "sticky"),
            ("top", "0"),
            ("height", "100dvh"),
            ("display", "flex"),
            ("flex-direction", "column"),
            ("overflow-y", "auto"),
            ("padding", "1.125rem .625rem"),
            ("border-right", "1px solid var(--line)"),
            ("border-bottom", "0"),
        ],
    );
    rule(&mut css, ".studio-nav", &[("grid-template-columns", "1fr")]);
    rule(
        &mut css,
        ".studio-shell .studio-nav a[aria-current]",
        &[("box-shadow", "inset 3px 0 var(--accent)")],
    );
    rule(
        &mut css,
        ".studio-draft-row",
        &[(
            "grid-template-columns",
            "minmax(0, 1fr) max-content max-content",
        )],
    );
    rule(
        &mut css,
        ".studio-list-panel .studio-draft-row, .studio-list-caption",
        &[("grid-template-columns", "minmax(0, 1fr) 5.75rem 9rem 4rem")],
    );
    rule(&mut css, ".studio-list-caption", &[("display", "grid")]);
    rule(&mut css, ".studio-row-time-label", &[("display", "none")]);
    css.push_str("}\n");
    css.push_str("@media (min-width: 68rem) {\n");
    rule(
        &mut css,
        ".studio-edit-layout, .studio-manage-layout",
        &[("grid-template-columns", "minmax(0, 1fr) 18rem")],
    );
    rule(
        &mut css,
        ".studio-list-context",
        &[("display", "grid"), ("margin-block-start", "4.375rem")],
    );
    css.push_str("}\n");
    mobile_workspace(&mut css);
    css
}

fn article_status(css: &mut String) {
    rule(
        css,
        ".studio-publication-badge",
        &[
            ("display", "inline-flex"),
            ("align-items", "center"),
            ("gap", ".3rem"),
            ("max-width", "8rem"),
            ("line-height", "1.35"),
        ],
    );
    rule(
        css,
        ".studio-publication-badge::before",
        &[
            ("content", "''"),
            ("flex", "0 0 .3125rem"),
            ("height", ".3125rem"),
            ("border-radius", "50%"),
            ("background", "currentColor"),
        ],
    );
    rule(
        css,
        ".studio-publication-badge[data-tone=published]",
        &[("background", "var(--wash)"), ("color", "var(--accent)")],
    );
    rule(
        css,
        ".studio-publication-badge[data-tone=changed]",
        &[
            (
                "background",
                "color-mix(in srgb, #c17a23 14%, var(--surface))",
            ),
            ("color", "color-mix(in srgb, #c17a23 32%, var(--ink))"),
        ],
    );
    rule(
        css,
        ".studio-publication-badge[data-tone=unknown]",
        &[("color", "var(--muted)")],
    );
    css.push_str("@media (min-width: 48rem) {\n");
    rule(
        css,
        ".studio-publication-list .studio-draft-row, .studio-publication-list .studio-list-caption",
        &[("grid-template-columns", "minmax(0, 1fr) 8rem 9rem 4rem")],
    );
    css.push_str("}\n");
}

fn article_filters(css: &mut String) {
    rule(
        css,
        ".studio-publication-filters",
        &[
            ("display", "grid"),
            ("grid-template-columns", "repeat(3, minmax(0, 1fr))"),
            ("gap", "2px"),
            ("padding", "3px"),
            ("border-radius", "16px"),
            ("background", "var(--wash)"),
        ],
    );
    let segment = ".studio-publication-filters .studio-button";
    rule(
        css,
        segment,
        &[
            ("padding-inline", "4px"),
            ("border-radius", "13px"),
            ("border-color", "transparent"),
            ("background", "transparent"),
            ("color", "var(--ink)"),
            ("font-weight", "500"),
        ],
    );
    rule(
        css,
        &format!("{segment}:hover"),
        &[("background", "var(--surface)")],
    );
    // The server-applied filter remains distinct from keyboard focus.
    rule(
        css,
        &format!("{segment}[aria-pressed='true']"),
        &[
            ("background", "var(--surface)"),
            ("border-color", "var(--accent)"),
            ("color", "var(--accent)"),
            ("font-weight", "700"),
        ],
    );
    rule(
        css,
        &format!("{segment}:focus-visible"),
        &[("outline-offset", "-5px")],
    );
    css.push_str("@media (min-width: 68rem) {\n");
    // The desktop group sizes to its content. Leave room for the inset focus ring.
    rule(css, segment, &[("padding-inline", ".75rem")]);
    rule(
        css,
        ".studio-title-filter",
        &[
            ("grid-template-columns", "minmax(0, 1fr) max-content"),
            ("align-items", "start"),
        ],
    );
    rule(
        css,
        ".studio-title-filter > label",
        &[("grid-column", "1 / -1")],
    );
    css.push_str("}\n");
}

fn draft_heading(css: &mut String) {
    rule(
        css,
        ".studio-editor-heading",
        &[
            ("padding-block-end", ".875rem"),
            ("border-block-end", "1px solid var(--line)"),
        ],
    );
    rule(
        css,
        ".studio-editor-heading-copy",
        &[("min-width", "0"), ("overflow-wrap", "anywhere")],
    );
    rule(
        css,
        ".studio-editor-heading .studio-back-icon",
        &[
            ("flex", "none"),
            ("gap", ".375rem"),
            ("padding-inline", ".75rem"),
            ("font-size", ".875rem"),
        ],
    );
    rule(css, ".studio-back-arrow", &[("font-size", "1.125rem")]);
    rule(
        css,
        ".studio-editor-commands",
        &[("justify-content", "flex-end")],
    );
    rule(css, ".studio-editor-commands:empty", &[("display", "none")]);
    rule(
        css,
        ".studio-preview-panel",
        &[("min-width", "0"), ("overflow-wrap", "anywhere")],
    );
    rule(
        css,
        ".studio-publication-panel > p + p",
        &[("margin-block-start", ".75rem")],
    );
    css.push_str("@media (max-width: 47.99rem) {\n");
    rule(
        css,
        ".studio-editor-heading",
        &[
            ("display", "grid"),
            ("grid-template-columns", "minmax(0, 1fr)"),
            ("gap", ".75rem"),
            ("padding-inline-end", "0"),
        ],
    );
    rule(
        css,
        ".studio-editor-heading-copy",
        &[("padding-inline-end", "4.25rem")],
    );
    rule(
        css,
        ".studio-editor-commands",
        &[("justify-content", "flex-start")],
    );
    rule(
        css,
        ".studio-editor-commands .studio-button",
        &[("font-size", ".875rem"), ("padding-inline", ".625rem")],
    );
    css.push_str("}\n");
}

fn live_editor(css: &mut String) {
    rule(css, ".studio-editor", &[("container-type", "inline-size")]);
    rule(
        css,
        ".studio-live-toolbar:not(:has(.studio-live-switch:not([hidden])))",
        &[("display", "none")],
    );
    rule(
        css,
        ".studio-live-toolbar",
        &[
            ("display", "flex"),
            ("align-items", "center"),
            ("justify-content", "space-between"),
            ("gap", ".375rem .75rem"),
            ("flex-wrap", "wrap"),
        ],
    );
    rule(
        css,
        ".studio-live-switch:not([hidden])",
        &[
            ("display", "inline-flex"),
            ("padding", ".2rem"),
            ("background", "var(--wash)"),
            ("border-radius", "999px"),
        ],
    );
    rule(
        css,
        ".studio-live-switch button",
        &[
            ("min-height", "44px"),
            ("border", "0"),
            ("border-radius", "999px"),
            ("padding-inline", "1.125rem"),
            ("font", "inherit"),
            ("cursor", "pointer"),
            ("color", "var(--muted)"),
            ("background", "transparent"),
        ],
    );
    rule(
        css,
        ".studio-live-switch button[aria-pressed=true]",
        &[
            ("color", "var(--accent)"),
            ("background", "var(--surface)"),
            ("font-weight", "650"),
        ],
    );
    rule(
        css,
        ".studio-editor-panes[data-live-view=write] .studio-live-page, .studio-editor-panes[data-live-view=preview] .studio-markdown-field",
        &[("display", "none")],
    );
    rule(
        css,
        ".studio-live-page",
        &[
            ("min-width", "0"),
            ("padding", "clamp(.75rem, 1.5vw, 1.25rem)"),
            ("border", "1px solid var(--line)"),
            ("border-radius", "1rem"),
            ("background", "var(--paper)"),
        ],
    );
    rule(
        css,
        ".studio-live-heading",
        &[
            ("margin-bottom", "1rem"),
            ("padding-bottom", ".65rem"),
            ("border-bottom", "1px solid var(--line)"),
        ],
    );
    rule(css, ".studio-live-heading h2", &[("font-size", "1rem")]);
    rule(css, ".studio-live-heading p", &[("font-size", ".78rem")]);
    rule(
        css,
        ".studio-live-page .prose",
        &[("min-width", "0"), ("font-size", ".95rem")],
    );
    css.push_str("@container (min-width: 40rem) {\n");
    rule(css, ".studio-live-toolbar", &[("display", "none")]);
    rule(
        css,
        ".studio-editor-panes[data-live-view]",
        &[
            ("display", "grid"),
            ("grid-template-columns", "minmax(0, 1fr) minmax(0, 1fr)"),
            ("gap", "1rem"),
            ("align-items", "start"),
        ],
    );
    rule(
        css,
        ".studio-live-switch:not([hidden])",
        &[("display", "none")],
    );
    rule(
        css,
        ".studio-editor-panes[data-live-view] .studio-markdown-field",
        &[("display", "grid")],
    );
    rule(
        css,
        ".studio-editor-panes[data-live-view] .studio-live-page:not([hidden])",
        &[
            ("display", "block"),
            ("min-height", "18rem"),
            ("max-height", "38rem"),
            ("overflow", "auto"),
        ],
    );
    css.push_str("}\n");
}

fn draft_navigation(css: &mut String) {
    rule(
        css,
        ".studio-editor-context, .studio-picker-nav",
        &[("display", "grid"), ("min-width", "0"), ("gap", ".65rem")],
    );
    rule(css, ".studio-picker-desktop", &[("display", "none")]);
    rule(
        css,
        ".studio-picker-desktop h2",
        &[("font-size", "1rem"), ("margin-bottom", ".7rem")],
    );
    rule(
        css,
        ".studio-picker-mobile > summary",
        &[
            ("display", "flex"),
            ("justify-content", "space-between"),
            ("border-radius", ".8rem"),
            ("list-style", "none"),
        ],
    );
    rule(
        css,
        ".studio-picker-mobile > summary::-webkit-details-marker",
        &[("display", "none")],
    );
    rule(
        css,
        ".studio-picker-mobile > summary::after",
        &[
            ("content", "\"\""),
            ("inline-size", ".45rem"),
            ("block-size", ".45rem"),
            ("border-inline-end", "2px solid currentColor"),
            ("border-block-end", "2px solid currentColor"),
            ("transform", "rotate(45deg)"),
            ("margin-inline-end", ".25rem"),
        ],
    );
    rule(
        css,
        ".studio-picker-mobile[open] > summary::after",
        &[("transform", "rotate(225deg)")],
    );
    rule(css, ".studio-picker-sheet", &[("margin-top", ".5rem")]);
    rule(
        css,
        ".studio-picker-list",
        &[
            ("list-style", "none"),
            ("margin", "0"),
            ("padding", ".25rem"),
            ("display", "grid"),
            ("gap", ".2rem"),
            ("max-block-size", "18rem"),
            ("overflow-y", "auto"),
            ("scrollbar-gutter", "stable"),
        ],
    );
    rule(
        css,
        ".studio-picker-item",
        &[
            ("display", "grid"),
            ("align-content", "center"),
            ("gap", ".2rem"),
            ("min-block-size", "44px"),
            ("padding", ".45rem .6rem"),
            ("border-radius", ".65rem"),
            ("border-inline-start", "3px solid transparent"),
            ("color", "var(--ink)"),
            ("text-decoration", "none"),
        ],
    );
    rule(
        css,
        ".studio-picker-item[aria-current=page]",
        &[
            ("background", "var(--selected)"),
            ("border-inline-start-color", "var(--accent)"),
            ("color", "var(--accent)"),
        ],
    );
    rule(
        css,
        "a.studio-picker-item:hover",
        &[("background", "var(--wash)"), ("color", "var(--accent)")],
    );
    rule(
        css,
        ".studio-picker-title",
        &[
            ("display", "-webkit-box"),
            ("-webkit-box-orient", "vertical"),
            ("-webkit-line-clamp", "2"),
            ("overflow", "hidden"),
            ("overflow-wrap", "anywhere"),
            ("font-weight", "650"),
        ],
    );
    rule(
        css,
        ".studio-picker-meta, .studio-picker-note",
        &[
            ("font-size", ".75rem"),
            ("color", "var(--muted)"),
            ("font-variant-numeric", "tabular-nums"),
        ],
    );
    rule(
        css,
        ".studio-picker-return",
        &[
            ("min-block-size", "44px"),
            ("border-top", "1px solid var(--line)"),
            ("padding-inline", ".3rem"),
        ],
    );
    css.push_str("@media (min-width: 68rem) {\n");
    rule(css, ".studio-picker-mobile", &[("display", "none")]);
    rule(css, ".studio-picker-desktop", &[("display", "block")]);
    css.push_str("}\n");
}

fn mobile_workspace(css: &mut String) {
    css.push_str("@media (max-width: 47.99rem) {\n");
    rule(
        css,
        ".studio-shell > .studio-rail",
        &[("display", "contents")],
    );
    rule(
        css,
        ".studio-shell .studio-rail > .studio-home, .studio-rail-footer",
        &[("display", "none")],
    );
    rule(css, ".studio-mobile-bar", &[("display", "flex")]);
    rule(
        css,
        ".studio-shell:has(.studio-list-masthead, .studio-editor-heading) .studio-mobile-bar",
        &[
            ("position", "absolute"),
            (
                "inset-block-start",
                "calc(.75rem + env(safe-area-inset-top))",
            ),
            ("inset-inline-end", "var(--studio-gap)"),
            ("padding", "0"),
            ("z-index", "40"),
        ],
    );
    rule(
        css,
        ".studio-shell:has(.studio-list-masthead, .studio-editor-heading) .studio-mobile-bar > .studio-home",
        &[("display", "none")],
    );
    rule(
        css,
        ".studio-list-masthead, .studio-editor-heading",
        &[
            ("padding-inline-end", "4.25rem"),
            ("padding-block-start", "env(safe-area-inset-top)"),
            ("gap", ".5rem"),
        ],
    );
    rule(
        css,
        ".studio .studio-editor-heading h1",
        &[("font-size", "1.125rem")],
    );
    rule(css, ".studio-editor-heading-copy", &[("gap", ".45rem")]);
    rule(
        css,
        ".studio-editor-commands .studio-button",
        &[("font-size", ".75rem"), ("padding-inline", ".5rem")],
    );
    rule(
        css,
        ".studio-workspace",
        &[("padding-bottom", "calc(7rem + env(safe-area-inset-bottom))")],
    );
    rule(
        css,
        ".studio-shell:has(.studio-editor-heading) .studio-workspace",
        &[("padding-bottom", "2.5rem")],
    );
    rule(
        css,
        ".studio-shell:has(.studio-editor-heading) .studio-nav",
        &[("display", "none")],
    );
    rule(
        css,
        "html.studio-document:has(.studio-shell):not(:has(.studio-editor-heading))",
        &[(
            "scroll-padding-block-end",
            "calc(7rem + env(safe-area-inset-bottom))",
        )],
    );
    rule(
        css,
        ".studio-shell .studio-nav",
        &[
            ("position", "fixed"),
            ("inset-inline", "0"),
            ("bottom", "calc(.75rem + env(safe-area-inset-bottom))"),
            ("width", "min(calc(100% - 2.25rem), 27.5rem)"),
            ("margin", "0 auto"),
            ("padding", ".3125rem .4375rem"),
            ("gap", ".1875rem"),
            ("z-index", "30"),
            ("background", "var(--surface)"),
            ("border", "1px solid var(--line)"),
            ("border-radius", "2.5rem"),
            ("box-shadow", "var(--dock-shadow)"),
        ],
    );
    rule(
        css,
        ".studio-shell .studio-nav a",
        &[
            ("flex-direction", "column"),
            ("justify-content", "center"),
            ("gap", ".2rem"),
            ("padding", ".3rem .2rem"),
            ("min-height", "3.5rem"),
            ("border-radius", "2rem"),
            ("font-size", ".75rem"),
        ],
    );
    rule(
        css,
        ".studio-list-panel .studio-row-time",
        &[("grid-column", "1"), ("grid-row", "2")],
    );
    rule(
        css,
        ".studio-list-panel .studio-draft-row > a",
        &[
            ("grid-column", "2"),
            ("grid-row", "2"),
            ("justify-self", "end"),
        ],
    );
    css.push_str("}\n");
}

fn layout(css: &mut String) {
    rule(
        css,
        "html.studio-document",
        &[("scroll-padding-block-end", "0")],
    );
    rule(
        css,
        "body.studio",
        &[
            ("padding-inline-start", "0"),
            ("--studio-gap", "clamp(1rem, 2.05vw, 1.875rem)"),
            ("--studio-radius", "1.75rem"),
            ("--studio-panel-padding", "clamp(1.1rem, 2.1vw, 1.75rem)"),
        ],
    );
    rule(
        css,
        ".studio .panel",
        &[
            ("border-radius", "var(--studio-radius)"),
            ("padding", "var(--studio-panel-padding)"),
        ],
    );
    rule(
        css,
        ".studio-shell",
        &[
            ("display", "grid"),
            ("grid-template-columns", "minmax(0, 1fr)"),
            ("align-items", "start"),
            ("min-height", "100dvh"),
        ],
    );
    rule(
        css,
        ".studio-rail",
        &[
            ("padding", "1rem var(--studio-gap)"),
            ("background", "var(--rail)"),
            ("border-bottom", "1px solid var(--line)"),
        ],
    );
    rule(
        css,
        ".studio-shell .studio-brand-mark",
        &[
            ("width", "1.75rem"),
            ("height", "1.75rem"),
            ("font-size", "1rem"),
            ("border-radius", ".45rem"),
        ],
    );
    rule(
        css,
        ".studio-shell .studio-brand strong",
        &[("font-size", "1rem")],
    );
    rule(
        css,
        ".studio-rail-footer",
        &[("margin-top", "auto"), ("padding", "1rem .5rem .25rem")],
    );
    rule(
        css,
        ".studio-mobile-bar",
        &[
            ("display", "none"),
            ("align-items", "center"),
            ("justify-content", "space-between"),
            ("gap", ".5rem"),
            ("padding-block", ".5rem"),
            ("font-weight", "650"),
        ],
    );
    rule(css, ".studio-quick-menu", &[("position", "relative")]);
    rule(
        css,
        ".studio-quick-menu summary",
        &[("list-style", "none"), ("cursor", "pointer")],
    );
    rule(
        css,
        ".studio-quick-panel",
        &[
            ("position", "absolute"),
            ("inset-inline-end", "0"),
            ("z-index", "40"),
            ("margin-top", ".375rem"),
            ("width", "max-content"),
            ("display", "grid"),
            ("gap", ".25rem"),
            ("box-shadow", "var(--dock-shadow)"),
        ],
    );
    rule(
        css,
        ".studio-home",
        &[("display", "block"), ("text-decoration", "none")],
    );
    rule(
        css,
        ".studio-brand",
        &[
            ("display", "flex"),
            ("align-items", "center"),
            ("gap", ".75rem"),
            ("color", "var(--ink)"),
            ("line-height", "1.25"),
        ],
    );
    rule(
        css,
        ".studio-brand-mark",
        &[
            ("display", "grid"),
            ("place-items", "center"),
            ("width", "2.75rem"),
            ("height", "2.75rem"),
            ("flex", "none"),
            ("border-radius", ".875rem"),
            ("background", "var(--accent)"),
            ("color", "var(--on-accent)"),
            ("font-family", "Georgia, serif"),
            ("font-size", "1.3rem"),
            ("font-weight", "700"),
        ],
    );
    rule(
        css,
        ".studio-brand strong",
        &[
            ("display", "block"),
            ("font-size", "1.125rem"),
            ("letter-spacing", "-.035em"),
        ],
    );
    rule(
        css,
        ".studio-brand strong + span",
        &[
            ("display", "block"),
            ("color", "var(--muted)"),
            ("font-size", ".8125rem"),
            ("margin-top", ".15rem"),
        ],
    );
    rule(
        css,
        ".studio-nav",
        &[
            ("margin-top", "1.125rem"),
            ("display", "grid"),
            ("grid-template-columns", "repeat(2, minmax(0, 1fr))"),
            ("gap", ".375rem"),
        ],
    );
    #[cfg(target_arch = "wasm32")]
    rule(
        css,
        ".studio-nav-cloud",
        &[("grid-template-columns", "repeat(3, minmax(0, 1fr))")],
    );
    rule(
        css,
        ".studio-nav a",
        &[
            ("display", "flex"),
            ("align-items", "center"),
            ("min-height", "44px"),
            ("gap", ".65rem"),
            ("padding", ".625rem .75rem"),
            ("border-radius", ".75rem"),
            ("text-decoration", "none"),
            ("color", "var(--muted)"),
        ],
    );
    rule(css, ".studio-nav a:hover", &[("background", "var(--wash)")]);
    rule(
        css,
        ".studio-nav a[aria-current]",
        &[
            ("background", "var(--selected)"),
            ("color", "var(--accent)"),
            ("font-weight", "700"),
        ],
    );
    rule(
        css,
        ".studio-nav .ui-icon",
        &[("width", "1.125rem"), ("height", "1.125rem")],
    );
    rule(
        css,
        ".studio-workspace",
        &[
            ("width", "100%"),
            ("max-width", "100rem"),
            ("margin-inline", "auto"),
            ("padding-inline", "var(--studio-gap)"),
            ("padding-bottom", "2.5rem"),
            ("min-width", "0"),
        ],
    );
    rule(
        css,
        ".studio-main",
        &[("margin-top", "clamp(.75rem, 1.4vw, 1.25rem)")],
    );
    rule(
        css,
        ".studio-page-heading",
        &[
            ("display", "flex"),
            ("align-items", "center"),
            ("justify-content", "space-between"),
            ("flex-wrap", "wrap"),
            ("gap", ".875rem"),
            ("margin-bottom", "1.125rem"),
        ],
    );
    rule(
        css,
        ".studio h1:where(:not(.article-headline h1))",
        &[
            ("font-size", "clamp(1.375rem, 2vw, 1.65rem)"),
            ("letter-spacing", "-.035em"),
            ("line-height", "1.3"),
        ],
    );
    rule(css, ".studio-page-heading p", &[("margin-top", ".375rem")]);
    rule(css, ".studio-muted", &[("color", "var(--muted)")]);
    rule(
        css,
        ".studio-login",
        &[
            ("min-height", "100dvh"),
            ("display", "grid"),
            ("place-items", "center"),
            ("padding", "1.25rem"),
        ],
    );
    rule(css, ".studio-signin", &[("width", "min(100%, 27rem)")]);
    rule(
        css,
        ".studio-signin > .studio-brand",
        &[("margin-bottom", "1.125rem")],
    );
    rule(
        css,
        ".studio-login-panel",
        &[
            ("width", "min(100%, 27rem)"),
            ("display", "grid"),
            ("gap", ".75rem"),
        ],
    );
}

fn controls(css: &mut String) {
    rule(
        css,
        ".studio-button",
        &[
            ("display", "inline-flex"),
            ("align-items", "center"),
            ("justify-content", "center"),
            ("min-height", "44px"),
            ("padding", ".5rem .875rem"),
            ("border", "1px solid var(--line)"),
            ("border-radius", "999px"),
            ("color", "var(--accent)"),
            ("background", "var(--surface)"),
            ("font", "inherit"),
            ("font-weight", "600"),
            ("text-decoration", "none"),
            ("cursor", "pointer"),
        ],
    );
    rule(
        css,
        ".studio-button:hover",
        &[("background", "var(--wash)")],
    );
    rule(
        css,
        ".studio-button.is-primary",
        &[
            ("color", "var(--on-accent)"),
            ("background", "var(--accent)"),
            ("border-color", "var(--accent)"),
        ],
    );
    rule(
        css,
        ".studio-button.is-primary:hover",
        &[(
            "background",
            "color-mix(in srgb, var(--accent), var(--ink) 10%)",
        )],
    );
    rule(
        css,
        ".studio-login-form, .studio-field",
        &[("display", "grid"), ("gap", ".45rem"), ("min-width", "0")],
    );
    rule(css, ".studio-login-form", &[("margin-top", ".375rem")]);
    rule(css, ".studio-login-form button", &[("margin-top", ".5rem")]);
    #[cfg(target_arch = "wasm32")]
    rule(
        css,
        ".studio-media-reference",
        &[("overflow-wrap", "anywhere")],
    );
    rule(
        css,
        ".studio-media-grid",
        &[
            ("display", "grid"),
            (
                "grid-template-columns",
                "repeat(auto-fit,minmax(min(100%,13rem),1fr))",
            ),
            ("gap", ".75rem"),
            ("margin", "0"),
            ("padding", "0"),
            ("list-style", "none"),
        ],
    );
    rule(
        css,
        ".studio-media-card",
        &[
            ("display", "grid"),
            ("gap", ".375rem"),
            ("align-content", "start"),
            ("min-width", "0"),
            ("padding", ".75rem"),
            ("border-radius", ".875rem"),
            ("overflow-wrap", "anywhere"),
        ],
    );
    rule(
        css,
        ".studio-media-card img",
        &[
            ("display", "block"),
            ("width", "100%"),
            ("height", "8rem"),
            ("object-fit", "contain"),
            ("background", "var(--paper)"),
            ("border-radius", ".625rem"),
        ],
    );
    rule(
        css,
        ".studio-workspace-status",
        &[
            ("position", "absolute"),
            ("width", "1px"),
            ("height", "1px"),
            ("overflow", "hidden"),
            ("clip-path", "inset(50%)"),
        ],
    );
    rule(
        css,
        ".studio-image-dialog",
        &[
            ("width", "min(92vw,50rem)"),
            ("max-height", "90vh"),
            ("color", "var(--ink)"),
            ("padding", "1rem"),
        ],
    );
    rule(
        css,
        ".studio-image-dialog::backdrop",
        &[("background", "rgba(24,18,14,.50)")],
    );
    rule(
        css,
        ".studio-image-dialog img",
        &[
            ("display", "block"),
            ("max-width", "100%"),
            ("max-height", "75vh"),
            ("margin", ".75rem auto 0"),
            ("object-fit", "contain"),
        ],
    );
    rule(css, ".studio label", &[("font-weight", "600")]);
    rule(
        css,
        ".studio :is(input:not([type=hidden]), textarea, select)",
        &[
            ("width", "100%"),
            ("min-width", "0"),
            ("min-height", "44px"),
            ("padding", ".625rem .75rem"),
            ("border", "1px solid var(--line)"),
            ("border-radius", ".75rem"),
            ("background", "var(--paper)"),
            ("color", "var(--ink)"),
            ("font", "inherit"),
            ("font-size", "1rem"),
        ],
    );
    rule(css, ".studio textarea", &[("resize", "vertical")]);
    rule(
        css,
        ".studio-back",
        &[
            ("display", "inline-flex"),
            ("align-items", "center"),
            ("gap", ".375rem"),
            ("min-height", "44px"),
            ("color", "var(--accent)"),
            ("text-decoration", "none"),
        ],
    );
    rule(
        css,
        ".studio-back:hover",
        &[("text-decoration", "underline")],
    );
}

fn content(css: &mut String) {
    rule(
        css,
        ".studio-pager",
        &[
            ("display", "flex"),
            ("gap", ".5rem"),
            ("margin-top", "1rem"),
        ],
    );
    rule(
        css,
        ".studio-edit-layout, .studio-manage-layout",
        &[
            ("display", "grid"),
            ("grid-template-columns", "minmax(0, 1fr)"),
            ("align-items", "start"),
            ("gap", "1.25rem"),
        ],
    );
    rule(css, ".studio-list-panel", &[("min-width", "0")]);
    rule(
        css,
        ".studio-list-heading",
        &[
            ("display", "grid"),
            ("gap", ".25rem"),
            ("margin-bottom", "1rem"),
        ],
    );
    rule(
        css,
        ".studio-list-heading h2",
        &[("font-size", "clamp(1.25rem, 1.8vw, 1.45rem)")],
    );
    rule(
        css,
        "#studio-applied-keyword",
        &[("overflow-wrap", "anywhere")],
    );
    rule(
        css,
        ".studio-clear-keyword",
        &[
            ("padding-inline", ".625rem"),
            ("text-decoration", "underline"),
            ("text-underline-offset", ".2em"),
        ],
    );
    rule(css, ".studio-list-context h2", &[("font-size", "1.05rem")]);
    rule(
        css,
        ".studio-title-filter",
        &[
            ("display", "grid"),
            ("gap", ".375rem"),
            ("padding", ".25rem .625rem .75rem"),
        ],
    );
    rule(
        css,
        ".studio-title-filter-controls",
        &[("display", "flex"), ("flex-wrap", "wrap"), ("gap", ".5rem")],
    );
    rule(
        css,
        ".studio-title-filter-controls input",
        &[("flex", "1 1 8rem")],
    );
    rule(
        css,
        ".studio .studio-list-surface",
        &[("padding", "clamp(.65rem, 1.4vw, 1.2rem)")],
    );
    rule(
        css,
        ".studio-list-context",
        &[
            ("display", "none"),
            ("gap", ".5rem"),
            ("overflow-wrap", "anywhere"),
        ],
    );
    rule(
        css,
        ".studio-list-caption",
        &[
            ("display", "none"),
            ("gap", ".5rem .85rem"),
            ("color", "var(--muted)"),
            ("font-size", ".75rem"),
            ("padding", ".5rem .625rem"),
            ("border-bottom", "1px solid var(--line)"),
        ],
    );
    rule(
        css,
        ".studio-list-panel .studio-draft-row",
        &[
            ("min-height", "5rem"),
            ("padding-inline", ".625rem"),
            ("gap", ".5rem .85rem"),
        ],
    );
    rule(
        css,
        ".studio-list-panel .studio-draft-row:first-child",
        &[
            ("background", "var(--selected)"),
            ("border-radius", "1.125rem"),
        ],
    );
    rule(
        css,
        ".studio-list-panel .studio-draft-row:nth-child(2)",
        &[("border-top-color", "transparent")],
    );
    rule(
        css,
        ".studio-saved-badge",
        &[
            ("justify-self", "start"),
            ("padding", ".2rem .55rem"),
            ("border-radius", "999px"),
            ("background", "var(--surface)"),
            ("color", "var(--accent)"),
            ("font-size", ".75rem"),
        ],
    );
    rule(
        css,
        ".studio-empty",
        &[
            ("padding", "clamp(1.375rem, 4vw, 2.5rem) .5rem"),
            ("color", "var(--muted)"),
        ],
    );
    rule(
        css,
        ".studio-empty > .studio-button",
        &[("margin-block-start", ".75rem")],
    );
    rule(
        css,
        ".studio-filter-empty h3",
        &[
            ("color", "var(--ink)"),
            ("font-size", "1rem"),
            ("margin-bottom", ".25rem"),
        ],
    );
    rule(
        css,
        ".studio-draft-list",
        &[("list-style", "none"), ("padding", "0"), ("margin", "0")],
    );
    rule(
        css,
        ".studio-draft-row",
        &[
            ("display", "grid"),
            ("grid-template-columns", "minmax(0, 1fr) max-content"),
            ("align-items", "center"),
            ("gap", ".25rem 1rem"),
            ("padding", ".75rem 0"),
        ],
    );
    rule(
        css,
        ".studio-draft-row + .studio-draft-row",
        &[("border-top", "1px solid var(--line)")],
    );
    rule(
        css,
        ".studio-draft-name :is(h2, h3)",
        &[("font-size", ".95rem"), ("overflow-wrap", "anywhere")],
    );
    rule(
        css,
        ".studio-draft-name a",
        &[
            ("display", "inline-flex"),
            ("min-height", "44px"),
            ("align-items", "center"),
            ("color", "var(--ink)"),
            ("text-decoration", "none"),
        ],
    );
    rule(
        css,
        ".studio-draft-name a:hover",
        &[("color", "var(--accent)"), ("text-decoration", "underline")],
    );
    rule(
        css,
        ".studio-row-time",
        &[
            ("font-size", ".8125rem"),
            ("font-variant-numeric", "tabular-nums"),
        ],
    );
    rule(
        css,
        ".studio-edit-grid",
        &[
            ("display", "grid"),
            ("grid-template-columns", "minmax(0, 1fr)"),
            ("align-items", "start"),
            ("gap", "1rem"),
        ],
    );
    rule(
        css,
        ".studio-editor",
        &[("display", "grid"), ("gap", "1rem")],
    );
    rule(
        css,
        ".studio-editor-commands",
        &[("display", "flex"), ("gap", ".5rem"), ("flex-wrap", "wrap")],
    );
    rule(
        css,
        ".studio-editor-heading-copy",
        &[
            ("display", "flex"),
            ("gap", ".65rem"),
            ("align-items", "center"),
        ],
    );
    rule(
        css,
        ".studio-editor-heading .studio-back-icon",
        &[
            ("min-width", "44px"),
            ("padding", "0"),
            ("font-size", "1.125rem"),
        ],
    );
    rule(
        css,
        ".studio-edit-grid .studio-editor-heading",
        &[("margin-bottom", ".25rem")],
    );
    rule(
        css,
        ".studio-editor-document",
        &[("display", "grid"), ("gap", ".25rem"), ("min-width", "0")],
    );
    rule(
        css,
        ".studio-editor-document input#draft-title",
        &[
            ("font-size", "clamp(1.4rem, 2.5vw, 1.9rem)"),
            ("font-weight", "700"),
            ("padding-inline", ".2rem"),
            ("border-color", "transparent"),
            ("background", "transparent"),
        ],
    );
    rule(
        css,
        ".studio-editor-document textarea#draft-summary",
        &[
            ("min-height", "2.75rem"),
            ("color", "var(--muted)"),
            ("padding-inline", ".2rem"),
            ("border-color", "transparent"),
            ("background", "transparent"),
        ],
    );
    rule(
        css,
        ".studio-document-label",
        &[
            ("position", "absolute"),
            ("inline-size", "1px"),
            ("block-size", "1px"),
            ("overflow", "hidden"),
            ("clip-path", "inset(50%)"),
            ("white-space", "nowrap"),
        ],
    );
    rule(
        css,
        ".studio-state-dot",
        &[
            ("width", ".45rem"),
            ("height", ".45rem"),
            ("border-radius", "50%"),
            ("background", "var(--accent)"),
        ],
    );
    rule(
        css,
        ".studio-editor-views",
        &[
            ("display", "flex"),
            ("width", "fit-content"),
            ("max-width", "100%"),
            ("padding", ".2rem"),
            ("border-radius", "1.5rem"),
            ("background", "var(--wash)"),
            ("margin-bottom", ".75rem"),
        ],
    );
    rule(
        css,
        ".studio-editor-views a",
        &[
            ("display", "flex"),
            ("align-items", "center"),
            ("min-height", "44px"),
            ("padding-inline", ".9rem"),
            ("border-radius", "999px"),
            ("text-decoration", "none"),
            ("color", "var(--muted)"),
            ("font-size", ".875rem"),
        ],
    );
    rule(
        css,
        ".studio-editor-views a[aria-current]",
        &[
            ("background", "var(--surface)"),
            ("color", "var(--ink)"),
            ("font-weight", "650"),
        ],
    );
    rule(
        css,
        ".studio-markdown-field textarea",
        &[
            ("min-height", "clamp(18rem, 51vh, 32rem)"),
            ("font-family", "ui-monospace, Consolas, monospace"),
            ("line-height", "1.7"),
        ],
    );
    rule(
        css,
        ".studio-editor-actions",
        &[("display", "grid"), ("gap", ".75rem")],
    );
    rule(css, ".studio-editor-actions h2", &[("font-size", "1rem")]);
    rule(
        css,
        ".studio-save-state",
        &[
            ("display", "flex"),
            ("align-items", "center"),
            ("flex-wrap", "wrap"),
            ("gap", ".4rem .65rem"),
            ("color", "var(--muted)"),
            ("font-size", ".875rem"),
            ("font-variant-numeric", "tabular-nums"),
        ],
    );
    rule(
        css,
        ".studio-save-state strong",
        &[("color", "var(--accent)")],
    );
    rule(
        css,
        ".studio-save-error",
        &[
            ("background", "var(--wash)"),
            ("border-inline-start", "3px solid var(--accent)"),
            ("border-radius", ".625rem"),
            ("padding", ".7rem .85rem"),
            ("color", "var(--ink)"),
        ],
    );
    rule(css, ".studio-edit-error", &[("grid-column", "1 / -1")]);
    rule(css, ".studio-preview-panel", &[("max-width", "49rem")]);
    rule(
        css,
        ".studio-preview-heading",
        &[
            ("display", "grid"),
            ("gap", ".75rem"),
            ("padding-bottom", "1.25rem"),
            ("margin-bottom", "1.25rem"),
            ("border-bottom", "1px solid var(--line)"),
        ],
    );
    rule(
        css,
        ".studio-preview-heading h2",
        &[
            (
                "font-family",
                "var(--reading-override, 'Noto Serif CJK SC', 'Songti SC', serif)",
            ),
            ("font-size", "clamp(1.375rem, 3.5vw, 2rem)"),
        ],
    );
    rule(
        css,
        ".studio-preview-summary",
        &[("color", "var(--muted)"), ("font-size", "1rem")],
    );
}
