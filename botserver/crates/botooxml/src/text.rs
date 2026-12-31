//! Deterministic pinned text shaping, grapheme segmentation and font metrics.
//!
//! The repository historically used a fixed per-character width approximation
//! and WinAnsi fallback. This module makes that approximation explicit and
//! testable: pinned built-in metrics, grapheme-safe clusters, script/direction
//! resolution, ligatures, bidi run metadata, a glyph-to-text cluster map,
//! cursor stops, selection ranges and line-break opportunities.
//!
//! This crate has no direct dependency on shape crates (`rustybuzz`,
//! `ttf-parser`, `unicode-bidi`, `unicode-linebreak`, `unicode-segmentation`):
//! `rustybuzz`, `ttf-parser` and `unicode-linebreak` are absent from the lock,
//! while `unicode-bidi` and `unicode-segmentation` appear only transitively
//! for other workspace crates. Contextual Arabic forms and full UAX #29/#14
//! rules are therefore approximated with explicit [`ShapingWarning`]
//! diagnostics rather than silently claimed as exact; see
//! `R02_FONT_EVALUATION.md`. Missing fonts fall back with a warning and
//! unknown glyphs keep a positive replacement advance instead of clipping.

use std::collections::BTreeMap;
use std::fmt;

#[path = "text_shape.rs"]
mod shape;

#[path = "text_graphemes.rs"]
mod graphemes;

#[path = "text_bidi.rs"]
mod bidi;

pub use graphemes::{
    base_direction, direction_of_script, grapheme_clusters, line_break_opportunities,
    script_of_char, script_of_text,
};
pub(crate) use graphemes::{
    char_direction, cluster_is_emoji_presentation, is_arabic, is_bidi_control, is_cjk,
    is_combining, is_decimal_digit, is_emoji, is_emoji_base, is_emoji_extend, is_hebrew,
    is_latin_extended, is_mirrorable_bracket, is_number_joiner, is_regional_indicator,
    is_variation_selector,
};

