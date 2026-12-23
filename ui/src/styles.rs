//! Shared stylesheet writers. Selectors are static application code, not user input.
use std::fmt::Write;
pub fn declarations(css: &mut String, values: &[(&str, &str)]) {
    for (property, value) in values {
        writeln!(css, "  {property}: {value};").unwrap();
    }
}
pub fn rule(css: &mut String, selector: &str, declarations: &[(&str, &str)]) {
    writeln!(css, "{selector} {{").unwrap();
    self::declarations(css, declarations);
    css.push_str("}\n");
}

pub fn action_button(css: &mut String, selector: &str, surface: &str) {
    rule(
        css,
        selector,
        &[
            ("display", "inline-flex"),
            ("align-items", "center"),
            ("justify-content", "center"),
            ("min-height", "44px"),
            ("padding", ".5rem .875rem"),
            ("border", "0"),
            ("border-radius", "var(--pill)"),
            ("gap", ".25rem"),
            ("color", "var(--cocoa-deep)"),
            ("background", surface),
            ("font", "700 var(--pill-name-size)/1.25 var(--rounded)"),
            ("text-decoration", "none"),
            ("cursor", "pointer"),
        ],
    );
    rule(
        css,
        &format!("{selector}:where(:hover:not(:disabled))"),
        &[("background", "var(--accent-quiet)")],
    );
    rule(
        css,
        &format!("{selector}.is-primary"),
        &[
            ("color", "var(--accent-on-fill)"),
            ("background", "var(--accent-fill)"),
        ],
    );
    rule(
        css,
        &format!("{selector}.is-primary:hover:not(:disabled)"),
        &[("background", "var(--accent-hover)")],
    );
}
/// Appearance and interaction belong to the control, not its toolbar's DOM structure.
pub fn toolbar_button(css: &mut String) {
    css.push_str(r#"
.im-toolbar-button {
  appearance: none; box-sizing: border-box; display: inline-flex;
  align-items: center; justify-content: center; gap: .35rem;
  min-inline-size: 0; min-block-size: 44px; padding: 0; margin: 0;
  border: 0; border-radius: var(--pill); background: transparent;
  color: var(--cocoa-deep); font: 700 var(--pill-name-size)/1.25 var(--rounded); cursor: pointer;
}
.im-toolbar-button.im-toolbar-filled { min-inline-size: 44px; padding-inline: .65rem; background: var(--accent-soft); }
.im-toolbar-button[hidden] { display: none; }
.im-toolbar-button:disabled { opacity: .65; cursor: default; }
.im-toolbar-button:focus-visible { outline: 2px solid var(--accent-focus); outline-offset: -3px; }
@media (hover:hover) and (pointer:fine) and (forced-colors:none) {
  .im-toolbar-button:enabled:hover { background: var(--accent-quiet); color: var(--accent); }
}
@media (prefers-reduced-motion:no-preference) and (forced-colors:none) {
  .im-toolbar-button { transition: background-color var(--im-fast) var(--im-ease), scale var(--im-base) var(--im-release); }
  .im-toolbar-button:enabled:active { scale: var(--im-pressed); }
}
@media (forced-colors:active) {
  .im-toolbar-button { border: 1px solid ButtonText; }
  .im-toolbar-button:focus-visible { outline-color: Highlight; }
}
"#);
}

pub fn panes(css: &mut String, columns: &str, stack: &str) {
    rule(
        css,
        &format!("{columns}, {stack}"),
        &[
            ("display", "grid"),
            ("grid-template-columns", "minmax(0, 1fr)"),
            ("align-items", "start"),
            ("align-content", "start"),
            ("min-width", "0"),
        ],
    );
    rule(css, columns, &[("gap", "var(--column-gap)")]);
    rule(css, stack, &[("gap", "var(--stack-gap)")]);
}
pub fn icon(css: &mut String) {
    rule(
        css,
        ".ui-icon",
        &[
            ("display", "block"),
            ("width", "22px"),
            ("height", "22px"),
            ("flex", "none"),
        ],
    );
}

/// Append the appearance controls. Hosts can insert readiness and toolbar rules without duplicating the controls.
pub fn appearance(css: &mut String, before_icons: &str, after_icons: &str) {
    css.push_str(
        r#"
.theme-toggle, #theme-panel button {
  border: 0; background: var(--surface); font: inherit; cursor: pointer;
}
.theme-toggle {
  color: var(--ink);
  display: grid; place-items: center; flex: none; width: 44px; height: 44px;
  padding: 0; border-radius: 50%; anchor-name: --theme-trigger;
}
"#,
    );
    css.push_str(before_icons);
    css.push_str(
        r#"
.theme-toggle .nav-label { display: none; }
.theme-toggle .ui-icon { grid-area: 1 / 1; opacity: calc(1 - var(--moon)); }
.theme-toggle .ui-icon + .ui-icon { opacity: var(--moon); }
"#,
    );
    css.push_str(after_icons);
    css.push_str(r#"

#theme-panel {
  display: none; position: fixed; inset: calc(var(--header-height) + env(safe-area-inset-top)) max(12px,env(safe-area-inset-right)) auto auto;
  margin: 0; padding: 6px; border-radius: 24px; width: min(11rem,100vw - 24px);
  max-height: calc(100dvh - var(--header-height) - env(safe-area-inset-top) - 12px);
  overflow-y: auto; transform-origin: top right;
}
#theme-panel:popover-open { display: grid; }
#theme-panel button {
  color: var(--accent);
  display: flex; gap: .6rem; align-items: center; min-height: 44px; padding: 6px 12px;
  border-radius: 18px; text-align: start; outline-offset: -3px;
}
#theme-panel button[aria-pressed=true] { color: var(--accent); background: var(--accent-soft); font-weight: 620; }
#theme-panel button[aria-pressed=true]::after { content: "✓"; margin-inline-start: auto; }
@media (hover: hover) {
  #theme-panel button[aria-pressed=false]:hover { background: var(--accent-quiet); }
}
@supports (top: anchor(bottom)) {
  #theme-panel { position-anchor: --theme-trigger; inset: anchor(bottom) anchor(left) auto auto;
    margin-top: 8px; margin-right: -44px; }
}
@media (prefers-reduced-motion: no-preference) and (forced-colors: none) {
  .theme-toggle .ui-icon {
    rotate: calc(var(--moon) * 80deg);
    transition: opacity var(--im-fast) var(--im-ease), rotate var(--im-slow) var(--im-release), scale var(--im-base) var(--im-release);
  }
  .theme-toggle .ui-icon + .ui-icon { rotate: calc((var(--moon) - 1) * 80deg); }
  .theme-toggle:is(:active,[data-press]) .ui-icon { scale: .78; transition-duration: var(--im-press); }
}
@media (forced-colors: active) {
  .theme-toggle, #theme-panel { border: 1px solid CanvasText; }
}
"#);
    crate::motion::popover(css, "#theme-panel");
    crate::motion::exclusive_options(css, "#theme-panel");
}
