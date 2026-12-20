//! Shared Reader + Studio tokens. The Nook geometry remains constant when
//! chrome moves between the bottom Dock and page header. Only the palette
//! comes from Caramel Drawer; long-form text keeps the site's font choice.
use std::fmt::{Display, Write};

#[derive(Clone, Copy)]
struct Color(u8, u8, u8);

impl Display for Color {
    fn fmt(&self, output: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(output, "#{:02x}{:02x}{:02x}", self.0, self.1, self.2)
    }
}

/// Interaction colors are independent of ink so changing a layout never
/// makes active controls inherit the color reserved for headings or prose.
#[derive(Clone, Copy)]
struct Accent {
    text: Color,
    fill: Color,
    on_fill: Color,
    soft: Color,
    quiet: Color,
    border: Color,
    focus: Color,
    hover: Color,
}

#[derive(Clone, Copy)]
struct Palette {
    canvas: Color,
    surface: Color,
    sand: Color,
    well: Color,
    hairline: Color,
    ink: Color,
    text: Color,
    secondary: Color,
    tertiary: Color,
    caramel: Color,
    caramel_deep: Color,
    cocoa: Color,
    cocoa_deep: Color,
    accent: Accent,
}

const LIGHT: Palette = Palette {
    canvas: Color(255, 248, 239),
    surface: Color(255, 255, 255),
    sand: Color(243, 231, 216),
    well: Color(238, 238, 246),
    hairline: Color(234, 223, 210),
    ink: Color(111, 78, 61),
    text: Color(58, 50, 45),
    secondary: Color(139, 127, 119),
    tertiary: Color(189, 178, 169),
    caramel: Color(201, 132, 79),
    caramel_deep: Color(182, 112, 64),
    cocoa: Color(138, 100, 80),
    cocoa_deep: Color(111, 78, 61),
    accent: Accent {
        text: Color(111, 78, 61),
        // A deeper cocoa for small cream labels (5.93:1); the original
        // caramel swatch is retained for decoration, not dense text.
        fill: Color(128, 87, 67),
        on_fill: Color(255, 248, 239),
        soft: Color(243, 231, 216),
        quiet: Color(249, 239, 229),
        border: Color(163, 108, 70),
        focus: Color(148, 99, 63),
        hover: Color(111, 78, 61),
    },
};
const DARK: Palette = Palette {
    canvas: Color(28, 22, 19),
    surface: Color(42, 33, 28),
    sand: Color(58, 46, 38),
    well: Color(44, 43, 54),
    hairline: Color(64, 51, 43),
    ink: Color(251, 243, 234),
    text: Color(230, 217, 206),
    secondary: Color(168, 153, 142),
    tertiary: Color(111, 99, 91),
    caramel: Color(182, 112, 64),
    caramel_deep: Color(153, 89, 47),
    cocoa: Color(169, 128, 106),
    cocoa_deep: Color(231, 205, 189),
    accent: Accent {
        text: Color(237, 187, 146),
        fill: Color(215, 156, 112),
        on_fill: Color(38, 26, 20),
        soft: Color(64, 43, 34),
        quiet: Color(53, 39, 31),
        border: Color(182, 112, 64),
        focus: Color(237, 187, 146),
        hover: Color(231, 176, 134),
    },
};

pub(super) struct Shell {
    pub(super) tablet_min_rem: u8,
    pub(super) desktop_px: u16,
    pub(super) mobile_header_px: u8,
    pub(super) desktop_header_px: u8,
    pub(super) dock_height_px: u8,
    pub(super) dock_target_px: u8,
    pub(super) dock_edge_px: u8,
    pub(super) dock_offset_px: u8,
}

pub(super) const SHELL: Shell = Shell {
    tablet_min_rem: 48,
    desktop_px: 1100,
    mobile_header_px: 76,
    desktop_header_px: 80,
    dock_height_px: 64,
    dock_target_px: 52,
    dock_edge_px: 20,
    dock_offset_px: 27,
};

pub(super) const TAP_TARGET_PX: u16 = 44;
pub(super) const NAV_CAPACITY: u8 = 5;

pub(super) const DISPLAY_FACE: &str = "ui-rounded, 'SF Pro Rounded', 'Hiragino Maru Gothic ProN', 'PingFang SC', 'Trebuchet MS', 'Noto Sans', system-ui, 'Microsoft YaHei', 'Noto Sans CJK SC', sans-serif";
pub(super) const BODY_FACE: &str = "'SF Pro Text', 'PingFang SC', 'Noto Sans', system-ui, 'Microsoft YaHei', 'Noto Sans CJK SC', sans-serif";
pub(super) const SERIF_FACE: &str =
    "IM-serif, 'Noto Serif CJK SC', 'Songti SC', 'Noto Serif SC', 'SimSun', serif";

