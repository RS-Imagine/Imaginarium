use crate::theme::{self, rule};

pub(super) fn studio_stylesheet() -> String {
    let mut css = stylesheet();
    draft_heading(&mut css);
    live_editor(&mut css);
    draft_navigation(&mut css);
    article_editor(&mut css);
    article_filters(&mut css);
    article_status(&mut css);
    short_notes(&mut css);

    publish_action(&mut css);
    article_tools(&mut css);
    overview(&mut css);
    css
}

pub(super) fn stylesheet() -> String {
    // Use the same tokens and primitives, without public archive, calendar or search features.
    let mut css = theme::stylesheet_for(theme::Surface::Studio);
    layout(&mut css);
    preferences(&mut css);
    controls(&mut css);
    content(&mut css);

    css.push_str("@media (min-width: 48rem) {\n");
    rule(&mut css, ".studio-mobile-bar", &[("display", "none")]);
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
    css.push_str("}\n");
    css.push_str("@media (min-width: 68rem) {\n");
    rule(
        &mut css,
        ".studio-manage-layout",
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

fn short_notes(css: &mut String) {
    css.push_str(
        r#"
#studio-short-workbench {
  display: grid; gap: var(--stack-gap); align-items: start;
  grid-template-columns: minmax(0,1.35fr) minmax(21rem,1fr);
}
#studio-short-list, #studio-short-composer, .studio-short-editor { min-width: 0; }
#studio-short-list .studio-list-masthead { margin-bottom: .65rem; }
#studio-short-list .studio-list-heading {
  display: flex; flex-wrap: wrap; align-items: baseline; gap: .5rem; margin-bottom: .5rem;
  font-size: .875rem;
}
#studio-short-list .studio-list-heading h2 { font-size: .95rem; }
#studio-short-list .studio-list-surface { display: contents; }
#studio-short-list .studio-title-filter { grid-template-columns: minmax(0,1fr); padding: 0; margin-bottom: .875rem; }
#studio-short-list .studio-title-filter-controls { min-width: 0; }
#studio-short-list .studio-title-filter input { min-width: 0; }
#studio-short-list .studio-title-filter > label { font-size: .875rem; color: var(--muted); }
#studio-short-list .studio-draft-list {
  display: grid; gap: var(--card-gap); max-height: max(17rem,calc(100dvh - 17.75rem)); overflow: auto;
  scrollbar-width: thin; padding: .25rem; margin: -.25rem; scroll-padding: .25rem;
}
.studio-short-card {
  display: grid; gap: var(--card-gap); padding: var(--inset); overflow-wrap: anywhere;
  border-radius: var(--tile-radius); background: var(--surface);
  scroll-margin-block: .75rem;
}
.studio-short-card:has(.studio-short-body[aria-current]) {
  background: var(--accent-soft); --studio-soft: var(--surface); --muted: var(--accent);
}
.studio-short-meta, .studio-short-card .studio-actions {
  display: flex; flex-wrap: wrap; align-items: center; gap: .4rem .6rem;
  font-size: var(--meta-size);
}
.studio-short-meta strong { color: var(--ink); font: 700 var(--pill-name-size)/1.25 var(--rounded); }
.studio-short-meta .studio-publication-badge { max-width: 100%; white-space: nowrap; }
.studio-short-card .studio-button { font-size: .875rem; padding-inline: .75rem; }
.studio-short-body {
  display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 3; overflow: hidden;
  font-size: var(--body-size); line-height: 1.65; color: var(--text); text-decoration: none; white-space: pre-line;
}
.studio-short-body:hover { color: var(--cocoa-deep); }
#studio-short-composer { scroll-margin-top: .75rem; }
.studio-short-editor { width: min(100%,42rem); margin-inline: auto; gap: .625rem; }
.studio-short-editor .studio-editor { padding: clamp(.875rem,1.45vw,1.4rem); gap: .875rem; }
.studio-short-editor .studio-editor-heading {
  margin: 0; border: 0; padding: 0; display: flex; flex-wrap: wrap; justify-content: flex-start;
}
.studio-short-fields { display: grid; gap: .75rem; }
.studio-short-fields .studio-field:has(#draft-date) { order: -1; }
.studio-short-fields #draft-date { font-variant-numeric: tabular-nums; }
.studio-short-editor .studio-markdown-field textarea {
  min-height: 10rem; height: clamp(11rem,24dvh,19rem); font-family: inherit;
}
.studio-short-editor .studio-field small, .studio-short-editor #studio-preview-length { color: var(--muted); font-size: .8125rem; }
.studio-short-editor .studio-save-state { min-height: 2.75rem; }
@media (min-width:48rem) {
  #studio-short-composer { position: sticky; top: .875rem; }
  #studio-short-workbench:has(.studio-pager) .studio-draft-list { max-height: max(17rem,calc(100dvh - 21.5rem)); }
}
@media (width < 48rem) {
  /* Flatten only the list boxes. The one real editor follows the selected
     card. For a new note all cards follow the editor, below the toolbar. */
  #studio-short-workbench { grid-template-columns: minmax(0,1fr); gap: var(--card-gap); }
  #studio-short-list, #studio-short-list :is(.studio-short-list,.studio-list-panel,.studio-draft-list) { display: contents; }
  #studio-short-list :is(.studio-list-masthead,.studio-list-heading,.studio-title-filter) { margin-bottom: 0; }
  #studio-short-composer { order: 1; }
  #studio-short-composer:not([data-open]) { display: none; }
  #studio-short-list .studio-draft-list:not(:has(.studio-short-body[aria-current])) .studio-short-card,
  .studio-short-card:has(.studio-short-body[aria-current]) ~ .studio-short-card,
  #studio-short-list :is(.studio-pager,.studio-empty) { order: 2; }
  .studio-short-editor .studio-save-state { min-height: 0; }
  @media (prefers-reduced-motion:no-preference) and (forced-colors:none) {
    html:has(#studio-short-composer[data-open]) { scroll-behavior: smooth; }
  }
}
@media (prefers-reduced-motion:no-preference) and (forced-colors:none) {
  #studio-short-composer[data-open] > :not(dialog) { animation: var(--im-view-enter); }
  .studio-short-card { transition: background-color var(--im-fast) var(--im-ease); }
}
"#,
    );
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
        &[
            ("background", "var(--accent-soft)"),
            ("color", "var(--accent)"),
        ],
    );
    rule(
        css,
        ".studio-publication-badge[data-tone=changed]",
        &[
            (
                "background",
                "color-mix(in srgb, var(--caramel) 18%, var(--surface))",
            ),
            ("color", "var(--cocoa-deep)"),
        ],
    );
    rule(
        css,
        ".studio-publication-badge[data-tone=unknown]",
        &[("color", "var(--muted)")],
    );
    rule(
        css,
        ".studio-publication-badge[data-tone=changed]::before",
        &[("background", "var(--caramel)")],
    );
    css.push_str("@media (min-width: 48rem) {\n");
    rule(
        css,
        ".studio-publication-list .studio-draft-row, .studio-publication-list .studio-list-caption",
        &[("grid-template-columns", "minmax(0, 1fr) 8rem 9rem 4.5rem")],
    );
    css.push_str("}\n");
}