pub const PINNED_FONT_METRICS_VERSION: &str = "gb-pinned-metrics-1";
pub const MAX_TEXT_BYTES: usize = 1 << 20;
pub const MAX_FONT_SIZE_CSS_PX: f64 = 4_096.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextDirection {
    Ltr,
    Rtl,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Script {
    Latin,
    Arabic,
    Hebrew,
    Cjk,
    Emoji,
    Common,
}

impl fmt::Display for Script {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Script::Latin => "latin",
            Script::Arabic => "arabic",
            Script::Hebrew => "hebrew",
            Script::Cjk => "cjk",
            Script::Emoji => "emoji",
            Script::Common => "common",
        };
        f.write_str(name)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ShapingWarning {
    MissingFont {
        requested: String,
        used: String,
    },
    UnsupportedShaping {
        script: Script,
        approximation: &'static str,
    },
    UnknownGlyph {
        cluster_byte_offset: usize,
        replacement_advance_css_px: f64,
    },
    DirectionalApproximation {
        mixed_rtl_numbers: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShapingError {
    InvalidSize,
    TooLarge,
    InvalidRange,
}

impl fmt::Display for ShapingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ShapingError::InvalidSize => write!(f, "font size must be finite and positive"),
            ShapingError::TooLarge => write!(f, "text exceeds the shaped text byte limit"),
            ShapingError::InvalidRange => write!(f, "selection range is outside the text"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Grapheme {
    pub start_byte: usize,
    pub end_byte: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FontMetrics {
    pub metrics_version: &'static str,
    pub family: String,
    pub ascent_css_px: f64,
    pub descent_css_px: f64,
    pub line_height_css_px: f64,
    pub space_advance_css_px: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FontFace {
    pub family: String,
    pub ascent_em: f64,
    pub descent_em: f64,
    pub line_gap_em: f64,
}

impl FontFace {
    pub fn pinned(family: &str) -> Self {
        Self {
            family: family.to_string(),
            ascent_em: 0.905,
            descent_em: 0.212,
            line_gap_em: 0.083,
        }
    }

    pub fn metrics(&self, size_css_px: f64, bold: bool) -> Result<FontMetrics, ShapingError> {
        validate_size(size_css_px)?;
        let space_em = self.advance_em(' ', bold, false);
        Ok(FontMetrics {
            metrics_version: PINNED_FONT_METRICS_VERSION,
            family: self.family.clone(),
            ascent_css_px: self.ascent_em * size_css_px,
            descent_css_px: self.descent_em * size_css_px,
            line_height_css_px: (self.ascent_em + self.descent_em + self.line_gap_em) * size_css_px,
            space_advance_css_px: space_em * size_css_px,
        })
    }

    /// Pinned advance width in em. Values are deterministic across native and
    /// WASM builds; they are approximations, not font table dumps.
    pub fn advance_em(&self, ch: char, bold: bool, italic: bool) -> f64 {
        if is_combining(ch) || is_variation_selector(ch) || is_emoji_extend(ch) || ch == '\u{200D}' {
            return 0.0;
        }
        let mut width = if ch.is_ascii() {
            match ch {
                ' ' => 0.278,
                'i' | 'l' | 'I' | '1' | '!' | '|' | '.' | ',' | ':' | ';' | '\'' => 0.278,
                'm' | 'w' | 'M' | 'W' => 0.833,
                'f' | 't' | 'r' | 'j' => 0.333,
                '0'..='9' => 0.556,
                'A'..='Z' => 0.667,
                'a'..='z' => 0.5,
                _ => 0.389,
            }
        } else if is_cjk(ch) {
            1.0
        } else if is_emoji(ch) || is_regional_indicator(ch) {
            1.0
        } else if is_arabic(ch) {
            if is_decimal_digit(ch) {
                0.556
            } else {
                0.55
            }
        } else if is_hebrew(ch) {
            0.55
        } else if is_latin_extended(ch) {
            0.52
        } else {
            0.5
        };
        if bold {
            width += 0.03;
        }
        if italic && !ch.is_whitespace() {
            width *= 1.01;
        }
        width
    }
}

pub struct FontRegistry {
    faces: BTreeMap<String, FontFace>,
    fallback: FontFace,
}

pub struct ResolvedFont<'a> {
    pub face: &'a FontFace,
    pub warning: Option<ShapingWarning>,
}

impl FontRegistry {
    pub fn pinned_defaults() -> Self {
        let mut faces = BTreeMap::new();
        for family in [
            "Helvetica",
            "Arial",
            "Liberation Sans",
            "DejaVu Sans",
            "Noto Sans",
            "Calibri",
            "Times New Roman",
            "Courier New",
        ] {
            faces.insert(family.to_ascii_lowercase(), FontFace::pinned(family));
        }
        let fallback = FontFace::pinned("Helvetica");
        Self { faces, fallback }
    }

    pub fn resolve(&self, family: &str) -> ResolvedFont<'_> {
        let key = family.trim().to_ascii_lowercase();
        match self.faces.get(&key) {
            Some(face) => ResolvedFont { face, warning: None },
            None => ResolvedFont {
                face: &self.fallback,
                warning: Some(ShapingWarning::MissingFont {
                    requested: family.to_string(),
                    used: self.fallback.family.clone(),
                }),
            },
        }
    }

    pub fn register(&mut self, face: FontFace) {
        self.faces.insert(face.family.to_ascii_lowercase(), face);
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TextStyle {
    pub font_family: String,
    pub font_size_css_px: f64,
    pub bold: bool,
    pub italic: bool,
}

impl TextStyle {
    pub fn new(font_family: &str, font_size_css_px: f64) -> Self {
        Self {
            font_family: font_family.to_string(),
            font_size_css_px,
            bold: false,
            italic: false,
        }
    }
}

pub fn validate_size(size: f64) -> Result<(), ShapingError> {
    if !size.is_finite() || size <= 0.0 || size > MAX_FONT_SIZE_CSS_PX {
        return Err(ShapingError::InvalidSize);
    }
    Ok(())
}

fn ligature_for(text: &str, byte_offset: usize) -> Option<(u32, usize)> {
    let rest = text.get(byte_offset..)?;
    if rest.starts_with("ffi") {
        Some((0xFB03, 3))
    } else if rest.starts_with("ffl") {
        Some((0xFB04, 3))
    } else if rest.starts_with("fi") {
        Some((0xFB01, 2))
    } else if rest.starts_with("fl") {
        Some((0xFB02, 2))
    } else if rest.starts_with("ff") {
        Some((0xFB00, 2))
    } else {
        None
    }
}

pub use shape::{
    shape_text, ClusterMap, CursorStop, SelectionRange, ShapedGlyph, ShapedText,
};


#[cfg(test)]
#[path = "text_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "text_shape_closure_tests.rs"]
mod closure_tests;

#[cfg(test)]
#[path = "text_fixture_tests.rs"]
mod fixture_tests;

#[cfg(test)]
#[path = "text_deterministic_tests.rs"]
mod deterministic_tests;
