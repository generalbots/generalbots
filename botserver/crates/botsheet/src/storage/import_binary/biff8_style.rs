//! BIFF8 style tables (FONT / FORMAT / XF / PALETTE) mapped onto the model.
//!
//! `.xls` stores cell formatting out of line: each cell record carries an XF
//! index, the XF points at a font and a number format, and FONT/FORMAT records
//! live once per workbook. This module turns those tables into the same
//! [`CellStyle`] + number-format pair the OOXML importer produces, so a styled
//! legacy workbook lands in the model like a modern one (#3194).
//!
//! Everything here is pure: no I/O, no parser state, fully unit-testable.

use super::biff8_palette::{ega_colour, DEFAULT_PALETTE};
use botsheet_core::types::CellStyle;
use std::collections::HashMap;

/// `icv` meaning "automatic / system window text"; the theme decides, so the
/// model gets no explicit colour.
pub(super) const AUTOMATIC_COLOUR: u16 = 0x7FFF;

/// The BIFF8 default row height, in twips (12.75 pt): a ROW record carrying it
/// adds nothing over the sheet default.
pub(super) const DEFAULT_ROW_HEIGHT_TWIPS: u16 = 255;

/// The BIFF8 default column width, in 1/256 character units (8 characters).
pub(super) const DEFAULT_COLUMN_WIDTH: u16 = 2048;

/// One FONT record.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Font {
    /// Height in twips (1/20 pt).
    pub height_twips: u16,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    /// BIFF colour index (`icv`).
    pub colour: u16,
    pub name: String,
}

/// One XF record (cell or style).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Xf {
    pub font: u16,
    pub format: u16,
    /// Byte 6: bits 0-2 horizontal alignment, bit 3 wrap, bits 4-6 vertical.
    pub alignment: u8,
    /// Bytes 18-19: bits 0-6 fill pattern, bits 7-13 pattern background.
    pub pattern: u16,
    /// Line styles of the four borders (bytes 10-13), packed 4 bits each.
    pub borders: u32,
}

impl Xf {
    fn horizontal(&self) -> Option<&'static str> {
        match self.alignment & 0x07 {
            1 => Some("left"),
            2 => Some("center"),
            3 => Some("right"),
            5 => Some("justify"),
            _ => None,
        }
    }

    fn vertical(&self) -> Option<&'static str> {
        match (self.alignment >> 4) & 0x07 {
            0 => Some("top"),
            1 => Some("middle"),
            2 => Some("bottom"),
            3 => Some("justify"),
            _ => None,
        }
    }

    /// Fill pattern 0 is "no fill"; anything else paints the pattern colour.
    fn fill_pattern(&self) -> bool {
        self.pattern & 0x3F != 0
    }

    /// Pattern colour index (bits 0-6). Index 64 is "automatic".
    fn fill_colour(&self) -> u16 {
        self.pattern & 0x7F
    }

    fn has_border(&self) -> bool {
        self.borders & 0x0F0F != 0 || self.borders & 0xF0F0 != 0
    }
}

/// The workbook-global style tables, plus the palette they resolve against.
#[derive(Debug, Clone, Default)]
pub(super) struct StyleTable {
    /// One slot per BIFF font index; slot 4 is intentionally `None`.
    fonts: Vec<Option<Font>>,
    xfs: Vec<Xf>,
    formats: HashMap<u16, String>,
    /// RGB values for colour indices 8.. only (the PALETTE record body).
    palette: Vec<u32>,
}

impl StyleTable {
    /// Appends one FONT record.
    ///
    /// BIFF8 leaves font index 4 unused ("the fifth font and all following
    /// fonts are referenced with one-based indexes"), so a placeholder keeps
    /// the vector position equal to the index an XF actually references.
    pub(super) fn push_font(&mut self, font: Font) {
        if self.fonts.len() == 4 {
            self.fonts.push(None);
        }
        self.fonts.push(Some(font));
    }

    pub(super) fn push_xf(&mut self, xf: Xf) {
        self.xfs.push(xf);
    }

    pub(super) fn push_format(&mut self, id: u16, code: String) {
        self.formats.insert(id, code);
    }

    /// Replaces the user palette (colour indices 8 upward, 0x00RRGGBB).
    pub(super) fn set_palette(&mut self, colours: Vec<u32>) {
        if !colours.is_empty() {
            self.palette = colours;
        }
    }

    #[must_use]
    pub(super) fn xf(&self, index: u16) -> Option<&Xf> {
        self.xfs.get(index as usize)
    }

    #[must_use]
    pub(super) fn font(&self, index: u16) -> Option<&Font> {
        self.fonts.get(index as usize)?.as_ref()
    }

