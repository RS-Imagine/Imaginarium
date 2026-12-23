//! Styles for the shared navigation, including keyboard use and reduced motion.
use crate::styles::rule;
use std::fmt::Write;
pub const CAPACITY: u8 = 5;

pub fn base(css: &mut String) {
    // One row on both surfaces, including the smaller local workspace.
    for count in 2..=CAPACITY {
        rule(
            css,
            &format!(".primary-nav[data-items='{count}']"),
            &[("--nav-count", &count.to_string())],
        );
    }
    rule(
        css,
        ".primary-nav",
        &[
            ("display", "grid"),
            (
                "grid-template-columns",
                "repeat(var(--nav-count), minmax(0, 1fr))",
            ),
            ("position", "fixed"),
            ("bottom", "var(--dock-bottom)"),
            (
                "inset-inline",
                "max(var(--dock-edge), env(safe-area-inset-left)) max(var(--dock-edge), env(safe-area-inset-right))",
            ),
            ("max-width", "calc(90px * var(--nav-count))"),
            ("margin-inline", "auto"),
            ("min-block-size", "var(--dock-height)"),
            ("background", "var(--surface)"),
            ("border", "0"),
            ("border-radius", "var(--pill)"),
            ("font-family", "var(--rounded)"),
            ("font-weight", "700"),
            ("box-shadow", "var(--dock-shadow)"),
            ("padding", "var(--dock-pad)"),
            ("z-index", "4"),
        ],
    );
    rule(
        css,
        ".primary-nav a",
        &[
            ("flex-direction", "column"),
            ("justify-content", "center"),
            ("justify-self", "center"),
            ("width", "100%"),
            ("min-block-size", "var(--dock-target)"),
            ("padding", "3px 1px"),
            ("gap", "1px"),
            ("border-radius", "28px"),
            ("text-decoration", "none"),
            ("font-size", "var(--tab-size)"),
            ("line-height", "1.3"),
            ("color", "var(--muted)"),
        ],
    );
    crate::styles::icon(css);

    rule(
        css,
        ".primary-nav .nav-label",
        &[
            ("max-width", "100%"),
            ("min-width", "0"),
            ("line-height", "1rem"),
            ("text-align", "center"),
            ("overflow", "hidden"),
            ("display", "-webkit-box"),
            ("-webkit-box-orient", "vertical"),
            ("-webkit-line-clamp", "2"),
        ],
    );
    rule(
        css,
        ".primary-nav a:hover",
        &[
            ("background", "var(--accent-quiet)"),
            ("color", "var(--accent)"),
        ],
    );
    rule(
        css,
        ".primary-nav a[aria-current]",
        &[
            ("background", "var(--accent-soft)"),
            ("color", "var(--accent)"),
        ],
    );
    rule(
        css,
        ".primary-nav a:focus-visible",
        &[("outline-offset", "-3px")],
    );
    css.push_str("@media (forced-colors: active) {\n");
    rule(
        css,
        ".primary-nav a[aria-current]:not(:focus-visible)",
        &[
            ("outline", "2px solid Highlight"),
            ("outline-offset", "-2px"),
        ],
    );
    css.push_str("}\n");
}

/// One sliding well. A native link still carries its own current and focus
/// states without :has(), motion support, or the client shell.
pub fn selection(css: &mut String) {
    rule(
        css,
        ".reader-glass-nav",
        &[
            ("--glass-selection", "0"),
            ("--tab-room", "calc(100% - 2 * var(--dock-pad))"),
        ],
    );
    rule(
        css,
        ".reader-glass-nav > a",
        &[
            ("position", "relative"),
            ("z-index", "2"),
            ("border-radius", "var(--pill)"),
        ],
    );
    rule(
        css,
        ".reader-glass-nav > a:focus-visible",
        &[("z-index", "3")],
    );
    rule(
        css,
        ".reader-glass-nav .ui-icon",
        &[("stroke-width", "2.15")],
    );
    rule(
        css,
        ".reader-glass-nav > a[aria-current] .ui-icon",
        &[("stroke-width", "2.45")],
    );
    rule(
        css,
        ".glass-track[hidden]",
        &[("display", "none"), ("pointer-events", "none")],
    );

    css.push_str("@media (forced-colors: none) {\n@supports selector(:has(a)) {\n");
    for slot in 1..=CAPACITY {
        rule(
            css,
            &format!(".reader-glass-nav:has(> a:nth-of-type({slot})[aria-current])"),
            &[("--glass-selection", &(slot - 1).to_string())],
        );
    }
    let well = ".reader-glass-nav:has(> a:is([aria-current],[aria-busy])) > .glass-track[hidden]";
    rule(
        css,
        well,
        &[
            ("display", "block"),
            ("position", "absolute"),
            ("z-index", "1"),
            ("background", "var(--accent-soft)"),
            ("border-radius", "var(--pill)"),
        ],
    );
    rule(
        css,
        ".reader-glass-nav:has(> a[aria-current]) > a[aria-current]",
        &[("background", "transparent")],
    );
    rule(
        css,
        well,
        &[
            (
                "inset",
                "var(--dock-pad) auto var(--dock-pad) var(--dock-pad)",
            ),
            ("width", "calc(var(--tab-room) / var(--nav-count))"),
            ("translate", "calc(100% * var(--glass-selection)) 0"),
        ],
    );
    // WebKit rounds the track before percentage translation. Use the
    // nav's content box so fractional column widths never accumulate.
    css.push_str("@supports (width: 1cqw) {\n");
    rule(
        css,
        ".reader-glass-nav",
        &[("container-type", "inline-size")],
    );
    rule(
        css,
        well,
        &[(
            "translate",
            "calc(100cqw * var(--glass-selection) / var(--nav-count)) 0",
        )],
    );
    css.push_str("}\n}\n}\n");
    css.push_str("@media (prefers-reduced-motion: no-preference) and (forced-colors: none) {\n");
    rule(
        css,
        ".reader-glass-nav > .glass-track",
        &[(
            "transition",
            "translate var(--im-slow) var(--im-release), opacity var(--im-fast) var(--im-ease)",
        )],
    );
    rule(
        css,
        ".reader-glass-nav > a .ui-icon",
        &[
            (
                "transform-origin",
                "var(--glass-pointer-x,50%) var(--glass-pointer-y,50%)",
            ),
            ("transition", "scale var(--im-base) var(--im-release)"),
        ],
    );
    rule(
        css,
        ".reader-glass-nav > a:is(:active,[data-press]) .ui-icon",
        &[
            ("scale", "var(--im-pressed)"),
            ("transition-duration", "var(--im-press)"),
        ],
    );
    css.push_str("}\n");
    css.push_str("@media (forced-colors: active) {\n");
    rule(
        css,
        ".primary-nav.reader-glass-nav",
        &[("outline", "1px solid CanvasText")],
    );
    css.push_str("}\n");
}

