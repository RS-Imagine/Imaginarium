//! One loading and arrival treatment for public and private read navigation.
pub(super) fn append(css: &mut String) {
    css.push_str(
        r#"
/* Keep the polite loading message available without flashing a toast. */
#view-status[data-im-reading]:not(:empty) { clip-path: inset(50%); }
#view-status a { pointer-events: auto; text-decoration: underline; }
/* Move the lens on activation; aria-current still describes the page on screen. */
.primary-nav.reader-dock:has(> a[href="/"][aria-busy]) { --glass-selection: 0; }
.primary-nav.reader-dock:has(> a[href="/articles/"][aria-busy]) { --glass-selection: 1; }
.primary-nav.reader-dock:has(> a[href="/shorts/"][aria-busy]) { --glass-selection: 2; }
.primary-nav.reader-dock a[aria-busy],
.reader-dock:has(.dock-actions a[aria-busy]) .dock-more {
  color: var(--accent); background-color: var(--selected);
  box-shadow: inset 0 0 0 1px var(--im-edge);
}
@media (forced-colors:active) {
  .reader-dock a[aria-busy], .reader-dock:has(.dock-actions a[aria-busy]) .dock-more {
    outline: 2px dotted Highlight; outline-offset: -4px;
  }
}
#studio-workspace-error:not([hidden]) {
  position: fixed; z-index: 4; inset-block-start: max(.75rem, env(safe-area-inset-top));
  inset-inline-end: max(.75rem, env(safe-area-inset-right));
  width: fit-content; max-inline-size: min(24rem, calc(100vw - 1.5rem));
  margin: 0; background: var(--paper); pointer-events: none;
}
/* Keep the old geometry and scroll position until the response is valid.
   Hide the outgoing controls from both pointer and keyboard while covered. */
#main[data-im-pending], #main [data-im-pending] {
  position: relative; min-block-size: 8rem;
}
#main [data-im-pending] { min-block-size: 4rem; }
[data-im-pending] > :not(.im-skeleton) { visibility: hidden; }
#main .im-skeleton {
  position: absolute; inset: 0; overflow: clip;
  pointer-events: none; list-style: none; padding-inline: inherit; padding-block-start: inherit;
}
#main .im-skeleton > div {
  position: sticky; inset-block-start: .75rem;
  display: grid; gap: 1rem; padding-block: .5rem;
}
#main .im-skeleton span {
  display: grid; gap: .85rem; padding: clamp(1rem,2.5vw,1.65rem);
  border: 1px solid var(--line); border-radius: var(--panel-radius);
  background: var(--surface);
}
#main .im-skeleton span::before, #main .im-skeleton span::after {
  content: ""; block-size: .85rem; border-radius: 1rem;
  background: var(--selected); inline-size: 43%;
}
#main .im-skeleton span::after { inline-size: 87%; block-size: .65rem; opacity: .72; }
#main .im-skeleton span:nth-child(even)::before { inline-size: 32%; }
#main .im-skeleton span:nth-child(even)::after { inline-size: 69%; }
#main .im-skeleton span:first-child {
  width: min(13rem,48%); height: 1.6rem; margin-block: .4rem .6rem;
  padding: 0; border: none; background: var(--selected);
}
#main .im-skeleton span:first-child::before,
#main .im-skeleton span:first-child::after,
#main [data-im-pending] > .im-skeleton span:first-child { display: none; }
#main [data-im-pending] > .im-skeleton span {
  padding: .65rem; background: none; border: none;
}
@media (min-width:64rem) {
  #main > .im-skeleton > div { grid-template-columns: minmax(0,1fr) minmax(14rem,25%); }
  #main > .im-skeleton span { grid-column: 1; }
  #main > .im-skeleton span:last-child { grid-column: 2; grid-row: 2; }
}
/* Search dialog is independent of #main; keep its query and status visible. */
#reader-search-results[aria-busy=true] {
  position: relative; min-block-size: 4rem;
}
#reader-search-results[aria-busy=true] > * { visibility: hidden; }
#reader-search-results[aria-busy=true]::before {
  content: ""; display: block; position: absolute; inset: .25rem 1.4rem auto;
  width: 42%; height: .8rem; border-radius: 1rem;
  background: var(--selected); box-shadow: 0 1.4rem 0 var(--selected), 9vw 1.4rem 0 var(--selected);
}
@media (prefers-reduced-motion:no-preference) and (forced-colors:none) {
  @keyframes im-read-wait { from { opacity: .62; } to { opacity: 1; } }
  @keyframes im-read-arrive { from { opacity: .65; } to { opacity: 1; } }
  #main .im-skeleton span, #reader-search-results[aria-busy=true]:empty::before {
    animation: im-read-wait 850ms ease-in-out infinite alternate;
  }
  #main[data-im-enter] > :not(.im-skeleton) { animation: im-read-arrive 150ms ease-out; }
}
@media (forced-colors:active) {
  #main .im-skeleton span { border-color: CanvasText; }
  #main .im-skeleton span::before, #main .im-skeleton span::after,
  #main .im-skeleton span:first-child, #reader-search-results[aria-busy=true]::before {
    background: CanvasText; forced-color-adjust: none;
  }
}
"#,
    )
}
