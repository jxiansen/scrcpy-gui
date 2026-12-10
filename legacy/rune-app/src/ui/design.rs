//! ScrcpyGUI's application design tokens and surfaces. See `docs/design.md`.
#![allow(dead_code)]

use rune::{El, TextStyle, col};
use rune_kit::Kit;

// Spacing scale.
pub const SP_HAIR: f32 = 2.0;
pub const SP_XS: f32 = 4.0;
pub const SP_SM: f32 = 8.0;
pub const SP_MD: f32 = 12.0;
pub const SP_LG: f32 = 16.0;
pub const SP_XL: f32 = 20.0;
pub const SP_2XL: f32 = 24.0;
pub const SP_3XL: f32 = 32.0;

// Sizes.
pub const ROW_SM: f32 = 28.0;
pub const ROW_MD: f32 = 34.0;
pub const ROW_LG: f32 = 40.0;
pub const TOPBAR_H: f32 = 48.0;
pub const ICON_TILE: f32 = 36.0;
pub const ICON_SM: f32 = 14.0;
pub const ICON_MD: f32 = 18.0;
pub const ICON_LG: f32 = 22.0;

/// Page title: 20/600.
pub fn title() -> TextStyle {
    TextStyle::new(20.0, 600.0).lh(28.0).tracking(-0.1)
}

/// Device head name: 17/650, between the page title and section titles.
pub fn device_name() -> TextStyle {
    TextStyle::new(17.0, 650.0).lh(22.0).tracking(-0.1)
}

/// The running session's elapsed timer.
pub fn timer() -> TextStyle {
    TextStyle::new(26.0, 600.0).mono().lh(32.0)
}

/// A row that keeps its height when a flex column runs short.
pub fn fixed_row(e: El, h: f32) -> El {
    e.h(h).min_h(h).shrink_by(0.0)
}

/// The standard content card: solid border plus the kit's raised elevation,
/// so cards separate from the workspace by shadow, not by a hairline alone.
pub fn card(k: &Kit) -> El {
    let card = col()
        .w_full()
        .fill(k.c.layer_01)
        .border(1.0, k.c.border_base)
        .radius(k.radius.lg)
        .padding(SP_XL);
    k.elevate(card, &k.elevation.raised)
}

/// The session panel: compact padding and the stronger border.
pub fn panel(k: &Kit) -> El {
    col()
        .fill(k.c.layer_01)
        .border(1.0, k.c.border_base)
        .radius(k.radius.lg)
        .padding(SP_LG)
}
