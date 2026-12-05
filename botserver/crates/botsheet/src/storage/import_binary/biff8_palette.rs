//! The BIFF8 colour tables: the EGA set (indices 0-7) and the standard Excel
//! palette (indices 8-63) a legacy file falls back to when it carries no
//! PALETTE record.

/// The eight EGA colours every BIFF file resolves indices 0-7 against.
pub(super) fn ega_colour(index: u16) -> Option<u32> {
    let rgb = match index {
        0 => 0x00_0000,
        1 => 0xFF_FFFF,
        2 => 0xFF_0000,
        3 => 0x00_FF00,
        4 => 0x00_00FF,
        5 => 0xFF_FF00,
        6 => 0xFF_00FF,
        7 => 0x00_FFFF,
        _ => return None,
    };
    Some(rgb)
}

/// The standard Excel palette (colour indices 8-63) used when a legacy file
/// carries no PALETTE record.
pub(super) const DEFAULT_PALETTE: [u32; 56] = [
    0x00_0000, 0xFF_FFFF, 0xFF_0000, 0x00_FF00, 0x00_00FF, 0xFF_FF00, 0xFF_00FF, 0x00_FFFF,
    0x80_0000, 0x00_8000, 0x00_0080, 0x80_8000, 0x80_0080, 0x00_8080, 0xC0_C0C0, 0x80_8080,
    0x99_99FF, 0x99_3366, 0xFF_FFCC, 0xCC_FFFF, 0x66_0066, 0xFF_8080, 0x00_66CC, 0xCC_CCFF,
    0x00_0080, 0xFF_00FF, 0xFF_FF00, 0x00_FFFF, 0x80_0080, 0x80_0000, 0x00_8080, 0x00_00FF,
    0x00_CCFF, 0xCC_FFFF, 0xCC_FFCC, 0xFF_FF99, 0x99_CCFF, 0xFF_99CC, 0xCC_99FF, 0xFF_CC99,
    0x33_66FF, 0x33_CCCC, 0x99_CC00, 0xFF_CC00, 0xFF_9900, 0xFF_6600, 0x66_6699, 0x96_9696,
    0x00_3366, 0x33_9966, 0x00_3300, 0x33_3300, 0x99_3300, 0x99_3366, 0x33_3399, 0x33_3333,
];
