//! Browser motion primitives emitted by Rust. Hosts own navigation, focus and data.
mod recipes;
use crate::styles::{declarations, rule};
use std::fmt::Write;

const MOTION: &str = "@media (prefers-reduced-motion:no-preference) and (forced-colors:none) {\n";

pub fn foundation(css: &mut String) {
    rule(
        css,
        ":root",
        &[
            ("--im-press", "90ms"),
            ("--im-fast", "140ms"),
            ("--im-exit", "160ms"),
            ("--im-base", "220ms"),
            ("--im-slow", "320ms"),
            ("--im-stagger", "24ms"),
            ("--im-rise", "6px"),
            ("--im-pressed", ".97"),
            ("--im-ease", "cubic-bezier(.2,.7,.2,1)"),
            ("--im-release", "cubic-bezier(.2,1.18,.32,1)"),
            ("--im-leave", "cubic-bezier(.4,0,1,1)"),
        ],
    );
    recipes::append(css);
    css.push_str(MOTION);
    css.push_str("@keyframes im-surface-in {\n");
    rule(css, "from", &[("opacity", "0"), ("transform", REST)]);
    css.push_str("}\n@keyframes im-arrive {\n");
    rule(
        css,
        "from",
        &[("opacity", "0"), ("translate", "0 var(--im-rise)")],
    );
    css.push_str("}\n@keyframes im-tick { from {opacity:0} }\n}\n");
}

const REST: &str = "translateY(var(--im-shift,calc(-1 * var(--im-rise)))) scale(var(--im-pressed))";

/// Native popovers remain responsible for focus, Escape, outside clicks and dismissal.
/// Older engines get an entrance only; never keep an interactive closed layer alive.
pub fn popover(css: &mut String, selector: &str) {
    let open = format!("{selector}:popover-open");
    css.push_str(MOTION);
    rule(
        css,
        selector,
        &[("transform-origin", "var(--im-origin,top right)")],
    );
    rule(css, &open, &[("animation", "var(--im-feedback-enter)")]);
    rule(
        css,
        &format!("{open}::backdrop"),
        &[("animation", "var(--im-feedback-veil)")],
    );
    css.push_str("@supports (transition-behavior:allow-discrete) and (interactivity:inert) and (overlay:auto) {\n");
    rule(
        css,
        selector,
        &[
            ("opacity", "0"),
            ("transform", REST),
            ("interactivity", "inert"),
            ("pointer-events", "none"),
            (
                "transition",
                "opacity var(--im-exit) var(--im-leave), transform var(--im-exit) var(--im-leave), display var(--im-exit) allow-discrete, overlay var(--im-exit) allow-discrete",
            ),
        ],
    );
    rule(
        css,
        &open,
        &[
            ("opacity", "1"),
            ("transform", "none"),
            ("interactivity", "auto"),
            ("pointer-events", "auto"),
            ("animation", "none"),
            ("transition-duration", "var(--im-base)"),
            ("transition-timing-function", "var(--im-release)"),
        ],
    );
    rule(
        css,
        &format!("{selector}:not(:popover-open)::backdrop"),
        &[("display", "none"), ("pointer-events", "none")],
    );
    css.push_str("@starting-style {\n");
    rule(css, &open, &[("opacity", "0"), ("transform", REST)]);
    css.push_str("}\n}\n}\n");
}

/// Preserve native modal focus restoration. Closing is deliberately immediate.
pub fn enter(css: &mut String, open_selector: &str, origin: &str) {
    css.push_str(MOTION);
    rule(
        css,
        open_selector,
        &[
            ("transform-origin", origin),
            ("animation", "var(--im-feedback-enter)"),
        ],
    );
    css.push_str("}\n");
}

/// A real native backdrop fades in; dismissal stays entirely native.
pub fn backdrop(css: &mut String, open: &str) {
    css.push_str(MOTION);
    rule(
        css,
        &format!("{open}::backdrop"),
        &[("animation", "var(--im-feedback-veil)")],
    );
    css.push_str("}\n");
}

