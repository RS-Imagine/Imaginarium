//! One mask for fluid cards: the nested element is a sibling, never stamped
//! over its picture. The two convex arcs are tangent to the cut's inner arc.
use crate::styles::rule;

pub const RADIUS: u16 = 20;
pub const GAP: u16 = 7;
pub const AUTHOR_WIDTH: u16 = 146;
pub const AUTHOR_HEIGHT: u16 = 44;
pub const AVATAR: u16 = 40;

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
pub fn cut(css: &mut String, selector: &str) {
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

/// Write the card contour; use embedded SVG fallbacks unless serving masks() alongside the sheet.
pub fn frame(css: &mut String, embedded: bool) {
    cut(css, ".nook-text .nook-cut");
    // One contour travels from the bottom edge up to the left edge. The
    // quarter-circles share tangents with their adjoining straight segments.
    // Older engines get the same bottom-anchored path as a single SVG mask.
    let clip = r#"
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
"#;
    if embedded {
        let mut sheet = clip.to_owned();
        for (name, svg) in masks() {
            let uri = format!("data:image/svg+xml,{}", crate::optics::uri(&svg));
            sheet = sheet.replace(&format!("./{name}"), &uri);
        }
        css.push_str(&sheet);
    } else {
        css.push_str(clip);
    }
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
}

pub fn media(css: &mut String) {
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
}

pub fn credit(css: &mut String) {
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
}

pub fn geometry(css: &mut String) {
    let [radius, gap, author_width, author_height, avatar] =
        [RADIUS, GAP, AUTHOR_WIDTH, AUTHOR_HEIGHT, AVATAR].map(|size| format!("{size}px"));
    crate::styles::declarations(
        css,
        &[
            ("--nook-radius", radius.as_str()),
            ("--nook-gap", gap.as_str()),
            ("--author-width", author_width.as_str()),
            ("--author-height", author_height.as_str()),
            ("--nook-avatar", avatar.as_str()),
        ],
    );
}
