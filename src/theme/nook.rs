//! One mask for fluid cards: the nested element is a sibling, never stamped
//! over its picture. The two convex arcs are tangent to the cut's inner arc.
use super::rule;

pub(super) const RADIUS: u16 = 20;
pub(super) const GAP: u16 = 7;
pub(super) const AUTHOR_WIDTH: u16 = 146;
pub(super) const AUTHOR_HEIGHT: u16 = 44;
pub(super) const AVATAR: u16 = 40;

/// Match the CSS mask when a browser needs the SVG fallback. Fixed-size
/// slots retain their bottom-left anchor at fractional viewport sizes.
pub fn masks() -> [(&'static str, String); 2] {
    [
        ("nook.svg", AUTHOR_WIDTH, AUTHOR_HEIGHT),
        ("nook-pair.svg", AVATAR, AVATAR),
    ].map(|(name, width, height)| {
        let edge = width + GAP + RADIUS;
        let top = height + GAP - RADIUS;
        let r = RADIUS;
        (name, format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="100%" height="100%"><svg y="100%" overflow="visible"><path d="M0 -4096H4096V0H{edge}a{r} {r} 0 0 1 -{r} -{r}V-{top}a{r} {r} 0 0 0 -{r} -{r}H{r}a{r} {r} 0 0 1 -{r} -{r}Z"/></svg></svg>"#,
        ))
    })
}

/// The caller chooses the slot size (--nook-w, --nook-h), not the outer width.
/// Keep the outer corners on the element's own border radius.
pub(crate) fn cut(css: &mut String, selector: &str) {
    let mask = [
        // Full-width strip above the notch and full-height strip to its right.
        "linear-gradient(#000 0 0) left top / 100% calc(100% - var(--ch) - var(--r))",
        "linear-gradient(#000 0 0) right top / calc(100% - var(--cw) - var(--r)) 100%",
        // Connect tangent points on either side of the inner fillet.
        "linear-gradient(#000 0 0) right top / calc(100% - var(--r)) calc(100% - var(--ch))",
        "linear-gradient(#000 0 0) right top / calc(100% - var(--cw)) calc(100% - var(--r))",
        // Spell out both offsets: Firefox rejects 3-value layer positions.
        "var(--outer) left 0px bottom var(--ch) / var(--r) var(--r)",
        "var(--outer) left var(--cw) bottom 0px / var(--r) var(--r)",
        "radial-gradient(circle var(--r) at left bottom,transparent calc(100% - .6px),#000 100%) left calc(var(--cw) - var(--r)) bottom calc(var(--ch) - var(--r)) / var(--r) var(--r)",
    ].join(" no-repeat, ") + " no-repeat";
    rule(
        css,
        selector,
        &[
            (
                "--cw",
                "calc(var(--nook-w, var(--author-width)) + var(--nook-gap))",
            ),
            (
                "--ch",
                "calc(var(--nook-h, var(--author-height)) + var(--nook-gap))",
            ),
            (
                "--r",
                "min(var(--nook-radius), var(--ch) / 2, var(--cw) / 2)",
            ),
            (
                "--outer",
                "radial-gradient(circle var(--r) at right top,#000 calc(100% - .6px),transparent 100%)",
            ),
            ("mask", &mask),
        ],
    );
}

