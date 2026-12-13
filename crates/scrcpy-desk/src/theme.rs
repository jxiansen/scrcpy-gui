//! Light: slate greys with an ember accent. Dark: CPUI's stock dark
//! colours and type scale (zinc greys, blue accent). Both share the
//! compact density (14 px body, 12 px notes, 28 px rows): identical
//! metrics keep every row at the same pixel when the theme flips,
//! instead of the whole column breathing in and out by a few pixels
//! per row.

use cpui::{Color, Theme};

/// Burnt orange for light surfaces.
pub const EMBER_LIGHT: Color = Color::hex(0xC2410C);

/// The light theme: paper-white surfaces over slate 100/200.
pub fn light() -> Theme {
    Theme {
        background: Color::hex(0xF1F5F9),
        surface: Color::hex(0xFFFFFF),
        muted: Color::hex(0xF1F5F9),
        muted_foreground: Color::hex(0x64748B),
        border: Color::hex(0xE2E8F0),
        border_strong: Color::hex(0xCBD5E1),
        foreground: Color::hex(0x0F172A),
        secondary: Color::hex(0xE2E8F0),
        secondary_foreground: Color::hex(0x0F172A),
        ..Theme::light().with_font_size(14).compact()
    }
    .with_accent(EMBER_LIGHT)
}

/// The dark theme: CPUI's stock dark colours and type scale, compacted
/// to the same density as [`light()`] so switching themes never shifts
/// the layout by the accumulated spacing/height delta.
pub fn dark() -> Theme {
    Theme::dark().compact()
}