fn article_filters(css: &mut String) {
    css.push_str(
        r#"
.studio-draft-name { min-width: 0; overflow-wrap: anywhere; }
.studio-draft-name small { display: block; padding-bottom: .35rem; font-size: .75rem; }
.studio-article-selection:not([hidden]) { display: grid; gap: .65rem; scroll-margin-block: 5rem; }
.studio-article-selection p { font-size: .85rem; }
@media (min-width: 68rem) {
  .studio-list-context { position: sticky; top: 1rem; }
}
"#,
    );
    rule(
        css,
        ".studio-publication-filters",
        &[
            ("display", "grid"),
            ("grid-template-columns", "repeat(3, minmax(0, 1fr))"),
            ("gap", ".375rem"),
        ],
    );
    let segment = ".studio-publication-filters .studio-button";
    rule(
        css,
        segment,
        &[
            ("padding-inline", "4px"),
            ("background", "var(--surface)"),
            ("color", "var(--ink)"),
            ("font-size", "var(--eyebrow-size)"),
            ("font-variant-numeric", "tabular-nums"),
        ],
    );
    rule(
        css,
        &format!("{segment}:hover"),
        &[("background", "var(--accent-quiet)")],
    );
    // The server-applied filter remains distinct from keyboard focus.
    rule(
        css,
        &format!("{segment}[aria-pressed='true']"),
        &[
            ("background", "var(--accent-fill)"),
            ("color", "var(--accent-on-fill)"),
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
            ("gap", ".25rem"),
            ("padding", ".1875rem"),
            ("background", "var(--paper)"),
            ("border-radius", "var(--pill)"),
        ],
    );
    rule(
        css,
        ".studio-live-switch button",
        &[
            ("min-height", "44px"),
            ("border", "0"),
            ("padding-inline", "1.125rem"),
            ("font", "700 var(--eyebrow-size)/1.25 var(--rounded)"),
            ("cursor", "pointer"),
            ("color", "var(--muted)"),
            ("background", "transparent"),
        ],
    );
    rule(
        css,
        ".studio-live-switch button[aria-pressed=true]",
        &[
            ("color", "var(--accent-on-fill)"),
            ("background", "var(--accent-fill)"),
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
            ("border-radius", "var(--nook-radius)"),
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

    rule(
        css,
        ".studio-short-editor .studio-editor-panes[data-live-view]",
        &[
            ("display", "grid"),
            ("grid-template-columns", "minmax(0, 1fr) minmax(0, 1fr)"),
            ("gap", "1rem"),
            ("align-items", "start"),
        ],
    );
    rule(
        css,
        ".studio-short-editor .studio-live-switch:not([hidden])",
        &[("display", "none")],
    );
    rule(
        css,
        ".studio-short-editor .studio-editor-panes[data-live-view] .studio-markdown-field",
        &[("display", "grid")],
    );
    rule(
        css,
        ".studio-short-editor .studio-editor-panes[data-live-view] .studio-live-page:not([hidden])",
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
        ".studio-picker-nav",
        &[("display", "grid"), ("min-width", "0"), ("gap", ".65rem")],
    );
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
            ("border-radius", "var(--day-radius)"),
            ("color", "var(--ink)"),
            ("text-decoration", "none"),
        ],
    );
    rule(
        css,
        ".studio-picker-item[aria-current=page]",
        &[
            ("background", "var(--accent-soft)"),
            ("color", "var(--ink)"),
            ("--muted", "var(--accent)"),
        ],
    );
    rule(
        css,
        "a.studio-picker-item:hover",
        &[
            ("background", "var(--accent-quiet)"),
            ("color", "var(--accent)"),
        ],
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
}

// The same form and textarea survive saves and view changes. The right
// column becomes the third tab only once the browser module is ready.
fn article_editor(css: &mut String) {
    rule(
        css,
        ".studio-article-editor [hidden], .studio-article-editor .studio-back-label, .studio-article-editor:has([data-live-view]) .studio-fallback-preview",
        &[("display", "none")],
    );
    rule(
        css,
        ".studio-article-editor .studio-editor-heading",
        &[
            ("position", "sticky"),
            ("top", "env(safe-area-inset-top,0px)"),
            ("z-index", "4"),
            ("padding-block", ".55rem"),
            ("margin", "0"),
            ("gap", ".4rem"),
            ("display", "flex"),
            ("flex-wrap", "nowrap"),
            ("background", "var(--paper)"),
            ("border-radius", "var(--pill)"),
        ],
    );
    // Keep focus targets clear of the one sticky action row. No background
    // layer on the fixed header: the page canvas itself separates the text.
    css.push_str(
        r#"
.studio-article-editor .studio-editor-document :is(input,textarea) {
  scroll-margin-block-start: calc(44px + 1.85rem + env(safe-area-inset-top,0px));
}
.studio-shell:not([data-workbench-ready]) .studio-article-editor:has(.studio-editor-document :focus) .studio-editor-heading {
  position: relative; top: auto;
}
"#,
    );
    rule(
        css,
        ".studio-article-editor .studio-editor-heading .studio-back-icon",
        &[("padding", "0"), ("width", "44px")],
    );
    rule(
        css,
        ".studio-article-editor .studio-editor-heading-copy, .studio-article-editor .studio-editor-commands",
        &[
            ("gap", ".35rem"),
            ("flex-wrap", "nowrap"),
            ("white-space", "nowrap"),
        ],
    );
    rule(
        css,
        ".studio-article-editor .studio-editor, .studio-editor-panes, #studio-article-context > *",
        &[("min-width", "0"), ("overflow-wrap", "anywhere")],
    );
    rule(
        css,
        ".studio-article-editor .studio-editor",
        &[
            ("padding", "clamp(.65rem,1.55vw,1.35rem)"),
            ("gap", ".75rem"),
        ],
    );
    rule(
        css,
        ".studio-article-editor .studio-live-switch:not([hidden])",
        &[
            ("order", "-1"),
            ("display", "grid"),
            ("grid-template-columns", "repeat(3,minmax(0,1fr))"),
            ("min-width", "0"),
        ],
    );
    rule(
        css,
        ".studio-article-editor .studio-live-switch button",
        &[
            ("padding-inline", ".5rem"),
            ("font-size", ".875rem"),
            ("white-space", "nowrap"),
        ],
    );
    rule(
        css,
        ".studio-article-editor :is(.studio-markdown-field textarea,.studio-live-page)",
        &[
            ("min-width", "0"),
            ("background", "transparent"),
            ("padding", ".5rem"),
            ("min-height", "clamp(18rem,51dvh,32rem)"),
        ],
    );
    rule(
        css,
        ".studio-article-editor .studio-live-page",
        &[("max-height", "max(20rem,62dvh)"), ("overflow", "auto")],
    );
    rule(
        css,
        ".studio-article-editor .studio-live-page .prose",
        &[("font-size", "1.04rem"), ("line-height", "1.95")],
    );
    rule(
        css,
        ".studio-article-editor :is(.studio-live-heading,.studio-markdown-field label)",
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
        ".studio-article-count",
        &[
            ("display", "flex"),
            ("justify-content", "space-between"),
            ("font-size", ".78rem"),
            ("padding-top", ".6rem"),
            ("border-top", "1px solid var(--line)"),
        ],
    );
    css.push_str(r#"
#studio-article-context {
  display: grid; gap: var(--card-gap); padding: 0; background: transparent;
  font-size: .875rem; line-height: 1.5; container-type: inline-size;
}
#studio-article-context > * {
  padding: .5rem var(--inset); border-radius: var(--tile-radius); background: var(--surface);
}
#studio-article-context h2 { font: 700 var(--card-title-size)/1.2 var(--rounded); }
#studio-article-context > details > summary, .studio-release-heading, .studio-release-actions {
  display: flex; align-items: center; justify-content: space-between; gap: .5rem; min-height: 44px;
}
#studio-article-context > details > summary { margin-inline: -.5rem; padding-inline: .5rem .75rem; }
#studio-article-context > details[open] > summary { margin-bottom: .5rem; }
#studio-article-context > details[open] { padding-bottom: var(--inset); }
#studio-article-context .studio-editor-actions { gap: .5rem; }
#studio-article-context .studio-field, #studio-byline-tools { min-width: 0; grid-template-columns: minmax(0,1fr); }
#studio-article-context .studio-field { gap: .25rem; }
#studio-article-context .studio-field input { padding: .45rem .6rem; }
.studio-date { position: relative; min-width: 0; }
.studio-calendar { display: none; }
[data-workbench-ready] .studio-calendar {
  position: absolute; inset: 0 0 0 auto; width: 44px; display: grid; place-items: center;
  border-radius: var(--nook-radius); overflow: hidden;
}
.studio-calendar .ui-icon { width: 18px; height: 18px; }
.studio-calendar:focus-within { outline: 2px solid var(--accent); outline-offset: -3px; }
#studio-article-context .studio-calendar input {
  position: absolute; inset: 0; height: 100%; opacity: 0; cursor: pointer; padding: 0;
}
#studio-article-context .studio-date > input { padding-right: 44px; font-variant-numeric: tabular-nums; }
#studio-article-context small { font-size: .8125rem; font-weight: 400; }
@container (min-width: 14rem) {
  #studio-article-context .studio-field:has(> .studio-date) {
    grid-template-columns: 4em minmax(0,1fr); align-items: center; column-gap: .75rem;
  }
  #studio-article-context #draft-date-hint { grid-column: 1 / -1; }
  #studio-article-context label small { display: block; }
}
#studio-article-context button.studio-back {
  width: fit-content; background: none; border: 0; font: inherit; cursor: pointer; padding: 0;
}
#studio-download-draft::before { content: "↓"; font-size: 1.1rem; }
.studio-release-heading, .studio-release-actions { flex-wrap: wrap; }
.studio-release-heading .studio-publication-badge {
  display: inline-grid; grid-template-columns: .3125rem auto;
  max-width: 100%; background: var(--accent-soft);
}
.studio-article-release .is-danger, .studio-delete-draft :is(summary,.is-danger) {
  color: color-mix(in srgb,#d23337 58%,var(--ink));
}
.studio-delete-draft { min-width: 0; font-size: .875rem; }
.studio-delete-draft[open] { flex-basis: 100%; }
.studio-delete-draft summary {
  display: flex; align-items: center; gap: .5rem; min-height: 44px; width: fit-content; padding-inline: 0;
}
.studio-delete-draft p { margin: 0 0 .5rem; }
.studio-delete-draft .studio-button { background: var(--paper); }
.studio-article-release small { display: block; padding-bottom: .45rem; }
#studio-byline-tools summary {
  display: flex; align-items: center; gap: .6rem; min-height: 44px;
}
:where(#studio-byline-tools) > summary { background: var(--accent-soft); padding: .5rem .75rem; }
#studio-byline-current { flex: 1; color: var(--cocoa-deep); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
#studio-byline-options { margin-top: .45rem; }
.studio-byline-row {
  display: flex; gap: .4rem; flex-wrap: wrap; max-height: min(35dvh,16rem); overflow: auto;
  padding: .35rem; margin: -.35rem;
}
.studio-byline-row:empty, .studio-byline-row:not(:empty) + small { display: none; }
.studio-byline-row .studio-button {
  max-width: 100%; overflow-wrap: anywhere; font-size: .875rem; padding-inline: .75rem;
}
#studio-byline-tools .studio-button[aria-pressed=true] {
  color: var(--accent-on-fill); background: var(--accent-fill);
}
@media (hover: hover) and (pointer: fine) {
  #studio-byline-tools .studio-button[aria-pressed=true]:hover { background: var(--accent-hover); }
}
.studio-byline-row .studio-button::before {
  content: ""; width: .4rem; height: .7rem; margin: -.15rem .5rem 0 0;
  flex: none; rotate: 45deg; border: solid currentColor; border-width: 0 2px 2px 0;
}
.studio-byline-row .studio-button[aria-pressed=false]::before { border-width: 1px; width: .7rem; border-radius: 50%; margin-right: .2rem; opacity: .55; }
#studio-byline-manual summary { width: fit-content; color: var(--muted); font-size: .8125rem; }
"#);
    css.push_str("@media (min-width:62rem) {");
    rule(
        css,
        ".studio-article-editor",
        &[
            ("grid-template-columns", "minmax(0,1fr) minmax(17rem,24%)"),
            ("grid-template-rows", "auto auto 1fr"),
        ],
    );
    rule(
        css,
        ".studio-article-editor .studio-editor-heading",
        &[("grid-column", "1 / -1")],
    );
    rule(
        css,
        ".studio-article-editor .studio-edit-layout",
        &[("display", "contents")],
    );
    rule(
        css,
        ".studio-article-editor :is(.studio-editor-document,.studio-editor)",
        &[("grid-column", "1")],
    );
    rule(
        css,
        "#studio-article-context",
        &[("grid-column", "2"), ("grid-row", "2 / span 2")],
    );
    rule(
        css,
        ".studio-article-editor:has(.studio-edit-error) #studio-article-context",
        &[("grid-row", "3 / span 2")],
    );
    rule(css, "#studio-show-info", &[("display", "none")]);
    rule(
        css,
        ".studio-editor-panes[data-live-view=split]",
        &[
            ("display", "grid"),
            ("grid-template-columns", "repeat(2,minmax(0,1fr))"),
            ("gap", ".75rem"),
            ("align-items", "start"),
        ],
    );
    rule(
        css,
        ".studio-editor-panes[data-live-view=split] :is(#draft-markdown,.studio-live-page)",
        &[("overscroll-behavior-y", "contain")],
    );
    rule(
        css,
        ".studio-editor-panes[data-live-view=split] .studio-live-page",
        &[
            ("border-inline-start", "1px solid var(--line)"),
            ("border-radius", "0"),
        ],
    );
    rule(
        css,
        ".studio-editor-panes[data-live-view=info] .studio-live-page",
        &[("display", "none")],
    );
    css.push_str("} @media (width < 62rem) {");
    rule(
        css,
        "#studio-show-split, .studio-editor-panes[data-live-view=split] .studio-live-page, .studio-article-editor:has([data-live-view]:not([data-live-view=info])) #studio-article-context",
        &[("display", "none")],
    );
    rule(
        css,
        ".studio-article-editor:has([data-live-view=info]) :is(#studio-editor-panes,#studio-choose-image,.studio-article-count)",
        &[("display", "none")],
    );
    rule(
        css,
        ".studio-article-editor .studio-live-switch:not([hidden])",
        &[("width", "100%")],
    );
    rule(
        css,
        ".studio-article-editor .studio-edit-layout",
        &[("gap", ".7rem")],
    );
    css.push_str("} @media (width < 32rem) {");
    rule(
        css,
        ".studio-article-editor .studio-editor-commands .studio-button",
        &[
            ("font-size", "clamp(.75rem,3.5vw,.875rem)"),
            ("padding-inline", "clamp(.35rem,2vw,.65rem)"),
        ],
    );
    rule(
        css,
        ".studio-article-editor .studio-editor-heading-copy h1",
        &[("font-size", "clamp(.9rem,4.5vw,1.125rem)")],
    );
    rule(
        css,
        ".studio-article-editor .studio-live-switch button",
        &[("padding-inline", ".1rem"), ("font-size", ".8rem")],
    );
    css.push_str("} @media (width < 22rem) {\n");
    rule(
        css,
        ".studio-article-editor .studio-editor-heading",
        &[
            ("flex-wrap", "wrap"),
            ("border-radius", "var(--nook-radius)"),
            ("position", "static"),
        ],
    );
    css.push_str("}\n");
}