pub(super) fn append(css: &mut String) {
    cut(css, ".nook-text .nook-cut");
    // One contour travels from the bottom edge up to the left edge. The
    // quarter-circles share tangents with their adjoining straight segments.
    // Older engines get the same bottom-anchored path as a single SVG mask.
    css.push_str(
        r#"
.nook-photo .nook-cut {
  --cw: calc(var(--nook-w, var(--author-width)) + var(--nook-gap));
  --ch: calc(var(--nook-h, var(--author-height)) + var(--nook-gap));
  --r: var(--nook-radius);
}
@supports (clip-path: shape(from 0 0, arc by 20px 20px of 20px cw, close)) {
  .nook-photo .nook-cut {
    clip-path: shape(from 0 0, hline to 100%, vline to 100%,
      hline to calc(var(--cw) + var(--r)),
      arc to var(--cw) calc(100% - var(--r)) of var(--r) cw,
      vline to calc(100% - var(--ch) + var(--r)),
      arc to calc(var(--cw) - var(--r)) calc(100% - var(--ch)) of var(--r) ccw,
      hline to var(--r),
      arc to 0 calc(100% - var(--ch) - var(--r)) of var(--r) cw, close);
  }
}
@supports not (clip-path: shape(from 0 0, arc by 20px 20px of 20px cw, close)) {
  .nook-photo .nook-cut { mask: url("./nook.svg") left bottom / 100% 100% no-repeat; }
  .nook-pair .nook-photo .nook-cut { mask-image: url("./nook-pair.svg"); }
}
"#,
    );
    // The image and author never share a hit area, even with two lines of text.
    rule(
        css,
        ".nook-frame",
        &[
            ("position", "relative"),
            ("min-width", "0"),
            ("container-type", "inline-size"),
        ],
    );
    rule(
        css,
        ".nook-photo, .nook-cut",
        &[
            ("display", "block"),
            ("position", "relative"),
            ("border-radius", "var(--panel-radius)"),
        ],
    );
    rule(
        css,
        ".nook-photo",
        &[
            ("color", "#fff"),
            ("text-decoration", "none"),
            ("outline-offset", "3px"),
        ],
    );
    rule(
        css,
        ".nook-photo .nook-cut",
        &[
            ("height", "var(--lead-height)"),
            ("background", "var(--sand)"),
            ("overflow", "hidden"),
            ("border-radius", "inherit"),
        ],
    );
    rule(
        css,
        ".nook-hero .nook-photo",
        &[("border-radius", "var(--photo-hero)")],
    );
    rule(
        css,
        ".nook-hero .nook-cut",
        &[("height", "var(--hero-height)")],
    );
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
    rule(
        css,
        ".nook-photo img",
        &[
            ("width", "100%"),
            ("height", "100%"),
            ("object-fit", "cover"),
            ("display", "block"),
        ],
    );
    rule(
        css,
        ".nook-photo .nook-cut::after",
        &[
            ("content", "''"),
            ("position", "absolute"),
            ("inset", "0"),
            ("pointer-events", "none"),
            (
                "background",
                "radial-gradient(ellipse at center,transparent 40%,rgb(0 0 0 / .22))",
            ),
        ],
    );
    rule(
        css,
        ".nook-photo .nook-cut:has(.nook-caption)::after",
        &[(
            "background",
            "linear-gradient(transparent 60%,rgb(0 0 0 / .58)),radial-gradient(ellipse at center,transparent 40%,rgb(0 0 0 / .22))",
        )],
    );
    rule(
        css,
        ".nook-tag, .nook-caption",
        &[
            ("position", "absolute"),
            ("z-index", "1"),
            ("font-family", "var(--rounded)"),
            ("font-weight", "700"),
            ("color", "#fff"),
        ],
    );
    rule(
        css,
        ".nook-tag",
        &[
            ("inset", "14px auto auto 14px"),
            ("display", "inline-flex"),
            ("gap", "4px"),
            ("align-items", "center"),
            ("height", "28px"),
            ("padding-inline", "10px"),
            ("font-size", "var(--chip-size)"),
            ("background", "var(--accent-fill)"),
            ("color", "#fff"),
            ("border-radius", "var(--pill)"),
        ],
    );
    rule(
        css,
        ".nook-tag .ui-icon",
        &[("width", "14px"), ("height", "14px")],
    );
    rule(
        css,
        ".nook-caption",
        &[
            (
                "inset",
                "auto 20px 14px calc(var(--author-width) + 2 * var(--nook-gap) + var(--nook-radius))",
            ),
            ("text-align", "end"),
            ("font-size", "var(--card-title-size)"),
            ("line-height", "1.25"),
            ("text-wrap", "balance"),
        ],
    );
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
    rule(
        css,
        ".nook-frame > .nook-credit, .nook-group",
        &[("position", "absolute"), ("inset", "auto auto 0 0")],
    );
    rule(
        css,
        ".nook-credit",
        &[
            ("display", "flex"),
            ("align-items", "center"),
            ("gap", "8px"),
            ("list-style", "none"),
            ("width", "var(--author-width)"),
            ("height", "var(--author-height)"),
            ("padding", "6px 10px 6px 6px"),
            ("border-radius", "var(--pill)"),
            ("color", "var(--ink)"),
            ("background", "var(--surface)"),
            ("font-family", "var(--rounded)"),
            ("cursor", "pointer"),
            ("text-decoration", "none"),
        ],
    );
    rule(
        css,
        ".nook-credit::-webkit-details-marker",
        &[("display", "none")],
    );
    rule(
        css,
        ".nook-credit img",
        &[
            ("width", "32px"),
            ("height", "32px"),
            ("object-fit", "cover"),
            ("flex", "none"),
            ("background", "var(--sand)"),
            ("border-radius", "50%"),
        ],
    );
    rule(
        css,
        ".nook-credit span",
        &[("display", "grid"), ("min-width", "0"), ("gap", "2px")],
    );
    rule(
        css,
        ".nook-credit strong, .nook-credit small",
        &[
            ("white-space", "nowrap"),
            ("overflow", "hidden"),
            ("text-overflow", "ellipsis"),
            ("line-height", "1.1"),
            ("font-size", "var(--pill-name-size)"),
        ],
    );
    rule(
        css,
        ".nook-credit small",
        &[
            ("font-family", "var(--body-face)"),
            ("font-size", ".71875rem"),
            ("letter-spacing", "-.02em"),
            ("color", "var(--muted)"),
            ("font-weight", "500"),
            ("font-variant-numeric", "tabular-nums"),
        ],
    );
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
    css.push_str("@media (prefers-reduced-motion: no-preference) {\n");
    let tappable = ":is(.nook-photo, .nook-credit, .author-chip, .feature-read, .reader-button)";
    rule(css, tappable, &[("transition", "scale var(--quick)")]);
    rule(
        css,
        &format!("{tappable}:is(:active, [data-press])"),
        &[("scale", "var(--press-scale)")],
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
