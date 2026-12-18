//! Layout for public cards, article reading, and their sidebars. Not bundled into Studio.
use super::{READING_FACE, article_link_title, rule, tokens::TAP_TARGET_PX};

pub(super) fn reader_columns(css: &mut String) {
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
}

pub(super) fn reader_cards(css: &mut String) {
    // Compact cards only when two adjacent articles both have a cover and
    // an avatar. Text-only and legacy entries retain their full date credit.
    css.push_str(r#"
.reader-site .article-index { background: transparent; padding: 0; }
.article-index .article-month h2 { font-size: var(--day-size); margin-bottom: 12px; }
.article-month h2::before {
  content: ""; display: inline-block; width: 8px; height: 8px;
  border-radius: 50%; background: var(--caramel); margin: 0 8px 3px 0;
}
.article-month .article-archive-list {
  display: grid; grid-template-columns: repeat(2,minmax(0,1fr)); gap: var(--card-gap);
}
.article-archive-list > li { min-width: 0; grid-column: 1 / -1; }
.article-archive-list > li:not(:has(.nook-frame)) {
  background: var(--surface); padding-inline: var(--inset); border-radius: var(--tile-radius);
}
.article-archive-list > li:has(.nook-frame) .article-archive-link {
  padding: 8px 4px; display: flex; flex-direction: column-reverse; gap: 2px;
}
.article-archive-list .nook-caption { display: none; }
/* Keep full-width text and lead cards in reading order. */
.reader-site .article-catalog .article-list { grid-template-columns: repeat(2,minmax(0,1fr)); }
.reader-site .more-articles .article-list { grid-template-columns: repeat(3,minmax(0,1fr)); }
.article-list > li:not(.nook-pair) { grid-column: 1/-1; }
.article-archive-list > li.nook-pair { grid-column: auto; }
.article-archive-list > li:has(.nook-credit):not(.nook-pair) time { display: none; }
:is(.article-list,.article-archive-list) .nook-pair :is(.nook-tag,.nook-caption,.article-arrow) { display: none; }
:is(.article-list,.article-archive-list) .nook-pair .nook-photo .nook-cut::after { background: none; }
.article-list .nook-pair .article-link { display: block; }
.article-list .nook-pair .article-link :is(h2,h3) { font-size: var(--body-size); }
.article-list .nook-pair .article-link p { margin-top: 4px; }
.article-list .story-tile .nook-cut { height: clamp(150px, 95cqi, 210px); }
@media (width < 23rem) {
  .reader-site .more-articles .article-list { grid-template-columns: repeat(2,minmax(0,1fr)); }
  .more-articles .story-tile:first-child { grid-column: 1/-1; }
}
.home .feature-description {
  background: var(--surface); border-radius: var(--tile-radius); padding: var(--inset);
}
.feature-description .feature-title { font-size: var(--card-title-size); }
.feature-description.has-caption {
  display: grid; grid-template-columns: minmax(0,1fr) auto; gap: 4px 12px; align-items: center;
}
.feature-description.has-caption .feature-title { grid-column: 2; grid-row: 1 / 3; }
.feature-description.has-caption .feature-read {
  margin: 0; font-size: var(--meta-size); color: var(--accent-on-fill);
}
.feature-description.has-caption .feature-summary { margin: 0; }
.feature-description.has-caption .byline { grid-column: 1; }
@media (width < 23rem) {
  .feature-description.has-caption .feature-read { padding-inline: 10px; }
}
.feature-description .feature-summary { margin-block: 4px; }
.reader-site .home-intro { border-radius: var(--panel-radius); }
.reader-site .more-articles h2, .reader-site .home-short h2 { font-size: var(--day-size); }
@media (width < 48rem) {
  .reader-site main.frame:has(.nook-detail) { padding-inline: max(12px,env(safe-area-inset-left)) max(12px,env(safe-area-inset-right)); }
}
"#);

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
        ".home-short, .note-feed, .note-group",
        &[
            ("display", "grid"),
            ("grid-template-columns", "minmax(0,1fr)"),
            ("gap", "var(--card-gap)"),
        ],
    );
    rule(
        css,
        ".article-list",
        &[
            ("display", "grid"),
            ("gap", "var(--card-gap)"),
            ("margin-block-start", "var(--card-gap)"),
        ],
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
}

pub(super) fn reader_headline(css: &mut String) {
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
}

pub(super) fn reader_article(css: &mut String) {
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
@media (min-width: 1100px) and (height < 34rem) {
  .article-layout .article-context { top: 12px; max-block-size: calc(100dvh - 90px); gap: 10px; }
  .article-layout .article-context .panel { padding: 12px; }
  .article-layout .article-info { max-block-size: 30dvh; }
}
@media (width < 1100px) {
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