/// One well follows exactly one pressed button. No effect if JS has not selected one.
pub fn exclusive_options(css: &mut String, panel: &str) {
    css.push_str(MOTION);
    let set = format!("{panel}:has(> button[aria-pressed=true])");
    rule(css, &set, &[("grid-auto-rows", "1fr")]);
    rule(
        css,
        &format!("{set}::before"),
        &[
            ("content", "\"\""),
            ("grid-area", "1 / 1"),
            ("border-radius", "18px"),
            ("background", "var(--accent-soft)"),
            ("pointer-events", "none"),
            ("translate", "0 calc(100% * var(--im-choice,0))"),
            ("transition", "translate var(--im-base) var(--im-release)"),
        ],
    );
    for i in 1..=3 {
        rule(
            css,
            &format!("{set} > button:nth-of-type({i})"),
            &[("grid-area", &format!("{i} / 1"))],
        );
        if i > 1 {
            rule(
                css,
                &format!("{panel}:has(> button:nth-of-type({i})[aria-pressed=true])"),
                &[("--im-choice", &(i - 1).to_string())],
            );
        }
    }
    rule(
        css,
        &format!("{set} > button[aria-pressed]"),
        &[("position", "relative"), ("background", "transparent")],
    );
    writeln!(css,"@media (hover:hover) {{ {set} > button[aria-pressed=false]:hover {{background:var(--accent-quiet)}} }}").unwrap();
    rule(
        css,
        &format!("{set} > button[aria-pressed=true]::after"),
        &[("animation", "im-tick var(--im-fast) var(--im-ease)")],
    );
    css.push_str("}\n");
}

/// Multiple chips never share a moving indicator; their fill is painted on ::before.
pub fn multi_options(css: &mut String, chips: &str) {
    // A ring does not resize or refetch the avatar; initials receive the same treatment.
    let avatar = ":is(span[aria-hidden=true],img)";
    rule(
        css,
        &format!("{chips} > {avatar}"),
        &[
            ("outline", "2px solid transparent"),
            ("outline-offset", "-2px"),
        ],
    );
    rule(
        css,
        &format!("{chips}[aria-pressed=true] > {avatar}"),
        &[("outline-color", "var(--accent-on-fill)")],
    );
    css.push_str("@media (forced-colors:active) {");
    rule(
        css,
        &format!("{chips}[aria-pressed=true] > {avatar}"),
        &[("outline-color", "Highlight")],
    );
    css.push_str("}\n");
    css.push_str(MOTION);
    rule(
        css,
        &format!("{chips} > {avatar}"),
        &[("transition", "outline-color var(--im-fast) var(--im-ease)")],
    );
    rule(
        css,
        chips,
        &[("transition", "scale var(--im-base) var(--im-release)")],
    );
    rule(
        css,
        &format!("{chips}:is(:active,[data-press])"),
        &[
            ("scale", "var(--im-pressed)"),
            ("transition-duration", "var(--im-press)"),
        ],
    );
    rule(
        css,
        &format!("{chips}::before"),
        &[(
            "transition",
            "background-color var(--im-fast) var(--im-ease)",
        )],
    );
    css.push_str("}\n");
}

/// Only the host marks genuinely new nodes. Ordinals above four share the final beat.
/// The content selector excludes decorative frames, authors and avatars.
pub fn arrivals(css: &mut String, item: &str, content: &str) {
    css.push_str(MOTION);
    for i in 1..=4 {
        rule(
            css,
            &format!("{item}[data-im-arrive='{i}']"),
            &[("--im-beat", &i.to_string())],
        );
    }
    writeln!(css, "{item}[data-im-arrive] > {content} {{").unwrap();
    declarations(
        css,
        &[(
            "animation",
            "im-arrive var(--im-base) var(--im-release) calc(var(--im-beat,0) * var(--im-stagger)) backwards",
        )],
    );
    css.push_str("}\n}\n");
}
