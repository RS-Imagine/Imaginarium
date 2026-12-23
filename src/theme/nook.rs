//! Site-specific photo, byline and article layouts using the shared cutout.
use super::rule;

pub(super) fn append(css: &mut String) {
    imaginarium_ui::nook::frame(css, false);
    // Only a leading image is promoted to a reading cover. Keep the original
    // link available and the rest of the article at its normal measure.
    rule(
        css,
        ".article-reading:has(.nook-detail)",
        &[("background", "transparent"), ("padding-inline", "0")],
    );
    rule(
        css,
        ".article-inner:has(.nook-detail) > :not(.nook-detail)",
        &[("margin-inline", "4px")],
    );
    rule(css, ".nook-detail", &[("margin-inline", "-8px")]);
    rule(
        css,
        ".nook-detail .nook-photo",
        &[("border-radius", "var(--photo-detail)")],
    );
    rule(
        css,
        ".nook-detail .nook-cut",
        &[("height", "clamp(250px,116.4cqi,470px)")],
    );
    rule(
        css,
        ".nook-detail + .article-headline h1",
        &[("font-size", "var(--hero-size)")],
    );
    rule(
        css,
        ".nook-detail + .article-headline .byline",
        &[("margin-block-start", "10px")],
    );
    imaginarium_ui::nook::media(css);
    rule(
        css,
        ".nook-text .nook-cut",
        &[
            ("background", "var(--surface)"),
            ("padding", "var(--inset) var(--inset) 6px"),
        ],
    );
    rule(
        css,
        ".nook-text .feature-read",
        &[
            ("display", "flex"),
            ("width", "fit-content"),
            ("margin", "var(--stack-gap) 0 0 auto"),
        ],
    );
    imaginarium_ui::nook::credit(css);
    rule(
        css,
        ".nook-group strong::after",
        &[
            ("content", "''"),
            ("display", "inline-block"),
            ("vertical-align", "middle"),
            ("width", "6px"),
            ("height", "6px"),
            ("border", "solid currentColor"),
            ("border-width", "0 1.5px 1.5px 0"),
            ("margin", "-5px 2px 0 9px"),
            ("transform", "rotate(45deg)"),
        ],
    );
    rule(
        css,
        ".nook-group[open] strong::after",
        &[("transform", "translateY(3px) rotate(225deg)")],
    );
    rule(
        css,
        ".nook-group .published-authors",
        &[
            ("position", "absolute"),
            ("z-index", "2"),
            ("inset", "auto auto calc(100% + var(--nook-gap)) 0"),
            ("background", "var(--surface)"),
            ("padding", "10px"),
            ("margin", "0"),
            ("box-shadow", "var(--dock-shadow)"),
            ("border-radius", "var(--tile-radius)"),
            ("max-inline-size", "min(100cqi, 19rem)"),
            ("width", "max-content"),
            ("max-height", "min(48dvh,220px)"),
            ("overflow", "auto"),
        ],
    );
    rule(
        css,
        ".nook-group .published-authors .author-chip",
        &[("min-height", "44px")],
    );
    rule(
        css,
        ".nook-group[open] .nook-credit",
        &[
            ("background", "var(--sand)"),
            ("--muted", "var(--cocoa-deep)"),
        ],
    );

    // After the lead, pair small, same-day photo notes only. A long Markdown
    // entry retains its full width and its complete chronological byline.
    rule(
        css,
        ".note-feed .note-group",
        &[("grid-template-columns", "repeat(2,minmax(0,1fr))")],
    );
    rule(
        css,
        ".note-group > :not(.nook-pair)",
        &[("grid-column", "1/-1")],
    );
    rule(
        css,
        ".nook-pair",
        &[
            ("--nook-w", "var(--nook-avatar)"),
            ("--nook-h", "var(--nook-avatar)"),
        ],
    );
    rule(
        css,
        ".nook-pair .nook-photo",
        &[("border-radius", "var(--tile-radius)")],
    );
    rule(
        css,
        ".nook-pair .nook-cut",
        &[("height", "min(115cqi, var(--pair-height))")],
    );
    rule(
        css,
        ".nook-pair .nook-credit",
        &[
            ("width", "var(--nook-avatar)"),
            ("height", "var(--nook-avatar)"),
            ("padding", "2.5px"),
        ],
    );
    rule(
        css,
        ".nook-pair .nook-credit::before",
        &[
            ("content", "''"),
            ("position", "absolute"),
            ("inset", "-2px"),
        ],
    );
    rule(
        css,
        ".nook-pair .nook-credit img",
        &[("width", "100%"), ("height", "100%")],
    );
    rule(
        css,
        ".nook-pair .nook-credit span",
        &[
            ("position", "absolute"),
            ("clip-path", "inset(50%)"),
            ("width", "1px"),
            ("height", "1px"),
            ("overflow", "hidden"),
        ],
    );
    rule(
        css,
        ".nook-pair .note-body",
        &[("font-size", "var(--body-size)"), ("line-height", "1.45")],
    );
    rule(
        css,
        ".nook-time",
        &[
            ("display", "block"),
            ("margin", "2px 4px 0"),
            ("font-size", "var(--meta-size)"),
            ("color", "var(--muted)"),
        ],
    );
    rule(
        css,
        ".nook-index",
        &[
            ("display", "flex"),
            ("align-items", "center"),
            ("gap", "12px"),
            ("justify-content", "space-between"),
        ],
    );
    rule(css, ".note-card.nook-highlight", &[("padding", "0")]);
    rule(
        css,
        ".nook-highlight .note-body",
        &[
            ("margin", "var(--card-gap) 4px 0"),
            ("font-size", "var(--body-size)"),
        ],
    );
    // A short creator strip derives solely from the bylines already on screen.
    rule(
        css,
        ".nook-writers",
        &[
            ("display", "flex"),
            ("align-items", "start"),
            ("gap", "12px"),
            ("overflow-x", "auto"),
            ("scrollbar-width", "none"),
            ("padding", "4px"),
            ("margin", "-4px"),
        ],
    );
    rule(
        css,
        ".nook-writers .published-authors",
        &[("flex", "none"), ("margin", "0")],
    );
    rule(
        css,
        ".nook-writers .author-chip",
        &[
            ("padding", "0 2px"),
            ("gap", "6px"),
            ("flex-direction", "column"),
            ("font-size", "var(--chip-size)"),
            ("max-width", "8rem"),
            ("font-weight", "700"),
            ("color", "var(--ink)"),
            ("line-height", "1.25"),
        ],
    );
    rule(
        css,
        ".nook-writers .author-chip::before",
        &[("display", "none")],
    );
    rule(
        css,
        ".nook-writers .author-chip span",
        &[
            ("white-space", "nowrap"),
            ("max-width", "100%"),
            ("overflow", "hidden"),
            ("text-overflow", "ellipsis"),
        ],
    );
    rule(
        css,
        ".nook-writers .published-author-avatar",
        &[
            ("width", "52px"),
            ("height", "52px"),
            ("background", "var(--surface)"),
            ("padding", "2px"),
            ("border", "2px solid var(--line)"),
        ],
    );
    rule(
        css,
        ".nook-writers a:is(:focus-visible,:hover) img",
        &[("border-color", "var(--caramel)")],
    );
    css.push_str(
        r#"
.nook-hero .nook-caption {
  font-size: var(--hero-size); line-height: 1.2; overflow: hidden;
  display: -webkit-box; -webkit-line-clamp: 2; -webkit-box-orient: vertical;
}
.nook-hero .nook-cut:has(.nook-caption)::after {
  background: linear-gradient(transparent 55%,rgb(43 25 17 / .78));
}
.nook-writers .published-authors:nth-child(-n+3) .published-author-avatar { border-color: var(--caramel); }
.nook-writers { max-inline-size: calc(100% + 8px); }
@media (width < 48rem) {
  .nook-index .nook-writers { gap: var(--card-gap); }
  .nook-writers .author-chip .published-author-avatar { width: 46px; height: 46px; }
}
.nook-frame .nook-tag { background: rgb(56 35 25 / .68); }
@container (width < 325px) {
"#,
    );
    rule(
        css,
        ".nook-frame .nook-caption",
        &[("font-size", "var(--meta-size)"), ("right", "16px")],
    );
    rule(
        css,
        ".nook-text .feature-read",
        &[
            ("font-size", "var(--meta-size)"),
            ("padding-inline", "10px"),
        ],
    );
    css.push_str("}\n");
    css.push_str("@media (prefers-reduced-motion: no-preference) and (forced-colors: none) {\n");
    let tappable = ":is(.nook-photo, .nook-credit, .author-chip, .feature-read, .reader-button)";
    rule(
        css,
        tappable,
        &[("transition", "scale var(--im-exit) var(--im-release)")],
    );
    rule(
        css,
        &format!("{tappable}:is(:active, [data-press])"),
        &[("scale", "var(--im-pressed)")],
    );
    css.push_str("}\n");
    css.push_str("@supports not (mask:linear-gradient(black,black)) {\n");
    rule(
        css,
        ".nook-frame > .nook-credit, .nook-group",
        &[("position", "relative"), ("margin-top", "var(--nook-gap)")],
    );
    css.push_str("}\n");
    css.push_str("@media (forced-colors: active) {\n");
    rule(
        css,
        ".nook-credit, .nook-group .published-authors",
        &[("outline", "1px solid CanvasText")],
    );
    css.push_str("}\n");
}
