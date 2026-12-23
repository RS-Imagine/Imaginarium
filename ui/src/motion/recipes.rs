//! Selector-free Web motion recipes. Components bind them to real state; no
//! routing, storage, request timers, or application markup belongs here.
use crate::styles::rule;

pub(super) fn append(css: &mut String) {
    rule(
        css,
        ":root",
        &[
            ("--im-spin-time", "750ms"),
            ("--im-breathe-time", "850ms"),
            ("--im-success-time", "530ms"),
            ("--im-locate-time", "1.5s"),
            ("--im-skeleton-phase", "-350ms"),
            (
                "--im-feedback-spin",
                "im-spin var(--im-spin-time) linear infinite",
            ),
            (
                "--im-feedback-wait",
                "im-breathe var(--im-breathe-time) ease-in-out infinite alternate",
            ),
            (
                "--im-feedback-join",
                "im-join var(--im-base) var(--im-ease) both",
            ),
            (
                "--im-feedback-done",
                "im-confirm var(--im-success-time) var(--im-ease)",
            ),
            (
                "--im-feedback-check",
                "im-check var(--im-slow) var(--im-ease)",
            ),
            (
                "--im-feedback-locate",
                "im-locate var(--im-locate-time) var(--im-ease)",
            ),
            (
                "--im-feedback-enter",
                "im-surface-in var(--im-base) var(--im-release)",
            ),
            (
                "--im-feedback-veil",
                "im-tick var(--im-fast) var(--im-ease)",
            ),
            (
                "--im-view-enter",
                "im-view-in var(--im-base) var(--im-release)",
            ),
            (
                "--im-view-follow",
                "im-view-in var(--im-base) var(--im-release) var(--im-stagger) backwards",
            ),
            (
                "--im-view-leave",
                "im-fade-out var(--im-base) var(--im-leave) both",
            ),
            (
                "--im-sheet-enter",
                "im-sheet-in var(--im-base) var(--im-release)",
            ),
        ],
    );
    css.push_str(super::MOTION);
    // Opacity and transforms do not change the size of loaded content or controls.
    css.push_str(
        r#"
@keyframes im-spin { to { rotate: 1turn; } }
@keyframes im-breathe { from { opacity: .62; } to { opacity: 1; } }
@keyframes im-view-in { from { opacity: .72; translate: 0 var(--im-rise); } }
@keyframes im-fade-out { from { opacity: 1; } to { opacity: 0; } }
@keyframes im-sheet-in { from { opacity: 0; translate: 0 var(--im-rise); } }
@keyframes im-join {
  from { background-color: var(--im-action-fill,currentColor); }
  44% { scale: 1.24 .79; background-color: var(--im-action-fill,currentColor); }
  to { background-color: transparent; }
}
@keyframes im-confirm { 28% { scale: 1.045; } }
@keyframes im-check { from { stroke-dashoffset: var(--im-check-length,22); } }
@keyframes im-locate {
  0%,55% { background-color: color-mix(in srgb,var(--accent) 10%,transparent); }
  to { background-color: transparent; }
}
}
"#,
    );
}