/// A single detached destination is always a normal link, even without popovers.
pub fn actions(css: &mut String, breakpoint: &str, host: &str) {
    css.push_str(
        &r#"
.primary-nav.reader-dock { --split-gap: var(--card-gap); }
.dock-more {
  position: absolute; left: calc(100% + var(--split-gap)); top: 0;
  width: var(--dock-height); aspect-ratio: 1; border-radius: 50%;
  display: grid; background: var(--dock-fill); color: var(--paper);
  box-shadow: var(--dock-shadow);
}
.primary-nav .dock-more > a[href] {
  display: grid; place-content: center; padding: 0; border-radius: inherit;
  color: inherit; background: transparent;
}
.primary-nav .dock-more > a:focus-visible { outline-color: currentColor; }
.dock-more .ui-icon { width: 26px; height: 26px; }
.dock-more:has([aria-current])::after,
.reader-dock:has(.dock-actions [aria-current]) .dock-more::after {
  content: ""; position: absolute; inset: 0 0 auto auto; width: 14px;
  aspect-ratio: 1; background: var(--caramel); border: 2px solid var(--paper);
  border-radius: 50%; pointer-events: none;
}
button.dock-more {
  anchor-name: --reader-more; place-items: center; border: 0; padding: 0; cursor: pointer;
}
button.dock-more span {
  width: 5px; height: 5px; border-radius: 50%; background: currentColor;
  box-shadow: -9px 0, 9px 0;
}
.dock-actions:popover-open { display:grid; }
.dock-actions[popover] {
  position: fixed; margin: 0; padding: 6px; gap: 3px;
  inset: 96px max(136px,calc((100% - var(--page-max)) / 2 + 114px)) auto auto;
  width: 10rem; border: none; border-radius: var(--tile-radius);
  background: var(--surface); color: var(--ink); box-shadow: var(--dock-shadow);
}
.primary-nav .dock-actions a {
  flex-direction: row; gap: 12px; font-size: 1rem; min-height: 46px;
}
@supports (top: anchor(bottom)) {
  .dock-actions[popover] {
    position-anchor: --reader-more; top: calc(anchor(bottom) + 10px); right: anchor(right);
  }
}
@supports not selector(:popover-open) {
  button.dock-more { display: none; }
  .dock-actions[popover] { all:unset; display:contents; }
  @HOST@ .primary-nav.reader-dock { --nav-count: 5; margin-right: 0; }
}
@media (hover: hover) { .dock-more:hover { background: var(--accent-fill); } }
"#
        .replace("@HOST@", host),
    );
    writeln!(css, "@media (width < {breakpoint}) {{").unwrap();
    css.push_str(&r#"
.primary-nav.reader-dock {
  --split-edge: max(var(--dock-edge),env(safe-area-inset-left),env(safe-area-inset-right),(100% - 390px) / 2);
  inset-inline: var(--split-edge) calc(var(--split-edge) + var(--split-gap) + var(--dock-height));
  max-width: none;
}
.dock-actions[popover] {
  --im-origin: bottom right; --im-shift: var(--im-rise);
  inset: auto var(--split-edge) calc(var(--dock-bottom) + var(--dock-height) + 10px) auto;
}
@supports (top: anchor(bottom)) {
  .dock-actions[popover] { bottom: calc(anchor(top) + 10px); right: anchor(right); }
}
@supports not selector(:popover-open) {
  @HOST@ .primary-nav.reader-dock { inset-inline: var(--split-edge); margin-inline: auto; }
}
}
"#.replace("@HOST@",host));
    crate::motion::popover(css, ".dock-actions[popover]");
}
