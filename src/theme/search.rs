//! Search stays outside reader content swaps. Like the appearance toggle,
//! its header control is a disc; the wide rail adds a text label.
use super::rule;
use std::fmt::Write;

pub(super) fn append(css: &mut String, full_rail: u8) {
    rule(
        css,
        ".search-entry",
        &[
            ("display", "inline-flex"),
            ("flex", "none"),
            ("justify-content", "center"),
            ("gap", "var(--card-gap)"),
            ("inline-size", &format!("{}px", super::TAP_TARGET_PX)),
            ("color", "var(--ink)"),
            ("border-radius", "var(--pill)"),
            ("text-decoration", "none"),
            ("background", "var(--surface)"),
            ("font", "700 var(--pill-name-size)/1.2 var(--rounded)"),
        ],
    );
    rule(
        css,
        ".search-entry span,.masthead .reader-tools",
        &[("display", "none")],
    );
    rule(
        css,
        ".reader-tools",
        &[
            ("display", "flex"),
            ("gap", "var(--card-gap)"),
            ("align-items", "center"),
            ("flex", "none"),
        ],
    );
    rule(
        css,
        ".workspace-header .reader-tools",
        &[("margin-inline-start", "auto")],
    );
    rule(
        css,
        ".reader-site .workspace-header",
        &[("gap", "var(--card-gap)")],
    );
    rule(
        css,
        ".reader-site :is(.workspace-brand,.wordmark)",
        &[
            ("font-family", "var(--rounded)"),
            ("font-weight", "800"),
            ("min-inline-size", "0"),
        ],
    );
    writeln!(css, "@media (min-width: {full_rail}rem) {{").unwrap();
    rule(
        css,
        ".workspace-header .reader-tools",
        &[("display", "none")],
    );
    rule(
        css,
        ".masthead .reader-tools",
        &[
            ("display", "flex"),
            ("margin-block-start", "var(--card-gap)"),
            ("flex-direction", "row-reverse"),
        ],
    );
    rule(
        css,
        ".masthead .search-entry",
        &[
            ("flex", "1"),
            ("justify-content", "flex-start"),
            ("padding-inline", "var(--inset)"),
        ],
    );
    rule(css, ".masthead .search-entry span", &[("display", "block")]);
    css.push_str("}\n");
    css.push_str(r#"
html:has(#reader-search-dialog[open]) { overflow: hidden; }
#reader-search-dialog {
  --search-top: max(calc(env(safe-area-inset-top) + 8px),min(15dvh,9rem));
  --search-room: calc(100dvh - var(--search-top) - env(safe-area-inset-bottom) - 5rem);
  --search-side: max(12px,env(safe-area-inset-left),env(safe-area-inset-right));
  position: fixed; inset: var(--search-top) 0 auto; margin: 0 auto;
  width: min(37rem,100% - 2 * var(--search-side)); max-width: none;
  padding: 0; border: 0; color: var(--ink); border-radius: var(--panel-radius); overflow: hidden;
  overscroll-behavior: contain;
}
#reader-search-dialog::backdrop {
  background: color-mix(in srgb,var(--ink) 17%,transparent);
}
@media (width < 48rem), (height < 32rem), (pointer: coarse) {
  #reader-search-dialog {
    --search-top: max(calc(env(safe-area-inset-top) + 8px),3dvh);
    --search-room: min(40dvh,100dvh - var(--search-top) - 5rem);
  }
}
#reader-search-form {
  display: flex; align-items: center; gap: 2px; padding: 6px 8px;
}
#reader-search-dialog button {
  display: grid; place-items: center; min-width: 44px; min-height: 44px;
  flex: none; border: 0; border-radius: var(--pill); color: var(--accent);
  background: transparent; cursor: pointer; font: inherit; font-size: 1rem;
}
#reader-search-dialog [data-reader-search-close] {
  padding-inline: .7rem; font: 700 var(--pill-name-size)/1.2 var(--rounded);
}
#reader-search-dialog [data-reader-search-clear] { color: var(--muted); }
#reader-search-dialog:not([data-has-query]) [data-reader-search-clear] { display: none; }
#reader-search-input::-webkit-search-cancel-button { display: none; }
#reader-search-input {
  flex: 1; min-width: 0; min-height: 44px; padding: 0 .2rem; margin: 0;
  appearance: none; border: 0; background: transparent; color: var(--ink);
  caret-color: var(--accent); font: inherit; font-size: clamp(1rem,3vw,1.15rem);
  border-radius: var(--pill); outline-offset: 0;
}
#reader-search-input::placeholder { color: var(--muted); opacity: 1; }
#reader-search-dialog :is(button,a):focus-visible { outline-offset: -3px; }
#reader-search-dialog .search-tray { display: grid; grid-template-rows: 0fr; }
#reader-search-dialog:is([data-has-query],:has([aria-invalid=true])) .search-tray { grid-template-rows: 1fr; }
#search-hint:empty { display: none; }
#search-hint { color: var(--accent); font-size: .875rem; }
#reader-search-dialog .search-scroll {
  min-height: 0; max-height: min(32rem,var(--search-room)); overflow-y: auto;
  overscroll-behavior: contain; scrollbar-width: thin; scroll-padding: .5rem;
}
#reader-search-status:not(:empty) {
  font-size: var(--meta-size);
  padding: .8rem 0 1rem; margin-inline: 1.35rem; color: var(--muted);
}
#reader-search-results:not(:empty) { padding: 0 .5rem .5rem; }
#reader-search-results .note-card {
  position: relative; border: 0; border-radius: var(--nook-radius); padding: .75rem .9rem;
  scroll-margin: .3rem;
}
#reader-search-results .note-title { font: 700 var(--card-title-size)/1.25 var(--rounded); }
#reader-search-results .note-title a {
  min-block-size: 0; display: block; text-decoration: none; color: var(--ink);
  scroll-margin-block: 3rem 5rem;
}
#reader-search-results .note-title a::after {
  content: ""; position: absolute; inset: 0; border-radius: var(--nook-radius);
}
#reader-search-results .prose {
  margin-top: .25rem; color: var(--muted); font: inherit; line-height: 1.6;
  display: -webkit-box; -webkit-line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden;
}
#reader-search-results nav { justify-content: center; border: 0; padding: .25rem; gap: .5rem; }
#reader-search-results nav a, #reader-search-results [data-reader-search-retry] {
  padding-inline: .9rem; font-size: .875rem; color: var(--accent);
  background: var(--accent-soft); border-radius: var(--pill);
}
#reader-search-results [data-reader-search-retry] { margin: 0 auto .5rem; }
#reader-search-results .note-card:has([data-search-active],:focus-visible,a:active,a[data-press]),
#reader-search-dialog :is(button,nav a):is(:active,[data-press]) { background: var(--accent-soft); }
#reader-search-results .note-title a:is([data-search-active],:focus-visible,:active,[data-press]) {
  color: var(--accent);
}
@media (hover: hover) and (pointer: fine) {
  #reader-search-results .note-card:hover, #reader-search-dialog :is(button,nav a):hover {
    background: var(--accent-quiet);
  }
  .search-entry:hover { background: var(--sand); }
}
@media (forced-colors: none) {
  #reader-search-form:has(input:focus-visible) {
    box-shadow: inset 0 0 0 2px var(--accent-focus);
    border-radius: var(--panel-radius);
  }
  #reader-search-form:has(input:focus-visible) input { outline: none; }
  #reader-search-results:where([aria-busy=true]) { opacity: .68; }
}
@media (prefers-reduced-motion: no-preference) and (forced-colors: none) {
  #reader-search-dialog[open] { animation: im-surface-in 240ms var(--im-ease); }
  #reader-search-dialog .search-tray { transition: grid-template-rows 220ms var(--im-ease); }
  #reader-search-dialog :is(button,.note-card) { transition: background-color 130ms ease; }
  #reader-search-results[aria-busy=true]:not(:empty) { animation: im-read-wait .8s ease infinite alternate; }
}
@media (forced-colors: active) {
  #reader-search-dialog, .search-entry { border: 1px solid CanvasText; }
  #reader-search-results [data-search-active], #reader-search-dialog :focus-visible {
    outline: 2px solid Highlight; outline-offset: 0;
  }
}
"#,
    );
}

/// Standalone, no-script reader search page.
pub(super) fn page(css: &mut String) {
    use super::tokens::TAP_TARGET_PX;
    rule(
        css,
        ".reader-search",
        &[
            ("display", "grid"),
            ("gap", "8px"),
            ("margin-block-start", "18px"),
        ],
    );
    rule(
        css,
        ".reader-search div",
        &[
            ("display", "grid"),
            ("grid-template-columns", "minmax(0,1fr) auto"),
            ("gap", "8px"),
        ],
    );
    rule(
        css,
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
        css,
        ".reader-search button",
        &[
            ("background", "var(--accent-fill)"),
            ("color", "var(--accent-on-fill)"),
            ("cursor", "pointer"),
        ],
    );
    rule(
        css,
        ".reader-search button:hover",
        &[("background", "var(--accent-hover)")],
    );
    rule(
        css,
        ".reader-search :focus-visible",
        &[
            ("outline", "2px solid var(--accent-focus)"),
            ("outline-offset", "2px"),
        ],
    );
}
