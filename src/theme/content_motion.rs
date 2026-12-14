//! One loading and arrival treatment for public and private read navigation.
pub(super) fn append(css: &mut String) {
    css.push_str(
        r#"
/* Keep the polite loading message available without flashing a toast. */
#view-status[data-im-reading]:not(:empty) { clip-path: inset(50%); }
#main[data-im-pending] { position: relative; overflow: clip; }
#main[data-im-pending] > :not(.im-skeleton) { visibility: hidden; }
#main > .im-skeleton {
  position: absolute; inset: 0; pointer-events: none;
  padding-inline: inherit;
}
#main .im-skeleton > div { position: sticky; top: .75rem; }
#main .im-skeleton span {
  display: grid; gap: 1rem; padding-block: .65rem 2.65rem;
}
#main .im-skeleton span::before, #main .im-skeleton span::after {
  content: ""; display: block; border-radius: 99px; background: var(--selected);
  height: 1.3rem; width: min(46%,20rem);
}
#main .im-skeleton span::after {
  width: min(90%,46rem); height: .75rem;
  opacity: .62; box-shadow: 0 1.4rem var(--selected);
}
#main .im-skeleton span:nth-child(even)::before { width: min(32%,16rem); }
#main .im-skeleton span:nth-child(even)::after { width: min(72%,36rem); }
@media (prefers-reduced-motion:no-preference) and (forced-colors:none) {
  @keyframes im-read-wait { from { opacity: .55; } to { opacity: 1; } }
  @keyframes im-read-arrive { from { opacity: .45; } to { opacity: 1; } }
  #main .im-skeleton { animation: im-read-wait 950ms ease-in-out infinite alternate; }
  #main[data-im-enter] { animation: im-read-arrive 180ms ease-out; }
}
@media (forced-colors:active) {
  #main .im-skeleton span::before, #main .im-skeleton span::after {
    background: CanvasText; opacity: .45;
  }
}
"#,
    )
}