    /// The workbook's default font (index 0), used to tell "explicitly styled"
    /// apart from "carries the workbook default".
    fn default_font(&self) -> Font {
        self.fonts
            .first()
            .and_then(Option::as_ref)
            .cloned()
            .unwrap_or_default()
    }

    /// Resolves a BIFF colour index to `#rrggbb`.
    ///
    /// Indices 0-7 are the EGA set, 8-63 the workbook palette (or the standard
    /// Excel palette when the file has no PALETTE record), and anything above
    /// that is a system/theme colour the model cannot name.
    #[must_use]
    pub(super) fn rgb(&self, index: u16) -> Option<String> {
        let rgb = match index {
            0..=7 => ega_colour(index)?,
            8..=63 => {
                let offset = usize::from(index - 8);
                match self.palette.get(offset).copied() {
                    Some(rgb) => rgb,
                    None => *DEFAULT_PALETTE.get(offset)?,
                }
            }
            _ => return None,
        };
        Some(format!(
            "#{:02X}{:02X}{:02X}",
            (rgb >> 16) & 0xFF,
            (rgb >> 8) & 0xFF,
            rgb & 0xFF
        ))
    }

    /// The number-format code an XF references, when it is not `General`.
    #[must_use]
    pub(super) fn format_code(&self, index: u16) -> Option<String> {
        let xf = self.xf(index)?;
        match self.formats.get(&xf.format) {
            Some(code) if !code.is_empty() && !code.eq_ignore_ascii_case("general") => {
                Some(code.clone())
            }
            Some(_) => None,
            None => builtin_format_code(xf.format),
        }
    }

    /// The visual style an XF carries, or `None` when it only repeats the
    /// workbook default (a plain cell stays plain, like the OOXML importer).
    #[must_use]
    pub(super) fn cell_style(&self, index: u16) -> Option<CellStyle> {
        let xf = self.xf(index)?;
        let font = self.font(xf.font);
        let default = self.default_font();

        let weight = match font {
            Some(font) if font.bold => Some("bold".to_string()),
            _ => None,
        };
        let style = match font {
            Some(font) if font.italic => Some("italic".to_string()),
            _ => None,
        };
        let decoration = match font {
            Some(font) => {
                let mut parts = Vec::new();
                if font.underline {
                    parts.push("underline");
                }
                if font.strike {
                    parts.push("line-through");
                }
                if parts.is_empty() {
                    None
                } else {
                    Some(parts.join(" "))
                }
            }
            None => None,
        };
        let colour = font
            .filter(|font| font.colour != AUTOMATIC_COLOUR && font.colour != default.colour)
            .and_then(|font| self.rgb(font.colour));
        let background = if xf.fill_pattern() {
            self.rgb(xf.fill_colour())
        } else {
            None
        };
        let text_align = xf.horizontal().map(str::to_string);
        let vertical_align = xf.vertical().map(str::to_string);
        let border = if xf.has_border() {
            Some("1px solid".to_string())
        } else {
            None
        };
        // A font size or family different from the workbook default is real
        // formatting even when no other attribute is set.
        let font_size = font.map(|font| u32::from(font.height_twips / 20));
        let font_family = font.map(|font| font.name.clone());
        let custom_size = font.is_some_and(|font| font.height_twips != default.height_twips);
        let custom_family = font.is_some_and(|font| font.name != default.name);

        // `vertical_align` is carried along but never *creates* a style: a plain
        // legacy cell still records a vertical alignment, exactly like OOXML.
        let styled = weight.is_some()
            || style.is_some()
            || decoration.is_some()
            || colour.is_some()
            || background.is_some()
            || text_align.is_some()
            || border.is_some()
            || custom_size
            || custom_family;
        if !styled {
            return None;
        }
        Some(CellStyle {
            font_family,
            font_size: font_size.filter(|size| *size > 0),
            font_weight: weight,
            font_style: style,
            text_decoration: decoration,
            color: colour,
            background,
            text_align,
            vertical_align,
            border,
        })
    }
}

/// The BIFF8 built-in number format code for `index`, when it is a known one.
/// Shared with the `.xlsb` scanner, whose cell styles reference the same
/// built-in ids.
#[must_use]
pub(super) fn builtin_format_code(index: u16) -> Option<String> {
    match builtin_format(index) {
        Some(code) if !code.eq_ignore_ascii_case("general") => Some(code.to_string()),
        _ => None,
    }
}

