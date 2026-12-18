//! One loading and arrival treatment for public and private read navigation.
pub(super) fn append(css: &mut String) {
    css.push_str(
        r#"
/* Keep the polite loading message available without flashing a toast. */
#view-status[data-im-reading]:not(:empty) { clip-path: inset(50%); }
#view-status a { pointer-events: auto; text-decoration: underline; }
/* Move the lens on activation; aria-current still describes the page on screen. */
.primary-nav.reader-dock:has(> a:nth-of-type(1)[aria-busy]) { --glass-selection: 0; }
.primary-nav.reader-dock:has(> a:nth-of-type(2)[aria-busy]) { --glass-selection: 1; }
.primary-nav.reader-dock:has(> a:nth-of-type(3)[aria-busy]) { --glass-selection: 2; }
.primary-nav.reader-dock:has(> a:nth-of-type(4)[aria-busy]) { --glass-selection: 3; }
.primary-nav.reader-dock:has(.dock-more a[aria-busy]) > .glass-track {
  opacity: 0;
}
.primary-nav.reader-dock:has(a[aria-busy]) a[aria-current]:not([aria-busy],:focus-visible) {
  color: var(--muted); background-color: transparent;
}
.reader-dock a[aria-busy],
.reader-dock .dock-more:has(a[aria-busy]) {
  color: var(--accent); background-color: var(--selected);
  box-shadow: inset 0 0 0 1px var(--im-edge);
}
@media (forced-colors:active) {
  .reader-dock a[aria-busy], .reader-dock .dock-more:has(a[aria-busy]) {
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
#main[data-im-pending] { position: relative; min-block-size: min(25rem,58dvh); }
#main [data-im-pending] { position: relative; min-block-size: 4rem; }
[data-im-pending] > :not(.im-skeleton) { visibility: hidden; }
/* Keep the inline mobile editor between its cards. Re-boxing the flattened
   list would move the editor on every slow query. */
@media (width < 48rem) {
  #studio-short-list .studio-draft-list[data-im-pending] > .im-skeleton { display: none; }
  #studio-short-list [data-im-pending] > .studio-short-card { position: relative; }
  #studio-short-list [data-im-pending] > .studio-short-card::before {
    content: ""; visibility: visible; pointer-events: none; position: absolute;
    inset: 1rem auto auto 1rem; inline-size: 60%; block-size: .8rem; border-radius: 1rem;
    background: var(--selected); box-shadow: 0 1.65rem var(--selected), 0 3.3rem var(--selected);
  }
}
#main .im-skeleton {
  position: absolute; inset: 0; overflow: clip;
  pointer-events: none; list-style: none; padding-inline: inherit; padding-block-start: inherit;
}
#main .im-skeleton > div {
  position: sticky; inset-block-start: .75rem;
  display: grid; align-items: start; gap: var(--column-gap); padding-block: .5rem;
}
#main .im-skeleton :is(.im-primary,.im-secondary) {
  display: grid; gap: 1rem; padding: var(--inset);
  border: 1px solid var(--line); border-radius: var(--panel-radius);
  background: var(--surface);
}
#main .im-skeleton span {
  display: grid; gap: .85rem; padding-block: .6rem;
  border-block-start: 1px solid var(--line);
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
#main .im-secondary span:last-child,
#main [data-im-pending] > .im-skeleton span:first-child { display: none; }
#main [data-im-pending] > .im-skeleton .im-primary {
  padding: .5rem; background: none; border: none;
}
/* Follow the incoming view, not the outgoing page. Narrow readers stack their
   context; editor info and the calendar already have local mobile controls. */
@media (min-width:1100px) {
  #main:is([data-im-pending=reader],[data-im-pending=article]) > .im-skeleton > div {
    grid-template-columns: var(--reading-columns);
  }
}
@media (min-width:68rem) {
  #main[data-im-pending=drafts] > .im-skeleton > div { grid-template-columns: minmax(0,1fr) 18rem; }
}
@media (min-width:62rem) {
  #main[data-im-pending=editor] > .im-skeleton > div { grid-template-columns: minmax(0,1fr) minmax(17rem,24%); }
}
@media (min-width:48rem) {
  #main[data-im-pending=shorts] > .im-skeleton > div { grid-template-columns: minmax(0,1.35fr) minmax(21rem,1fr); }
}
@media (width < 68rem) { #main[data-im-pending=drafts] .im-secondary { display: none; } }
@media (width < 1100px) { #main[data-im-pending=article] .im-secondary { display: none; } }
@media (width < 62rem) { #main[data-im-pending=editor] .im-secondary { display: none; } }
@media (width < 48rem) { #main[data-im-pending=shorts] .im-secondary { display: none; } }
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
  @keyframes im-read-arrive {
    from { opacity: .72; translate: 0 6px; }
    to { opacity: 1; translate: none; }
  }
  #studio-short-list [data-im-pending] > .studio-short-card::before,
  #main .im-skeleton :is(.im-primary,.im-secondary), #reader-search-results[aria-busy=true]:empty::before {
    animation: im-read-wait 850ms ease-in-out infinite alternate;
  }
  #main .im-skeleton .im-secondary { animation-delay: -350ms; }
  /* Never animate #main or a wrapper around a fixed dock, dialog or calendar.
     Primary content settles first; side information follows by one beat. */
  #main[data-im-enter] :is(.home-writing,.home-heading,.reader-columns > section,.reader-columns > article,
      .studio-manage-layout > .studio-list-panel,.studio-editor-document,.studio-edit-layout > .studio-editor,#studio-short-list),
  #main[data-im-enter] > :is(.studio-settings,.studio-editor,.studio-preview-panel) {
    animation: im-read-arrive 225ms var(--im-release);
  }
  #main[data-im-enter]:not([data-im-enter=primary]) :is(.reader-columns > aside,.reader-columns > .shorts-context,
      .studio-list-context,#studio-article-context,#studio-short-composer) {
    animation: im-read-arrive 260ms var(--im-release) 32ms backwards;
  }
}
@media (forced-colors:active) {
  #main .im-skeleton :is(.im-primary,.im-secondary) { border-color: CanvasText; }
  #studio-short-list [data-im-pending] > .studio-short-card::before,
  #main .im-skeleton span::before, #main .im-skeleton span::after,
  #main .im-skeleton span:first-child, #reader-search-results[aria-busy=true]::before {
    background: CanvasText; forced-color-adjust: none;
  }
}
"#,
    )
}
