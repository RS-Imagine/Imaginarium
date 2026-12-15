//! A single floating glass surface, independent of the reader's content swaps.
use std::fmt::Write;

pub(super) fn append(css: &mut String, full_rail: u8) {
    css.push_str(
        r#"
.search-entry {
  flex: none; gap: .5rem; justify-content: center; color: var(--accent);
  padding-inline: .9rem; border-radius: 99px; text-decoration: none;
  background: var(--im-control,var(--surface)); border: 1px solid var(--im-edge,var(--line));
  box-shadow: inset 0 1px var(--im-rim),0 2px 8px var(--im-shadow);
}
.reader-tools { display: flex; gap: 8px; align-items: center; flex: none; }
.workspace-header .reader-tools { margin-inline-start: auto; }
.reader-site .workspace-header { gap: .75rem; }
.masthead .reader-tools { display: none; }
@media (width < 30rem) {
  .search-entry span { display: none; }
  .search-entry { inline-size: 44px; padding: 0; }
}
"#,
    );
    writeln!(css, "@media (min-width: {full_rail}rem) {{").unwrap();
    css.push_str(
        r#"
  .workspace-header .reader-tools { display: none; }
  .masthead .reader-tools { display: flex; margin-block-start: 1rem; flex-direction: row-reverse; }
  .masthead .search-entry {
    flex: 1; justify-content: flex-start; gap: 12px; padding-inline: 12px; font-size: .9375rem;
  }
}
html:has(#reader-search-dialog[open]) { overflow: hidden; }
#reader-search-dialog {
  --search-top: max(calc(env(safe-area-inset-top) + 8px),min(15dvh,9rem));
  --search-room: calc(100dvh - var(--search-top) - env(safe-area-inset-bottom) - 5rem);
  --search-side: max(12px,env(safe-area-inset-left),env(safe-area-inset-right));
  position: fixed; inset: var(--search-top) 0 auto; margin: 0 auto;
  width: min(37rem,100% - 2 * var(--search-side)); max-width: none;
  padding: 0; color: var(--ink); border-radius: 32px; overflow: hidden;
  overscroll-behavior: contain;
}
#reader-search-dialog::backdrop {
  background: light-dark(rgb(43 32 25 / .2),rgb(0 0 0 / .43));
}
@media (forced-colors: none) and (prefers-reduced-transparency: no-preference) {
  #reader-search-dialog::backdrop { -webkit-backdrop-filter: blur(4px); backdrop-filter: blur(4px); }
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
  display: grid; place-items: center; min-width: 44px; min-height: 48px;
  flex: none; border: 0; border-radius: 99px; color: var(--accent);
  background: transparent; cursor: pointer; font: inherit; font-size: 1rem;
}
#reader-search-dialog [data-reader-search-close] {
  padding-inline: .7rem; font-weight: 550;
}
#reader-search-dialog [data-reader-search-clear] { color: var(--muted); }
#reader-search-dialog:not([data-has-query]) [data-reader-search-clear] { display: none; }
#reader-search-input::-webkit-search-cancel-button { display: none; }
#reader-search-input {
  flex: 1; min-width: 0; min-height: 44px; padding: 0 .2rem; margin: 0;
  appearance: none; border: 0; background: transparent; color: var(--ink);
  caret-color: var(--accent); font: inherit; font-size: clamp(1rem,3vw,1.15rem);
  border-radius: .6rem; outline-offset: 0;
}
#reader-search-input::placeholder { color: var(--muted); opacity: 1; }
#reader-search-dialog :is(button,a):focus-visible { outline-offset: -3px; }
#reader-search-dialog .search-tray { display: grid; grid-template-rows: 0fr; }
#reader-search-dialog[data-has-query] .search-tray { grid-template-rows: 1fr; }
#reader-search-dialog .search-scroll {
  min-height: 0; max-height: min(32rem,var(--search-room)); overflow-y: auto;
  overscroll-behavior: contain; scrollbar-width: thin; scroll-padding: .5rem;
}
#reader-search-status:not(:empty) {
  border-top: 1px solid var(--line); font-size: .875rem;
  padding: .8rem 0 1rem; margin-inline: 1.35rem; color: var(--muted);
}
#reader-search-results:not(:empty) { padding: 0 .5rem .5rem; }
#reader-search-results .note-card {
  position: relative; border: 0; border-radius: 20px; padding: .75rem .9rem;
  scroll-margin: .3rem;
}
#reader-search-results .note-title { font: inherit; font-size: 1rem; font-weight: 650; }
#reader-search-results .note-title a {
  min-block-size: 0; display: block; text-decoration: none; color: var(--ink);
  scroll-margin-block: 3rem 5rem;
}
#reader-search-results .note-title a::after {
  content: ""; position: absolute; inset: 0; border-radius: 20px;
}
#reader-search-results .prose {
  margin-top: .25rem; color: var(--muted); font: inherit; line-height: 1.6;
  display: -webkit-box; -webkit-line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden;
}
#reader-search-results nav { justify-content: center; border: 0; padding: .25rem; gap: .5rem; }
#reader-search-results nav a, #reader-search-results [data-reader-search-retry] {
  padding-inline: .9rem; font-size: .875rem; background: var(--im-control); border-radius: 99px;
}
#reader-search-results [data-reader-search-retry] { margin: 0 auto .5rem; }
#reader-search-results .note-card:has([data-search-active],:focus-visible,a:active,a[data-press]),
#reader-search-dialog :is(button,nav a):is(:active,[data-press]), .search-entry:is(:active,[data-press]) { background: var(--selected); }
@media (hover: hover) and (pointer: fine) {
  #reader-search-results .note-card:hover, #reader-search-dialog :is(button,nav a):hover,
  .search-entry:hover { background: var(--selected); }
}
@media (forced-colors: none) {
  #reader-search-form:has(input:focus-visible) {
    box-shadow: inset 0 0 0 2px color-mix(in srgb,var(--accent) 58%,transparent);
    border-radius: 30px;
  }
  #reader-search-form:has(input:focus-visible) input { outline: none; }
  #reader-search-results:where([aria-busy=true]) { opacity: .68; }
}
@media (prefers-reduced-motion: no-preference) and (forced-colors: none) {
  #reader-search-dialog[open] { animation: im-surface-in 240ms var(--im-ease); }
  #reader-search-dialog .search-tray { transition: grid-template-rows 220ms var(--im-ease); }
  #reader-search-dialog :is(button,.note-card), .search-entry { transition: background-color 130ms ease; }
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