fn preferences(css: &mut String) {
    css.push_str(r#"
.studio-settings, .studio-settings .studio-setting-list {
  display: grid; gap: var(--card-gap); grid-template-columns: minmax(0,1fr);
}
.studio-settings { max-width: 42rem; margin-inline: auto; padding-top: .5rem; }
.studio-settings > h1 { margin-bottom: .75rem; }
.studio-setting-notice { color: var(--accent); font-weight: 600; }
.studio-settings .studio-setting-list { padding: 0; background: transparent; }
.studio-setting-list > details {
  border-radius: var(--panel-radius); padding: .375rem; background: var(--surface);
}
.studio-setting-list summary {
  display: grid; grid-template-columns: auto minmax(0,1fr) auto;
  gap: var(--card-gap); align-items: center;
  padding: .375rem .75rem .375rem .375rem; min-height: 3rem;
}
.studio-setting-list summary > .ui-icon {
  color: var(--cocoa-deep); background: var(--sand); border-radius: 50%;
  width: 2.25rem; height: 2.25rem; padding: .5rem;
}
.studio-setting-list summary strong { font: 700 var(--card-title-size)/1.2 var(--rounded); }
.studio-setting-list [open] > summary > .ui-icon { color: var(--accent-on-fill); background: var(--accent-fill); }
.studio-setting-fields, .studio-setting-pair {
  display: grid; grid-template-columns: minmax(0,1fr); gap: .75rem;
}
details > .studio-setting-fields { padding: .75rem var(--card-gap); }
.studio-setting-fields .studio-field { gap: .25rem; }
.studio-setting-fields :is(small,label) { font-size: var(--meta-size); }
.studio-setting-fields h3 { font: 700 var(--pill-name-size)/1.25 var(--rounded); }
input[form=site-form]:not(:focus) { text-overflow: ellipsis; }
#reading-font { padding-block: .25rem; }
@media (min-width: 40rem) {
  .studio-setting-pair, .studio-setting-row { grid-template-columns: repeat(2,minmax(0,1fr)); }
  .studio-setting-pair:has(#site-description) { grid-template-columns: minmax(0,2fr) minmax(0,1fr); }
  .studio-setting-fields .studio-setting-row { align-items: center; column-gap: .75rem; }
  .studio-setting-row :is(input,select) { grid-column: 2; grid-row: 1 / -1; }
  .studio-setting-row:has(small) { grid-template-rows: auto auto; }
  #reading-font { max-width: 13rem; justify-self: end; }
}
.studio-setting-actions { display: flex; flex-wrap: wrap; align-items: center; gap: .625rem; }
.studio-setting-actions [hidden] { display: none; }
.studio-settings > .studio-setting-actions { justify-content: flex-end; }
.studio-setting-state { margin-inline-end: auto; font-size: .8125rem; }
.studio-setting-state span + span { display: none; }
.studio-setting-state:not(:has(~ #site-form[data-im-changed])):has(~ .studio-publish[data-release=done]) { display: none; }
.studio-setting-state:has(~ #site-form[data-im-changed]) span:first-child { display: none; }
.studio-setting-state:has(~ #site-form[data-im-changed]) span + span { display: inline; color: var(--accent); }
@media (width < 24rem) {
  .studio-setting-state:has(~ form + form) { flex-basis: 100%; }
}
.studio-author-add { display: grid; grid-template-columns: minmax(0,1fr) auto; gap: .5rem; }
.studio-author-row { display: flex; flex-wrap: wrap; gap: .75rem; align-items: center; padding-block: .625rem; }
.studio-author-row + .studio-author-row { border-top: 1px solid var(--line); }
.studio-author-row strong { flex: 1 1 6rem; min-width: 0; overflow-wrap: anywhere; }
.studio-author-row .studio-setting-actions { margin-inline-start: auto; gap: .375rem; }
.studio-author-row .studio-button { font-size: .875rem; padding-inline: .75rem; }
.studio-author-row[data-im-changed] .studio-author-remove { display: none; }
.studio-author-avatar {
  display: grid; place-items: center; position: relative; flex: none;
  width: 48px; height: 48px; padding: 0; border-radius: 50%; border: none;
  font: inherit; font-weight: 650; font-size: 1.25rem; cursor: pointer;
  background: var(--wash); color: var(--cocoa-deep);
}
.studio-author-avatar img { border-radius: inherit; width: 100%; height: 100%; object-fit: cover; }
[data-workbench-ready] .studio-author-avatar::after {
  content: "+"; display: grid; place-content: center; position: absolute; right: -2px; bottom: -2px;
  width: 18px; height: 18px; border-radius: 50%; background: var(--accent-fill); color: var(--accent-on-fill);
  font-size: .875rem; border: 2px solid var(--paper);
}
.studio-author-row label { flex-basis: 100%; min-width: 0; }
.studio-author-avatar img:not([src]), .studio-author-avatar img[src] + span,
.studio-shell:not([data-workbench-ready]) .studio-author-reset, [data-workbench-ready] .studio-author-manual,
.studio-author-row:not(:has(img[src])) .studio-author-reset,
[data-workbench-ready] .studio-author-row:not([data-im-changed]) [data-registered=true] { display: none; }
.studio-author-row[data-im-changed] .studio-author-avatar,
.studio-author-avatar:is(:hover,:focus-visible) { outline: 2px solid var(--accent-focus); outline-offset: 2px; }
@media (prefers-reduced-motion: no-preference) and (forced-colors: none) {
  .studio-setting-list details[open] > .studio-setting-fields { animation: var(--im-feedback-enter); }
}
"#);
}

fn mobile_workspace(css: &mut String) {
    css.push_str("@media (width < 48rem) {\n");
    rule(css, ".studio-rail-footer", &[("display", "none")]);
    rule(css, ".studio-main", &[("margin-top", "0")]);
    rule(css, ".studio-editor-heading-copy", &[("gap", ".45rem")]);
    rule(
        css,
        ".studio .studio-editor-heading h1",
        &[("font-size", "1.125rem")],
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
        "body.studio",
        &[
            ("padding-inline-start", "0"),
            ("--studio-soft", "var(--surface)"),
            ("font-variant-numeric", "tabular-nums"),
        ],
    );
    // Controls on a card are inset in warm paper. Controls on canvas
    // use a white capsule. No per-page colour overrides or edge shadows.
    rule(
        css,
        ".studio :is(.panel,.studio-short-card,.studio-media-card,.studio-draft-row)",
        &[("--studio-soft", "var(--paper)")],
    );
    rule(css, ".studio-shell", &[("min-height", "100dvh")]);
    css.push_str(
        r#"
@media (min-width: 48rem) {
  .studio-rail-footer { display: flex; gap: 6px; align-items: center; }

  .studio-rail-footer .studio-tool {
    width: 44px; border-radius: 50%; background: var(--surface); color: var(--ink);
  }
  .studio-rail-footer .studio-tool:hover { background: var(--sand); }
  .studio-rail-footer .nav-label { display: none; }
  .studio-shell:has(.studio-article-editor) .masthead { max-width: calc(100rem - 2 * var(--gutter)); }
}
.studio-workspace:has(.studio-article-editor) { max-width: 100rem; }
"#,
    );
    rule(
        css,
        ".studio-tool",
        &[
            ("display", "flex"),
            ("align-items", "center"),
            ("justify-content", "center"),
            ("width", "100%"),
            ("min-height", "44px"),
            ("gap", "12px"),
            ("padding", "6px"),
            ("font", "inherit"),
            ("color", "var(--muted)"),
            ("background", "transparent"),
            ("border", "0"),
            ("text-decoration", "none"),
            ("cursor", "pointer"),
        ],
    );
    rule(
        css,
        ".studio-mobile-bar",
        &[("justify-content", "space-between"), ("gap", ".5rem")],
    );
    rule(
        css,
        ".studio-mobile-bar .workspace-brand",
        &[("font-size", "1.125rem"), ("min-width", "0")],
    );
    rule(
        css,
        ".studio :is(.workspace-brand, .wordmark) .site-name",
        &[
            ("overflow", "hidden"),
            ("text-overflow", "ellipsis"),
            ("white-space", "nowrap"),
        ],
    );
    rule(
        css,
        ".studio-quick-menu",
        &[("position", "relative"), ("flex", "none")],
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
            ("padding", ".625rem"),
            ("border-radius", "var(--tile-radius)"),
        ],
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
            ("background", "var(--accent-fill)"),
            ("color", "var(--accent-on-fill)"),
            ("font-family", "var(--rounded)"),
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
        ".studio-workspace",
        &[
            ("width", "100%"),
            ("max-width", "calc(var(--page-max) + 2 * var(--gutter))"),
            ("margin-inline", "auto"),
            (
                "padding-inline",
                "max(var(--gutter), env(safe-area-inset-left)) max(var(--gutter), env(safe-area-inset-right))",
            ),
            ("padding-bottom", "max(2.5rem, var(--dock-space))"),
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
            ("gap", "var(--card-gap)"),
            ("margin-bottom", "var(--stack-gap)"),
        ],
    );
    rule(
        css,
        ".studio h1:where(:not(.article-headline h1))",
        &[
            ("font", "800 var(--display-size)/1.1 var(--rounded)"),
            ("letter-spacing", "-.05rem"),
        ],
    );
    rule(
        css,
        ".studio-editor-heading-copy h1",
        &[("font-size", "var(--hero-size)")],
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
    let action = ".studio :where(summary,.studio-action,.studio-tool,.studio-live-toolbar button):not(.studio-button)";
    rule(
        css,
        action,
        &[
            ("border-radius", "var(--nook-radius)"),
            ("outline-offset", "-3px"),
        ],
    );
    rule(
        css,
        ".studio .studio-setting-list summary, .studio .studio-live-switch button",
        &[("border-radius", "var(--pill)")],
    );
    css.push_str(
        r#"
:where(.studio) summary { list-style: none; cursor: pointer; padding-inline: .5rem; }
.studio summary::-webkit-details-marker { display: none; }
.studio summary:not(.studio-button)::after {
  content: ""; display: inline-block; width: .5rem; height: .5rem; flex: none;
  margin-inline: .125rem .25rem; border: solid currentColor; border-width: 0 2px 2px 0;
  rotate: -45deg;
}
.studio details[open] > summary:not(.studio-button)::after { rotate: 45deg; }
@media (prefers-reduced-motion: no-preference) and (forced-colors: none) {
  .studio summary:not(.studio-button)::after { transition: rotate var(--im-base) var(--im-release); }
}
"#,
    );
    css.push_str("@media (hover: hover) and (pointer: fine) and (forced-colors: none) {\n");
    rule(
        css,
        &format!("{action}:hover:where(:not(:disabled,[aria-pressed=true],:active,[data-press]))"),
        &[
            ("background-color", "var(--accent-quiet)"),
            ("color", "var(--accent)"),
        ],
    );
    css.push_str("}\n");
    imaginarium_ui::styles::action_button(css, ".studio-button", "var(--studio-soft)");
    rule(
        css,
        ".studio-login-form, .studio-field",
        &[("display", "grid"), ("gap", ".45rem"), ("min-width", "0")],
    );
    rule(css, ".studio-login-form", &[("margin-top", ".375rem")]);
    rule(css, ".studio-login-form button", &[("margin-top", ".5rem")]);
    // One continuous surface. Scroll only the results, so a pinned opaque header
    // never has to cover moving content (editor, avatars and site icon).
    rule(
        css,
        ".studio dialog",
        &[("color", "var(--ink)"), ("overscroll-behavior", "contain")],
    );
    rule(
        css,
        ".studio-media-picker[open]",
        &[
            ("--picker-inset", "clamp(.75rem, 2vw, 1.375rem)"),
            ("display", "flex"),
            ("flex-direction", "column"),
            ("width", "min(95vw, 53rem)"),
            ("max-width", "calc(100vw - 1rem)"),
            ("height", "min(84dvh, 44rem)"),
            ("padding", "0"),
            ("overflow", "hidden"),
        ],
    );
    rule(
        css,
        ".studio-picker-head",
        &[
            ("display", "flex"),
            ("align-items", "center"),
            ("justify-content", "space-between"),
            ("padding", ".75rem var(--picker-inset) .25rem"),
        ],
    );
    rule(
        css,
        "#studio-picker-panel",
        &[
            ("flex", "1 1 auto"),
            ("min-height", "0"),
            ("overflow", "auto"),
            ("overscroll-behavior", "contain"),
            ("padding", ".5rem var(--picker-inset) 1rem"),
            ("scroll-padding-block", ".5rem"),
        ],
    );
    rule(
        css,
        ".studio-picker-head h2",
        &[("font-size", "1.125rem"), ("margin", "0")],
    );
    rule(
        css,
        ".studio-media-picker:not([open]), #studio-choose-image[hidden]",
        &[("display", "none")],
    );
    rule(
        css,
        "#studio-media-library, #studio-media-upload",
        &[
            ("display", "grid"),
            ("min-width", "0"),
            ("grid-template-columns", "minmax(0,1fr)"),
            ("gap", "var(--card-gap)"),
        ],
    );
    rule(css, "#studio-media-upload", &[("gap", ".5rem")]);
    rule(
        css,
        ".studio-media-row, .studio-media-reference",
        &[
            ("display", "flex"),
            ("gap", ".5rem"),
            ("align-items", "center"),
            ("flex-wrap", "wrap"),
        ],
    );
    rule(
        css,
        ".studio-media-row > input:not([type=hidden]), .studio-media-reference > input",
        &[("flex", "1 1 10rem")],
    );
    rule(css, ".studio-media-row > button", &[("flex", "0 1 auto")]);
    css.push_str(
        r#"
.studio-file-choice { min-width: 0; position: relative; flex: 1 1 12rem; }
.studio-shell:not([data-workbench-ready]) .studio-file-choice { display: contents; }
.studio-shell:not([data-workbench-ready]) .studio-file-choice > span, #studio-media-upload [hidden],
#studio-upload-status:empty, #studio-upload-files:empty,
.studio-shell:not([data-workbench-ready]) [data-copy-media] { display: none; }
.studio-file-choice input::file-selector-button {
  padding: .375rem .75rem; color: var(--accent); background: var(--surface);
  border: 0; border-radius: var(--pill); font: inherit; cursor: pointer;
}
#studio-media-upload .studio-media-row > button { flex: 1 1 auto; }
[data-workbench-ready] .studio-file-choice { flex: 1 1 auto; overflow: hidden; }
[data-workbench-ready] .studio-file-choice > span {
  display: inline-flex; align-items: center; gap: .375rem;
}
@media (min-width: 48rem) {
  [data-workbench-ready] #studio-media-upload { grid-template-columns: auto minmax(0,1fr); align-items: center; gap: .625rem 1rem; }
  #studio-upload-files, #studio-image-rules { grid-column: 1 / -1; }
}
.studio-icon-setting {
  display: grid; grid-template-columns: max-content minmax(0,19rem); gap: .75rem;
  justify-content: space-between; align-items: start;
}
.studio-icon-current { display: grid; justify-items: center; gap: .5rem; }
.studio-icon-current img, .studio-icon-current span {
  width: 56px; height: 56px; border-radius: .875rem; background: var(--wash);
}
.studio-icon-current span { display: grid; place-items: center; color: var(--muted); }
.studio-icon-actions {
  display: grid; gap: .5rem;
  grid-template-columns: repeat(auto-fit,minmax(min(100%,6.5rem),1fr));
}
.studio-icon-actions form { display: contents; }
.studio-icon-actions .studio-button { font-size: .875rem; padding-inline: .5rem; min-width: 0; }
.studio-icon-actions small, .studio-icon-actions form:only-of-type .is-primary,
.studio-shell:not([data-workbench-ready]) #site-icon-upload { grid-column: 1 / -1; }
.studio-shell:not([data-workbench-ready]) #site-icon-gallery,
#site-icon-status:empty, #site-icon-status:not(:empty) + #site-icon-rules { display: none; }
#site-icon-status { color: var(--accent); overflow-wrap: anywhere; }
.studio-icon-actions:has(:valid[type=file]) #site-icon-status {
  white-space: nowrap; overflow: hidden; text-overflow: ellipsis;
}
@media (width < 29rem) {
  .studio-icon-actions .studio-file-choice .ui-icon { display: none; }
}
@media (width < 23rem) {
  .studio-icon-actions { grid-template-columns: repeat(auto-fit,minmax(min(100%,5.375rem),1fr)); }
  .studio-icon-actions .studio-button { font-size: .8125rem; padding-inline: .1875rem; }
}
[data-workbench-ready] .studio-file-choice input[type=file] {
  position: absolute; inset: 0; width: 100%; height: 100%; opacity: 0; cursor: pointer; padding: 0;
}
.studio-file-choice:has(:focus-visible) { outline: 2px solid var(--accent-focus); outline-offset: 3px; }
#studio-media-upload :is(button:disabled, .studio-file-choice:has(input:disabled)) {
  opacity: .63; cursor: default;
}
#studio-upload-status, #studio-upload-files { overflow-wrap: anywhere; }
#studio-upload-files {
  max-height: 10rem; overflow: auto; margin: 0; padding: .25rem .75rem;
  list-style: none; font-size: .875rem; border-radius: .75rem; background: var(--wash); --muted: var(--accent);
}
#studio-upload-files li { display: flex; flex-wrap: wrap; align-items: baseline; gap: .1rem .5rem; padding-block: .25rem; }
#studio-upload-files span { flex: 1 0 min(6rem, 100%); min-width: 0; }
#studio-upload-files small { margin-inline-start: auto; max-width: 100%; font-size: .8125rem; color: var(--muted); }
#studio-upload-files [data-path] small { color: var(--ink); }
[data-workbench-ready] .studio-media-card > input[readonly]:not([data-manual]) { display: none; }
.studio-media-tools, .studio-media-tools form {
  display: flex; gap: .375rem; min-width: 0; margin-top: .25rem;
}
.studio-media-tools > * { flex: 1 1 auto; min-width: 0; }
.studio-media-card > .studio-media-tools { margin-top: auto; }
.studio-media-tools .studio-button {
  padding-inline: .5rem; font-size: .875rem; white-space: nowrap;
}
.studio-media-tools summary { width: 100%; }
#studio-gallery-status:empty,
.studio-media-tools:has(> details[open]) > :not([open]) { display: none; }
.studio-media-tools .studio-media-delete { align-items: center; justify-content: space-between; flex-wrap: wrap; }
.studio-media-usage {
  position: relative; align-self: flex-start; font-size: .825rem; color: var(--ink); anchor-scope: --usage;
}
.studio-media-usage button {
  anchor-name: --usage; display: inline-flex; align-items: center; gap: .5rem;
  min-height: 2rem; padding: .25rem .625rem; cursor: pointer; font: inherit; font-weight: 600;
  border: 0; color: var(--accent); background: transparent;
}
.studio-media-usage button::after {
  content: ""; width: .4rem; height: .4rem;
  border: solid currentColor; border-width: 0 1.5px 1.5px 0; rotate: 45deg;
}
.studio-media-usage:has(:popover-open) button::after { rotate: 225deg; }
.studio-media-usage-panel {
  width: max-content; max-width: min(21rem,90vw); max-height: 40dvh; overflow: auto;
  padding: .625rem .875rem; border-radius: var(--nook-radius); color: var(--ink); line-height: 1.7;
}
.studio-media-usage-list { margin: 0; padding: 0; list-style: none; }
.studio-media-usage-list li { display: flex; align-items: baseline; gap: .625rem; overflow-wrap: anywhere; }
.studio-media-usage-list li small { white-space: nowrap; }
.studio-media-usage-list a { color: var(--accent); text-decoration: underline; }
@supports (anchor-scope: --usage) and (bottom: anchor(top)) {
  .studio-media-usage-panel {
    position-anchor: --usage; inset: auto; margin: 0; bottom: anchor(top); left: anchor(left);
    position-try-fallbacks: flip-block, flip-inline, flip-block flip-inline;
  }
}
@supports not selector(:popover-open) {
  .studio-media-usage-panel { position: absolute; z-index: 1; bottom: 100%; left: 0; display: none; }
  .studio-media-usage:is(:hover,:focus-within) .studio-media-usage-panel { display: block; }
}
@media (pointer: coarse) { .studio-media-usage button { min-height: 2.75rem; } }
@media (prefers-reduced-motion: no-preference) and (forced-colors: none) {
  .studio-media-usage-panel:popover-open { animation: var(--im-feedback-veil); }
}
.studio-media-tools button:disabled { cursor: not-allowed; opacity: .55; box-shadow: none; }
.studio-media-tools :is(.studio-delete-confirm:not([open]) > summary, [data-media-delete]) { color: color-mix(in srgb,#d23337 58%,var(--ink)); }
.studio-media-card[aria-busy=true] { opacity: .65; pointer-events: none; }
.studio-media-tools [data-copy-media] { min-width: 0; overflow-wrap: anywhere; white-space: normal; }

.studio-media-tools [open] summary::before { content: "取消"; }
.studio-media-tools form button { flex-shrink: 0; }
"#,
    );
    rule(
        css,
        ".studio-media-card > strong",
        &[
            ("white-space", "nowrap"),
            ("text-overflow", "ellipsis"),
            ("overflow", "hidden"),
        ],
    );
    rule(
        css,
        ".studio-media-card > small",
        &[("font-size", "var(--meta-size)")],
    );
    rule(
        css,
        "#studio-picker-status:not(:empty)",
        &[
            ("margin", ".25rem var(--picker-inset)"),
            ("overflow-wrap", "anywhere"),
        ],
    );
    css.push_str(
        r#"
#studio-picker-panel .studio-picker-skeleton { display: none; }
#studio-picker-panel[aria-busy=true] #studio-picker-results { opacity: .55; }
#studio-picker-panel[aria-busy=true] #studio-picker-results:empty + .studio-picker-skeleton {
  display: grid; gap: 3rem .75rem; padding-block: .5rem 2rem;
}
.studio-picker-skeleton span {
  height: 9rem; border-radius: var(--tile-radius); background: var(--selected);
}
.studio-picker-skeleton span::after {
  content: ""; display: block; width: 62%; height: .75rem; border-radius: 1rem;
  margin-top: 9.65rem; background: var(--selected);
}
@media (prefers-reduced-motion:no-preference) and (forced-colors:none) {
  .studio-picker-skeleton { animation: var(--im-feedback-wait); }
}
"#,
    );
    rule(
        css,
        ".studio-media-grid",
        &[
            ("display", "grid"),
            (
                "grid-template-columns",
                "repeat(auto-fill,minmax(min(100%,16rem),1fr))",
            ),
            ("gap", "var(--card-gap)"),
            ("margin", "0"),
            ("padding", "0"),
            ("list-style", "none"),
        ],
    );
    rule(
        css,
        ".studio-media-card",
        &[
            ("display", "flex"),
            ("flex-direction", "column"),
            ("gap", ".375rem"),
            ("min-width", "0"),
            ("--media-height", "10.5rem"),
            ("--media-inset", ".75rem"),
            ("position", "relative"),
            ("container", "media / inline-size"),
            ("padding", "var(--media-inset)"),
            ("border-radius", "var(--panel-radius)"),
            ("overflow-wrap", "anywhere"),
        ],
    );
    rule(
        css,
        ".studio-media-card img",
        &[
            ("display", "block"),
            ("width", "100%"),
            ("height", "var(--media-height)"),
            ("object-fit", "contain"),
            ("background", "var(--sand)"),
            ("border-radius", "var(--tile-radius)"),
        ],
    );
    gallery_styles(css);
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
            ("padding", "1rem"),
        ],
    );
    rule(
        css,
        ".studio dialog::backdrop",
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
        ".studio :is(input:not([type=hidden],[type=checkbox]), textarea, select)",
        &[
            ("width", "100%"),
            ("min-width", "0"),
            ("min-height", "44px"),
            ("padding", ".625rem .75rem"),
            ("border", "0"),
            ("border-radius", "var(--nook-radius)"),
            ("background", "var(--paper)"),
            ("color", "var(--ink)"),
            ("font", "inherit"),
            ("font-size", "1rem"),
        ],
    );
    rule(
        css,
        ".studio input[type=search]",
        &[
            ("background", "var(--studio-soft)"),
            ("border-radius", "var(--pill)"),
        ],
    );
    rule(css, ".studio textarea", &[("resize", "vertical")]);
    css.push_str(
        r#"
  // These rings are inset over the CTA, not over the light/dark canvas.
  // Keep the system Highlight in forced color mode.
  @media (forced-colors: none) {
    .studio-publication-filters .studio-button[aria-pressed=true]:focus-visible,
    .studio-live-switch button[aria-pressed=true]:focus-visible,
    #studio-immersive[aria-pressed=true]:focus-visible { outline-color: var(--accent-on-fill); }
  }
"#,
    );
    css.push_str("@media (forced-colors: active) {\n");
    rule(
        css,
        ".studio :is(input:not([type=hidden]), textarea, select, .studio-button, .studio-live-switch button)",
        &[("border", "1px solid ButtonText")],
    );
    rule(
        css,
        ".studio :is([aria-pressed=true], .studio-draft-row:has([aria-current]))",
        &[
            ("outline", "2px solid Highlight"),
            ("outline-offset", "-3px"),
        ],
    );
    css.push_str("}\n");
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

fn gallery_styles(css: &mut String) {
    rule(
        css,
        ".studio .studio-editor:has(> #studio-media-library)",
        &[
            ("background", "transparent"),
            ("padding", "0"),
            ("--studio-soft", "var(--surface)"),
        ],
    );
    rule(
        css,
        ".studio-media-card > strong",
        &[("font", "700 var(--pill-name-size)/1.35 var(--rounded)")],
    );
    rule(
        css,
        "#studio-picker-panel .studio-media-grid",
        &[(
            "grid-template-columns",
            "repeat(auto-fill,minmax(min(100%,10.5rem),1fr))",
        )],
    );
    rule(
        css,
        "#studio-picker-panel .studio-media-card",
        &[
            ("background", "var(--paper)"),
            ("--studio-soft", "var(--surface)"),
        ],
    );

    // Preserve the uncut preview in narrow cards, in the picker, and when
    // references cannot be verified. The status stays outside the image link.
    css.push_str(
        "@supports (mask:linear-gradient(black,black)) { @container media (min-width:14rem) {\n",
    );
    imaginarium_ui::nook::cut(
        css,
        ".studio-media-card:has(> :is(.studio-media-usage,[data-usage=free])) > a > img",
    );
    rule(
        css,
        ".studio-media-card > :is(.studio-media-usage, [data-usage=free])",
        &[
            ("position", "absolute"),
            ("left", "var(--media-inset)"),
            (
                "top",
                "calc(var(--media-inset) + var(--media-height) - var(--author-height))",
            ),
            ("display", "grid"),
            ("place-items", "center"),
            ("width", "var(--author-width)"),
            ("height", "var(--author-height)"),
            ("background", "var(--paper)"),
            ("color", "var(--cocoa-deep)"),
            ("border-radius", "var(--pill)"),
            ("font", "700 var(--chip-size)/1.25 var(--rounded)"),
        ],
    );
    rule(
        css,
        ".studio-media-usage button",
        &[
            ("width", "100%"),
            ("height", "100%"),
            ("justify-content", "center"),
        ],
    );
    css.push_str("} }\n");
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
            ("gap", "var(--stack-gap)"),
        ],
    );
    rule(css, ".studio-list-panel", &[("min-width", "0")]);
    rule(
        css,
        ".studio-list-heading",
        &[
            ("display", "flex"),
            ("align-items", "baseline"),
            ("flex-wrap", "wrap"),
            ("gap", "var(--card-gap)"),
            ("margin-bottom", "var(--card-gap)"),
        ],
    );
    rule(
        css,
        ".studio-list-heading h2",
        &[("font", "700 var(--day-size)/1.15 var(--rounded)")],
    );
    rule(
        css,
        "#studio-applied-keyword",
        &[("overflow-wrap", "anywhere"), ("flex-basis", "100%")],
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
    rule(
        css,
        ".studio-list-context h2",
        &[("font", "700 var(--card-title-size)/1.2 var(--rounded)")],
    );
    rule(
        css,
        ".studio-title-filter",
        &[
            ("display", "grid"),
            ("gap", "var(--card-gap)"),
            ("padding", "0 0 var(--inset)"),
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
        &[
            ("padding", "0"),
            ("background", "transparent"),
            ("--studio-soft", "var(--surface)"),
        ],
    );
    rule(
        css,
        ".studio-list-context",
        &[
            ("display", "grid"),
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
            ("padding", ".5rem var(--inset)"),
        ],
    );
    rule(
        css,
        ".studio-list-panel .studio-draft-row",
        &[
            ("min-height", "5rem"),
            ("padding-inline", "var(--inset)"),
            ("gap", ".25rem .85rem"),
            ("background", "var(--surface)"),
            ("border-radius", "var(--tile-radius)"),
        ],
    );
    rule(
        css,
        ".studio-list-panel .studio-draft-row:has([data-select-article][aria-current])",
        &[
            ("background", "var(--accent-soft)"),
            ("--studio-soft", "var(--surface)"),
            ("--muted", "var(--accent)"),
        ],
    );
    rule(
        css,
        ".studio-saved-badge",
        &[
            ("justify-self", "start"),
            ("padding", ".2rem .55rem"),
            ("border-radius", "var(--pill)"),
            ("background", "var(--paper)"),
            ("color", "var(--accent)"),
            ("font-size", "var(--chip-size)"),
        ],
    );
    rule(
        css,
        ".studio-empty",
        &[
            ("padding", "var(--inset)"),
            ("background", "var(--surface)"),
            ("border-radius", "var(--panel-radius)"),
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
        ".studio-draft-row + .studio-draft-row, .studio-draft-list + .studio-muted",
        &[("margin-block-start", "var(--card-gap)")],
    );
    rule(
        css,
        ".studio-draft-name :is(h2, h3)",
        &[
            ("font", "700 var(--card-title-size)/1.25 var(--rounded)"),
            ("overflow-wrap", "anywhere"),
        ],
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
        &[
            ("color", "var(--cocoa-deep)"),
            ("text-decoration", "underline"),
        ],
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
            (
                "font",
                "800 clamp(var(--hero-size), 2.5vw, var(--display-size))/1.2 var(--rounded)",
            ),
            ("padding-inline", ".2rem"),
            ("background", "transparent"),
        ],
    );
    rule(
        css,
        ".studio-editor-document textarea#draft-summary",
        &[
            // Keep whole lines visible; the native two-row fallback stays resizable.
            ("line-height", "1.5"),
            ("min-height", "3rem"),
            ("field-sizing", "content"),
            ("max-height", "9rem"),
            ("color", "var(--muted)"),
            ("padding", "0 .2rem"),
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
            ("border-radius", "var(--pill)"),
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
            ("border-radius", "var(--pill)"),
            ("text-decoration", "none"),
            ("color", "var(--muted)"),
            ("font-size", ".875rem"),
        ],
    );
    rule(
        css,
        ".studio-editor-views a[aria-current]",
        &[
            ("background", "var(--accent-fill)"),
            ("color", "var(--accent-on-fill)"),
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
            ("font-family", theme::READING_FACE),
            ("font-size", "clamp(1.375rem, 3.5vw, 2rem)"),
        ],
    );
    rule(
        css,
        ".studio-preview-summary",
        &[("color", "var(--muted)"), ("font-size", "1rem")],
    );
}

// The split action and progress ring stay in one hit target. The two flat
// pieces join while publishing and the receipt keeps its original animation.
fn publish_action(css: &mut String) {
    css.push_str(r#"
.studio.glass-app .studio-button.studio-publish {
  --drop: 2.25rem;
  --fill: var(--accent-fill); --im-action-fill: var(--fill);
  isolation:isolate; position:relative; gap:.32rem; min-height:44px;
  padding:0; border:none; background:none; box-shadow:none; white-space:nowrap;
}
@media (hover: hover) and (pointer: fine) {
  .studio.glass-app .studio-button.studio-publish:not([aria-disabled=true]):hover { --fill: var(--accent-hover); }
}
.studio-publish::before,.studio-publish-drop {
  border-radius:inherit;
  background:var(--fill);
}
.studio-publish::before {
  content:""; position:absolute; inset:2px calc(var(--drop) + .32rem) 2px 0; z-index:-1;
}
.studio-publish-label { padding-inline:.35rem; min-width:4.75em; text-align:center; }
.studio-publish-drop {
  display:grid; place-items:center; width:var(--drop); aspect-ratio:1;
}
.studio-publish:is(:active,[data-release=pending],[data-release=done])::before { right:0; }
.studio-publish:is(:active,[data-release=pending],[data-release=done]) .studio-publish-drop {
  translate:-.25rem; background:none;
}
#studio-workspace-status:has(> span) {
  position:fixed; z-index:102; inset-inline:0; bottom:max(6.5rem,calc(5.75rem + env(safe-area-inset-bottom)));
  margin:auto; width:fit-content; max-width:min(24rem,calc(100vw - 1.5rem)); height:auto;
  clip-path:none; pointer-events:none; visibility:visible;
  padding:.65rem 1rem; border-radius:var(--pill); color:var(--accent-on-fill); background:var(--accent-fill);
  box-shadow:var(--dock-shadow); text-wrap:pretty;
}
@media (min-width:62rem) {
  #studio-workspace-status:has(> span) { bottom:1.5rem; }
}
.studio-publish[aria-disabled=true] { cursor:default; }
.studio-publish[data-release=pending] { cursor:progress; }
.studio-publish[data-release=pending] svg,.studio-publish[data-release=done] .publish-arrow { display:none; }
.studio-publish[data-release=done] .publish-check { display:inline; }
/* Preserve dimensions and accessible labels even on small touch targets. */
.studio button[aria-busy=true]:not(.studio-publish) {
  position:relative; cursor:progress; -webkit-text-fill-color:transparent;
}
.studio button[aria-busy=true]:not(.studio-publish) > * { visibility:hidden; }
.studio button[aria-busy=true]:not(.studio-publish)::after {
  position:absolute; inset:0; margin:auto; height:1rem; pointer-events:none;
}
.studio button[aria-busy=true]:not(.studio-publish)::after,
.studio-publish[data-release=pending] .studio-publish-drop::before {
  content:""; width:1rem; aspect-ratio:1; border-radius:50%;
  border:2px solid color-mix(in srgb,currentColor 35%,transparent); border-top-color:currentColor;
}
@media (prefers-reduced-motion:no-preference) and (forced-colors:none) {
  /* Keep the original endpoints; slide a rounded extension, not a layout edge. */
  .studio-publish::after {
    content:""; position:absolute; inset:2px 0 2px auto; width:calc(var(--drop) + 1.5rem);
    border-radius:0 var(--pill) var(--pill) 0; z-index:-1; pointer-events:none;
    background:var(--fill); opacity:0; translate:calc(-1 * (var(--drop) + .32rem)) 0;
    transition:translate var(--im-base) var(--im-ease),opacity var(--im-fast) var(--im-ease);
  }
  .studio-publish:is(:active,[data-release=pending],[data-release=done])::before { right:calc(var(--drop) + .32rem); }
  .studio-publish:is(:active,[data-release=pending],[data-release=done])::after { opacity:1; translate:0; }
  .studio-publish-drop { transition:translate var(--im-base) var(--im-ease); }
  .studio-publish[data-release=pending] .studio-publish-drop { animation:var(--im-feedback-join); }
  .studio button[aria-busy=true]:not(.studio-publish)::after,
  .studio-publish[data-release=pending] .studio-publish-drop::before { animation:var(--im-feedback-spin); }
  .studio-publish[data-release=done] { animation:var(--im-feedback-done); }
  .studio-publish[data-release=done] .publish-check { stroke-dasharray:var(--im-check-length,22); animation:var(--im-feedback-check); }

}
"#);
}

fn article_tools(css: &mut String) {
    css.push_str(r#"
.studio-article-editor .studio-live-toolbar {
  display: grid; grid-template-columns: auto minmax(0,1fr) auto;
  gap: .35rem .65rem; min-width: 0;
}
.studio-format-tools {
  display: grid; grid-template-columns: repeat(12,minmax(0,1fr));
  width: min(100%,33rem); justify-self: end;
}
.studio-format-tools button, :where(#studio-immersive) {
  border: 0; background: transparent; padding: 0; color: var(--muted); cursor: pointer;
  display: flex; align-items: center; justify-content: center; gap: .35rem;
  min-width: 0; min-height: 44px;
}
@media (hover: hover) and (pointer: fine) {
  .studio-live-switch button[aria-pressed=true]:hover, #studio-immersive[aria-pressed=true]:hover { background: var(--accent-hover); }
}
.studio-article-editor .studio-live-toolbar .ui-icon { width: 20px; height: 20px; }
@media (forced-colors: none) {
  .studio-article-editor :is(textarea,input)::selection { background: var(--accent-fill); color: var(--accent-on-fill); }
}
@media (prefers-reduced-motion:no-preference) and (forced-colors:none) {
  .studio-format-tools button, #studio-immersive { transition: background-color var(--im-fast) var(--im-ease), scale var(--im-base) var(--im-release); }
  .studio-format-tools button:active, #studio-immersive:active { scale: var(--im-pressed); }
}
:where(#studio-immersive) {
  grid-column: -2; grid-row: 1; min-width: 44px; font: inherit; font-size: .875rem;
  background: var(--paper); color: var(--accent);
}
#studio-immersive[aria-pressed=true] {
  padding-inline: .75rem; font-weight: 600; background: var(--accent-fill); color: var(--accent-on-fill);
}
#studio-immersive[aria-pressed=false] :is(span,path:last-child),
#studio-immersive[aria-pressed=true] path:first-child,
.studio-article-editor:has([data-live-view=preview]) .studio-format-tools,
.studio-article-editor[data-immersive] #studio-show-info { display: none; }
@media (width < 62rem) {
  .studio-article-editor:has([data-live-view=info]) .studio-format-tools { display: none; }
  .studio-article-editor[data-immersive] .studio-live-switch:not([hidden]) { grid-template-columns: repeat(2,minmax(0,1fr)); }
}
@container (width < 49rem) {
  .studio-article-editor .studio-live-toolbar { grid-template-columns: minmax(0,1fr) auto; }
  .studio-format-tools { grid-column: 1/-1; grid-row: 2; justify-self: center; width: 100%; }
}
@container (width < 33rem) {
  .studio-format-tools { grid-template-columns: repeat(6,minmax(0,1fr)); }
}
.studio-md-dialog:not([open]) { display: none; }
.studio-md-dialog[open] { width: min(92vw, 25rem); max-height: 90dvh; padding: 1.25rem; }
.studio-md-dialog form { display: grid; gap: 1rem; }
.studio-md-dialog h2 { font: 700 1.25rem var(--rounded); }
.studio-md-dialog .studio-actions { display: flex; justify-content: end; gap: .5rem; }
.studio-md-sizes { display: grid; grid-template-columns: 1fr 1fr; gap: .75rem; }
.studio-short-tools { display: flex; align-items: center; gap: .3rem; }
.studio-short-tools button[data-markdown] { min-height: 44px; min-width: 44px; }
@container (width < 40rem) {
  .studio-short-editor:has([data-live-view=preview]) .studio-short-tools { display: none; }
}
/* Keep the existing form, selection and save feedback. Hidden controls must
   also leave the tab order, even after an in-place autosave updates them. */
html:has(.studio-article-editor[data-immersive]) { overflow: hidden; scrollbar-gutter: auto; }
body.studio:has(.studio-article-editor[data-immersive]) { visibility: hidden; }
body.studio:has([data-immersive]) :is(dialog[open],#studio-workspace-error) { visibility: visible; }
body.studio:has([data-immersive]) #studio-workspace-error { z-index: 102; top: 5rem; }
.studio-article-editor[data-immersive] .studio-editor {
  visibility: visible; position: fixed; inset: 0; z-index: 100;
  width: 100%; height: 100dvh; background-color: var(--paper); border: 0; border-radius: 0;
  grid-template-columns: minmax(0,1fr); grid-template-rows: auto minmax(0,1fr) auto;
  padding: max(.65rem,env(safe-area-inset-top)) max(.8rem,env(safe-area-inset-right))
           max(.65rem,env(safe-area-inset-bottom)) max(.8rem,env(safe-area-inset-left));
}
[data-immersive] .studio-editor > * { width: min(100%,86rem); margin-inline: auto; }
[data-immersive] #studio-editor-panes { min-height: 0; grid-template-rows: minmax(0,1fr); }
[data-immersive] #studio-editor-panes:not([data-live-view=split]) { max-width: 56rem; }
[data-immersive] #studio-editor-panes :is(.studio-markdown-field,textarea,.studio-live-page) {
  min-height: 0; height: 100%; max-height: none; resize: none; overscroll-behavior: contain;
}
[data-immersive] .studio-markdown-field { grid-template-rows: minmax(0,1fr); }
[data-immersive] #studio-autosave-status:not([hidden]) {
  position: fixed; z-index: 101; bottom: max(.65rem,env(safe-area-inset-bottom));
  inset-inline: 0; width: fit-content; max-width: calc(100% - 9rem); margin-inline: auto;
  visibility: visible; text-align: center; font-size: .78rem; background: var(--paper);
}
"#);
}

// Reuse the Reader's tangent mask, mirrored into the top right corner.
// Rotate the decorative layer only so text stays selectable and upright.
fn overview(css: &mut String) {
    css.push_str(r#"
.studio-overview {
  display: grid; gap: var(--card-gap); margin-bottom: var(--stack-gap);
  grid-template-columns: minmax(0,1fr); align-items: start;
}
.studio-counts {
  display: grid; gap: var(--card-gap); grid-template-columns: 1.22fr 1fr;
  grid-template-rows: repeat(2,var(--stat-height));
  font: 700 var(--meta-size)/1.3 var(--rounded);
}
.studio-count-main { position: relative; grid-row: span 2; }
.studio-count-cut {
  isolation: isolate; height: 100%; display: grid; align-content: space-between;
  padding: var(--inset); color: var(--paper);
}
.studio-count-shape {
  position: absolute; inset: 0; z-index: -1; pointer-events: none;
  transform: scaleX(-1); border-radius: var(--panel-radius); overflow: hidden;
  fill: var(--dock-fill);
}
.studio-count-main strong { font-size: var(--figure-size); line-height: 1; letter-spacing: -.04em; }
.studio-count-main small { font-size: var(--meta-size); font-weight: 500; }
.studio-count-icon {
  position: absolute; top: 0; right: 0; width: var(--stat-badge); aspect-ratio: 1;
  display: grid; place-items: center; border-radius: 50%;
  background: var(--caramel); color: var(--surface);
}

.studio-count {
  display: grid; align-content: center; padding-inline: var(--inset);
  background: var(--surface); border-radius: var(--tile-radius);
}
.studio-count strong { font-size: var(--tile-figure); }
.studio-month { padding: var(--inset); border-radius: var(--panel-radius); background: var(--surface); }
.studio-month h2 { display: flex; justify-content: space-between; align-items: center; font-size: var(--card-title-size); }
.studio-month small { font-size: var(--meta-size); color: var(--muted); }
.studio-days {
  display: grid; grid-template-columns: repeat(7, minmax(0, 1fr)); gap: 6px;
  text-align: center; margin-top: 12px; font-size: var(--meta-size);
}
.studio-days time { background: var(--paper); border-radius: var(--day-radius); padding: 8px 0; }
.studio-days .has-entry { background: var(--accent-fill); color: var(--accent-on-fill); font-weight: 800; }
@media (min-width: 48rem) {
  .studio-overview:has(.studio-month) { grid-template-columns: var(--reading-columns); gap: var(--column-gap); }
  .studio-month { padding: 12px var(--inset); }
  .studio-overview .studio-days { gap: 2px 6px; margin-top: 6px; line-height: 18px; }
  .studio-overview .studio-days time { padding: 0; }
  .studio-overview .studio-days:has(time:nth-child(43)) { line-height: 15px; }

}
@media (width < 23rem) { .studio-count-main strong { font-size: 2.75rem; } }
"#);
}
