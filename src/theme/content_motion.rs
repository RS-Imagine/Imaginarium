//! One loading and arrival treatment for public and private read navigation.
pub(super) fn append(css: &mut String) {
    css.push_str(
        r#"
/* Keep the polite loading message available without flashing a toast. */
#view-status[data-im-reading]:not(:empty) { clip-path: inset(50%); }
#view-status a { pointer-events: auto; text-decoration: underline; }
#studio-workspace-error:not([hidden]) {
  position: fixed; z-index: 4; inset-block-start: max(.75rem, env(safe-area-inset-top));
  inset-inline-end: max(.75rem, env(safe-area-inset-right));
  width: fit-content; max-inline-size: min(24rem, calc(100vw - 1.5rem));
  margin: 0; background: var(--paper); pointer-events: none;
}
/* The outgoing page stays readable and keeps its scroll position. The
   skeleton is an overlay, never a substitute for the whole screen. */
#main[data-im-pending] { position: relative; }
#main > .im-skeleton {
  position: absolute; inset: 0 0 auto; pointer-events: none; z-index: 2;
  display: grid; justify-items: center; block-size: 100%;
  padding-inline: inherit;
}
#main .im-skeleton > div {
  position: sticky; top: .65rem; align-self: start; margin: .65rem 0;
  display: grid; gap: .35rem; grid-template-columns: 1.4fr 1fr 1.2fr .75fr;
  width: min(9rem, 50%); padding: .55rem .7rem;
  border: 1px solid var(--border, var(--selected));
  border-radius: 999px; background: var(--surface, Canvas);
  box-shadow: 0 .2rem .7rem rgb(0 0 0 / .12);
}
#main .im-skeleton span {
  height: .26rem; border-radius: 99px; background: var(--selected);
}
#main .im-skeleton span:nth-child(even) { opacity: .65; }
@media (prefers-reduced-motion:no-preference) and (forced-colors:none) {
  @keyframes im-read-wait { from { opacity: .7; } to { opacity: 1; } }
  @keyframes im-read-arrive {
    from { opacity: .94; }
    to { opacity: 1; }
  }
  #main .im-skeleton span { animation: im-read-wait 900ms ease-in-out infinite alternate; }
  #main[data-im-enter] h1 { animation: im-read-arrive 150ms ease-out; }
}
@media (forced-colors:active) {
  #main .im-skeleton > div { border-color: CanvasText; }
  #main .im-skeleton span { background: CanvasText; }
}
"#,
    )
}