/// The BIFF8 built-in number formats (indices 0-49). Codes match the OOXML
/// table used by the `.xlsx` importer so a workbook renders the same way after
/// conversion.
fn builtin_format(index: u16) -> Option<&'static str> {
    let code = match index {
        0 => "General",
        1 => "0",
        2 => "0.00",
        3 => "#,##0",
        4 => "#,##0.00",
        5 => "$#,##0_);($#,##0)",
        6 => "$#,##0_);[Red]($#,##0)",
        7 => "$#,##0.00_);($#,##0.00)",
        8 => "$#,##0.00_);[Red]($#,##0.00)",
        9 => "0%",
        10 => "0.00%",
        11 => "0.00E+00",
        12 => "# ?/?",
        13 => "# ??/??",
        14 => "m/d/yyyy",
        15 => "d-mmm-yy",
        16 => "d-mmm",
        17 => "mmm-yy",
        18 => "h:mm AM/PM",
        19 => "h:mm:ss AM/PM",
        20 => "h:mm",
        21 => "h:mm:ss",
        22 => "m/d/yyyy h:mm",
        37 => "#,##0_);(#,##0)",
        38 => "#,##0_);[Red](#,##0)",
        39 => "#,##0.00_);(#,##0.00)",
        40 => "#,##0.00_);[Red](#,##0.00)",
        45 => "mm:ss",
        46 => "[h]:mm:ss",
        47 => "mm:ss.0",
        48 => "##0.0E+0",
        49 => "@",
        _ => return None,
    };
    Some(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> StyleTable {
        let mut table = StyleTable::default();
        table.push_font(Font {
            height_twips: 200,
            name: "Arial".to_string(),
            colour: AUTOMATIC_COLOUR,
            ..Font::default()
        });
        table
    }

    #[test]
    fn the_standard_palette_resolves_named_colours() {
        let table = table();
        assert_eq!(table.rgb(10).as_deref(), Some("#FF0000"), "10 is red");
        assert_eq!(table.rgb(13).as_deref(), Some("#FFFF00"), "13 is yellow");
        assert_eq!(table.rgb(0).as_deref(), Some("#000000"), "EGA black");
        assert_eq!(table.rgb(AUTOMATIC_COLOUR), None, "automatic has no rgb");
        assert_eq!(table.rgb(0x40), None, "system colours have no rgb");
    }

    #[test]
    fn a_user_palette_overrides_the_standard_one() {
        let mut table = table();
        table.set_palette(vec![0x12_3456]);
        assert_eq!(table.rgb(8).as_deref(), Some("#123456"));
        assert_eq!(
            table.rgb(9).as_deref(),
            Some("#FFFFFF"),
            "rest stays standard"
        );
    }

    #[test]
    fn font_index_four_is_skipped_like_excel_does() {
        let mut table = StyleTable::default();
        for index in 0..6 {
            table.push_font(Font {
                name: format!("font{index}"),
                ..Font::default()
            });
        }
        assert_eq!(
            table.font(0).map(|f| f.name.clone()).as_deref(),
            Some("font0")
        );
        assert_eq!(
            table.font(3).map(|f| f.name.clone()).as_deref(),
            Some("font3")
        );
        assert!(table.font(4).is_none(), "index 4 is intentionally empty");
        assert_eq!(
            table.font(5).map(|f| f.name.clone()).as_deref(),
            Some("font4")
        );
    }

    #[test]
    fn a_plain_xf_produces_no_style() {
        let mut table = table();
        table.push_xf(Xf::default());
        assert!(
            table.cell_style(0).is_none(),
            "the workbook default is not a style"
        );
        assert_eq!(table.format_code(0), None, "General carries no format");
    }

    #[test]
    fn a_bold_filled_xf_maps_every_attribute() {
        let mut table = table();
        table.push_font(Font {
            height_twips: 240,
            bold: true,
            italic: true,
            underline: true,
            colour: 10,
            name: "Arial".to_string(),
            ..Font::default()
        });
        // font 1 is the bold one (index 4 is skipped only past four fonts).
        table.push_xf(Xf {
            font: 1,
            format: 4,
            // horizontal centre (2), vertical centre (1)
            alignment: 0x12,
            // solid fill (1), yellow foreground (13)
            pattern: 13 << 0 | 64 << 7,
            borders: 0,
        });
        let style = table.cell_style(0).unwrap_or_default();
        assert_eq!(style.font_weight.as_deref(), Some("bold"));
        assert_eq!(style.font_style.as_deref(), Some("italic"));
        assert_eq!(style.text_decoration.as_deref(), Some("underline"));
        assert_eq!(style.color.as_deref(), Some("#FF0000"));
        assert_eq!(style.background.as_deref(), Some("#FFFF00"));
        assert_eq!(style.text_align.as_deref(), Some("center"));
        assert_eq!(style.vertical_align.as_deref(), Some("middle"));
        assert_eq!(style.font_size, Some(12));
        assert_eq!(table.format_code(0).as_deref(), Some("#,##0.00"));
    }

    #[test]
    fn a_missing_style_reference_degrades_to_none() {
        let table = table();
        assert!(
            table.cell_style(999).is_none(),
            "an out-of-range XF is ignored"
        );
        assert_eq!(table.format_code(999), None, "no format for a missing XF");
    }
}
