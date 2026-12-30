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
        } else if is_arabic(ch) || is_hebrew(ch) {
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

fn is_combining(ch: char) -> bool {
    matches!(ch as u32,
        0x0300..=0x036F | 0x0483..=0x0489 | 0x0591..=0x05BD | 0x05BF | 0x05C1..=0x05C2
        | 0x05C4..=0x05C5 | 0x05C7 | 0x0610..=0x061A | 0x064B..=0x065F | 0x0670
        | 0x06D6..=0x06DC | 0x06DF..=0x06E4 | 0x06E7..=0x06E8 | 0x06EA..=0x06ED
        | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x20D0..=0x20FF | 0xFE20..=0xFE2F
        | 0x20E3 | 0x302A..=0x302F | 0x3099..=0x309A)
}

fn is_variation_selector(ch: char) -> bool {
    matches!(ch as u32, 0xFE00..=0xFE0F | 0xE0100..=0xE01EF)
}

fn is_emoji_extend(ch: char) -> bool {
    matches!(ch as u32, 0x1F3FB..=0x1F3FF | 0xE0020..=0xE007F)
}

fn is_regional_indicator(ch: char) -> bool {
    matches!(ch as u32, 0x1F1E6..=0x1F1FF)
}

fn is_emoji(ch: char) -> bool {
    matches!(ch as u32, 0x1F000..=0x1FAFF | 0x2600..=0x27BF | 0x231A..=0x231B | 0x23E9..=0x23F3)
}

fn is_cjk(ch: char) -> bool {
    matches!(ch as u32,
        0x3040..=0x30FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xAC00..=0xD7AF
        | 0xF900..=0xFAFF | 0x20000..=0x2A6DF)
}

fn is_arabic(ch: char) -> bool {
    matches!(ch as u32,
        0x0600..=0x06FF | 0x0750..=0x077F | 0x08A0..=0x08FF | 0xFB50..=0xFDFF | 0xFE70..=0xFEFF)
}

fn is_hebrew(ch: char) -> bool {
    matches!(ch as u32, 0x0590..=0x05FF)
}

fn is_latin_extended(ch: char) -> bool {
    matches!(ch as u32, 0x00C0..=0x024F | 0x1E00..=0x1EFF)
}

fn is_latin_letter(ch: char) -> bool {
    ch.is_ascii_alphabetic() || is_latin_extended(ch)
}

pub fn script_of_char(ch: char) -> Script {
    if is_arabic(ch) {
        Script::Arabic
    } else if is_hebrew(ch) {
        Script::Hebrew
    } else if is_cjk(ch) {
        Script::Cjk
    } else if is_emoji(ch) || is_regional_indicator(ch) {
        Script::Emoji
    } else if is_latin_letter(ch) {
        Script::Latin
    } else {
        Script::Common
    }
}

pub fn script_of_text(text: &str) -> Script {
    for ch in text.chars() {
        let script = script_of_char(ch);
        if script != Script::Common {
            return script;
        }
    }
    Script::Common
}

pub fn direction_of_script(script: Script) -> TextDirection {
    match script {
        Script::Arabic | Script::Hebrew => TextDirection::Rtl,
        _ => TextDirection::Ltr,
    }
}

pub fn base_direction(text: &str) -> TextDirection {
    direction_of_script(script_of_text(text))
}

fn char_direction(ch: char, base: TextDirection) -> TextDirection {
    match script_of_char(ch) {
        Script::Arabic | Script::Hebrew => TextDirection::Rtl,
        Script::Latin | Script::Cjk | Script::Emoji => TextDirection::Ltr,
        Script::Common => {
            if ch.is_ascii_digit() {
                TextDirection::Ltr
            } else {
                base
            }
        }
    }
}

/// Splits text into user-perceived grapheme clusters, never splitting a
/// combining sequence, ZWJ emoji sequence, variation selector, skin tone or
/// regional-indicator flag pair.
pub fn grapheme_clusters(text: &str) -> Vec<Grapheme> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut clusters = Vec::new();
    let mut index = 0usize;
    while index < chars.len() {
        let (start_byte, first) = chars[index];
        let mut end_byte = start_byte + first.len_utf8();
        index += 1;
        if first == '\r' && index < chars.len() && chars[index].1 == '\n' {
            end_byte = chars[index].0 + 1;
            index += 1;
        } else if is_regional_indicator(first) && index < chars.len() && is_regional_indicator(chars[index].1) {
            end_byte = chars[index].0 + chars[index].1.len_utf8();
            index += 1;
        }
        while index < chars.len() {
            let (byte, ch) = chars[index];
            if is_combining(ch) || is_variation_selector(ch) || is_emoji_extend(ch) {
                end_byte = byte + ch.len_utf8();
                index += 1;
            } else if ch == '\u{200D}' {
                end_byte = byte + ch.len_utf8();
                index += 1;
                if index < chars.len() {
                    let (next_byte, next_ch) = chars[index];
                    end_byte = next_byte + next_ch.len_utf8();
                    index += 1;
                }
            } else {
                break;
            }
        }
        clusters.push(Grapheme {
            start_byte,
            end_byte,
        });
    }
    clusters
}

/// Line break opportunities at cluster boundaries only.
pub fn line_break_opportunities(text: &str) -> Vec<usize> {
    let clusters = grapheme_clusters(text);
    let mut breaks = Vec::new();
    for pair in clusters.windows(2) {
        let left = text.get(pair[0].start_byte..pair[0].end_byte).unwrap_or("");
        let right = text.get(pair[1].start_byte..pair[1].end_byte).unwrap_or("");
        let left_char = left.chars().next().unwrap_or(' ');
        let right_char = right.chars().next().unwrap_or(' ');
        let after_space = left_char.is_whitespace();
        let after_hyphen = left_char == '-';
        let between_cjk = is_cjk(left_char) && is_cjk(right_char);
        if after_space || after_hyphen || between_cjk {
            breaks.push(pair[1].start_byte);
        }
    }
    breaks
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
