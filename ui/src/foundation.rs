//! One light/dark palette and shape/spacing/typography scale for host or browser.
use std::fmt::{Display, Write};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
/// An sRGB color usable by non-Web renderers without parsing a CSS value.
pub struct Color(pub u8, pub u8, pub u8);

impl Display for Color {
    fn fmt(&self, output: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(output, "#{:02x}{:02x}{:02x}", self.0, self.1, self.2)
    }
}

/// Interaction colors are independent of ink so changing a layout never
/// makes active controls inherit the color reserved for headings or prose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Accent {
    pub text: Color,
    pub fill: Color,
    pub on_fill: Color,
    pub soft: Color,
    pub quiet: Color,
    pub border: Color,
    pub focus: Color,
    pub hover: Color,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub canvas: Color,
    pub surface: Color,
    pub sand: Color,
    pub well: Color,
    pub hairline: Color,
    pub ink: Color,
    pub text: Color,
    pub secondary: Color,
    pub tertiary: Color,
    pub caramel: Color,
    pub caramel_deep: Color,
    pub cocoa: Color,
    pub cocoa_deep: Color,
    pub accent: Accent,
}

pub const LIGHT: Palette = Palette {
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
pub const DARK: Palette = Palette {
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

pub const DISPLAY_FACE: &str = "ui-rounded, 'SF Pro Rounded', 'Hiragino Maru Gothic ProN', 'PingFang SC', 'Trebuchet MS', 'Noto Sans', system-ui, 'Microsoft YaHei', 'Noto Sans CJK SC', sans-serif";
pub const BODY_FACE: &str = "'SF Pro Text', 'PingFang SC', 'Noto Sans', system-ui, 'Microsoft YaHei', 'Noto Sans CJK SC', sans-serif";
pub const SERIF_FACE: &str =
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

pub fn append_palette(css: &mut String) {
    palette(css, ":root", "light", LIGHT);
    palette(css, ":root[data-theme=dark]", "dark", DARK);
    css.push_str("@media (prefers-color-scheme: dark) {\n");
    palette(css, ":root:not([data-theme=light])", "dark", DARK);
    css.push_str("}\n");
}

pub const SURFACE_TOKENS: &[(&str, &str)] = &[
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
];
pub const TYPE_TOKENS: &[(&str, &str)] = &[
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
];
pub const SPACING_TOKENS: &[(&str, &str)] = &[
    ("--card-gap", "10px"),
    ("--stack-gap", "22px"),
    ("--column-gap", "24px"),
];