fn palette(css: &mut String, selector: &str, scheme: &str, colors: Palette) {
    let dark = scheme == "dark";
    writeln!(css, "{selector} {{\n  color-scheme: {scheme};").unwrap();
    writeln!(css, "  --moon: {};", u8::from(dark)).unwrap();
    for (name, value) in [
        ("paper", colors.canvas),
        ("surface", colors.surface),
        ("dock-fill", colors.cocoa_deep),
        ("ink", colors.ink),
        ("text", colors.text),
        ("secondary", colors.secondary),
        ("tertiary", colors.tertiary),
        ("caramel", colors.caramel),
        ("caramel-deep", colors.caramel_deep),
        ("cocoa", colors.cocoa),
        ("cocoa-deep", colors.cocoa_deep),
        ("well", colors.well),
        ("sand", colors.sand),
        // Small text needs stronger contrast than the decorative swatches.
        ("muted", if dark { colors.secondary } else { colors.cocoa }),
        ("accent", colors.accent.text),
        ("accent-fill", colors.accent.fill),
        ("accent-on-fill", colors.accent.on_fill),
        ("accent-soft", colors.accent.soft),
        ("accent-quiet", colors.accent.quiet),
        ("accent-border", colors.accent.border),
        ("accent-focus", colors.accent.focus),
        ("accent-hover", colors.accent.hover),
        ("line", colors.hairline),
        ("wash", colors.sand),
        ("selected", colors.accent.soft),
    ] {
        writeln!(css, "  --{name}: {value};").unwrap();
    }
    css.push_str("}\n");
}

pub(super) fn append(css: &mut String) {
    palette(css, ":root", "light", LIGHT);
    palette(css, ":root[data-theme=dark]", "dark", DARK);
    css.push_str("@media (prefers-color-scheme: dark) {\n");
    palette(css, ":root:not([data-theme=light])", "dark", DARK);
    css.push_str("}\n");

    let px = |size| format!("{size}px");
    super::rule(
        css,
        ":root",
        &[
            ("--rounded", DISPLAY_FACE),
            ("--body-face", BODY_FACE),
            ("--display-face", SERIF_FACE),
            ("--panel-shadow", "none"),
            ("--dock-shadow", "0 10px 22px rgb(111 78 61 / .1)"),
            ("--dock-pad", "6px"),
            ("--pill", "9999px"),
            ("--gutter", "20px"),
            ("--inset", "16px"),
            ("--panel-radius", "30px"),
            ("--tile-radius", "26px"),
            ("--day-radius", "11px"),
            ("--photo-hero", "34px"),
            ("--photo-detail", "38px"),
            ("--nook-radius", &px(super::nook::RADIUS)),
            ("--nook-gap", &px(super::nook::GAP)),
            ("--author-width", &px(super::nook::AUTHOR_WIDTH)),
            ("--author-height", &px(super::nook::AUTHOR_HEIGHT)),
            ("--nook-avatar", &px(super::nook::AVATAR)),
            ("--card-gap", "10px"),
            ("--stack-gap", "22px"),
            ("--column-gap", "24px"),
            ("--page-max", "1160px"),
            ("--reading-max", "720px"),
            ("--reading-columns", "minmax(0,720fr) minmax(0,416fr)"),
            ("--figure-size", "4rem"),
            ("--tile-figure", "1.75rem"),
            ("--stat-height", "81px"),
            ("--stat-badge", "48px"),
            ("--hero-height", "clamp(250px, 88cqi, 318px)"),
            ("--lead-height", "clamp(180px, 69cqi, 250px)"),
            ("--pair-height", "196px"),
            ("--press-scale", ".97"),
            ("--quick", "160ms ease-out"),
            ("--dock-fade", "110px"),
            ("--screen-bottom", "120px"),
            ("--display-size", "2.125rem"),
            ("--hero-size", "1.4375rem"),
            ("--day-size", "1.3125rem"),
            ("--card-title-size", "1.0625rem"),
            ("--pill-name-size", ".90625rem"),
            ("--body-size", ".96875rem"),
            ("--meta-size", ".8125rem"),
            ("--eyebrow-size", ".84375rem"),
            ("--chip-size", ".78125rem"),
            ("--tab-size", ".65625rem"),
        ],
    );
    super::rule(
        css,
        "[data-reading-font=sans]",
        &[("--reading-override", &format!("IM-sans, {BODY_FACE}"))],
    );
}
