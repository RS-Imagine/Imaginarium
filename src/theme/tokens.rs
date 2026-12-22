//! Shared Reader + Studio tokens. The Nook geometry remains constant when
//! chrome moves between the bottom Dock and page header. Only the palette
//! comes from Caramel Drawer; long-form text keeps the site's font choice.
pub(super) use imaginarium_ui::foundation::BODY_FACE;
use imaginarium_ui::foundation::{self, SPACING_TOKENS, SURFACE_TOKENS, TYPE_TOKENS};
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

pub(super) fn append(css: &mut String) {
    foundation::append_palette(css);
    css.push_str(":root {\n");
    let local = &[
        ("--day-radius", "11px"),
        ("--photo-hero", "34px"),
        ("--photo-detail", "38px"),
    ];
    let editorial = &[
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
    ];
    for group in [SURFACE_TOKENS, local] {
        imaginarium_ui::styles::declarations(css, group);
    }
    imaginarium_ui::nook::geometry(css);
    for group in [SPACING_TOKENS, editorial, TYPE_TOKENS] {
        imaginarium_ui::styles::declarations(css, group);
    }
    css.push_str("}\n");
    super::rule(
        css,
        "[data-reading-font=sans]",
        &[("--reading-override", &format!("IM-sans, {BODY_FACE}"))],
    );
}
