use super::codec::hex_encode;
use super::{BridgeError, BridgeOutcome};
use crate::text::{
    shape_text, FontRegistry, Script, ShapedText, ShapingError, ShapingWarning, TextDirection,
    TextStyle,
};

pub const MAX_SHAPE_FONT_FAMILY_BYTES: usize = 128;
pub const MAX_SHAPE_ENTRIES: usize = 4096;
pub const MAX_SHAPE_REPORT_BYTES: usize = 256 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShapeGlyphMap {
    pub glyph_index: u32,
    pub cluster_start_byte: usize,
    pub cluster_end_byte: usize,
    pub x_milli_css_px: i64,
    pub advance_milli_css_px: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShapeCursorStop {
    pub byte_offset: usize,
    pub x_milli_css_px: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShapeSelection {
    pub start_byte: usize,
    pub end_byte: usize,
    pub x_milli_css_px: i64,
    pub width_milli_css_px: i64,
    pub is_rtl: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShapeReport {
    pub metrics_version: String,
    pub font_family: String,
    pub direction: String,
    pub script: String,
    pub glyph_count: usize,
    pub cluster_count: usize,
    pub advance_milli_css_px: i64,
    pub glyph_map: Vec<ShapeGlyphMap>,
    pub cursor_stops: Vec<ShapeCursorStop>,
    pub selection: Option<ShapeSelection>,
    pub break_opportunities: Vec<usize>,
    pub warnings: Vec<String>,
}

fn milli(value: f64) -> i64 {
    (value * 1000.0).round() as i64
}

fn direction_name(direction: TextDirection) -> &'static str {
    match direction {
        TextDirection::Ltr => "ltr",
        TextDirection::Rtl => "rtl",
    }
}

fn script_name(script: Script) -> &'static str {
    match script {
        Script::Latin => "latin",
        Script::Arabic => "arabic",
        Script::Hebrew => "hebrew",
        Script::Cjk => "cjk",
        Script::Emoji => "emoji",
        Script::Common => "common",
    }
}

fn warning_token(warning: &ShapingWarning) -> String {
    match warning {
        ShapingWarning::MissingFont { requested, used } => format!(
            "missing-font:{}:{}",
            hex_encode(requested.as_bytes()),
            hex_encode(used.as_bytes())
        ),
        ShapingWarning::UnsupportedShaping { script, approximation } => format!(
            "unsupported-shaping:{}:{}",
            script_name(*script),
            hex_encode(approximation.as_bytes())
        ),
        ShapingWarning::UnknownGlyph {
            cluster_byte_offset,
            replacement_advance_css_px,
        } => format!(
            "unknown-glyph:{}:{}",
            cluster_byte_offset,
            milli(*replacement_advance_css_px)
        ),
        ShapingWarning::DirectionalApproximation { mixed_rtl_numbers } => {
            format!("directional-approximation:{mixed_rtl_numbers}")
        }
    }
}

impl ShapeReport {
    fn from_shaped(
        shaped: &ShapedText,
        selection: Option<(usize, usize)>,
    ) -> Result<Self, BridgeError> {
        if shaped.glyphs.len() > MAX_SHAPE_ENTRIES
            || shaped.clusters.len() > MAX_SHAPE_ENTRIES
            || shaped.cursor_stops.len() > MAX_SHAPE_ENTRIES
            || shaped.break_opportunities.len() > MAX_SHAPE_ENTRIES
        {
            return Err(BridgeError::TooLarge);
        }
        let mut glyph_map = Vec::with_capacity(shaped.glyphs.len());
        for glyph in &shaped.glyphs {
            let cluster = shaped
                .cluster_for_byte(glyph.cluster_byte_offset as usize)
                .ok_or(BridgeError::InvalidShaping)?;
            glyph_map.push(ShapeGlyphMap {
                glyph_index: glyph.glyph_index,
                cluster_start_byte: cluster.start_byte,
                cluster_end_byte: cluster.end_byte,
                x_milli_css_px: milli(glyph.x_css_px),
                advance_milli_css_px: milli(glyph.advance_css_px),
            });
        }
        let cursor_stops = shaped
            .cursor_stops
            .iter()
            .map(|stop| ShapeCursorStop {
                byte_offset: stop.byte_offset,
                x_milli_css_px: milli(stop.x_css_px),
            })
            .collect();
        let selection = match selection {
            Some((start_byte, end_byte)) => {
                let range = shaped
                    .selection_range(start_byte, end_byte)
                    .map_err(|_| BridgeError::InvalidShaping)?;
                Some(ShapeSelection {
                    start_byte: range.start_byte,
                    end_byte: range.end_byte,
                    x_milli_css_px: milli(range.x_css_px),
                    width_milli_css_px: milli(range.width_css_px),
                    is_rtl: range.is_rtl,
                })
            }
            None => None,
        };
        let report = Self {
            metrics_version: shaped.metrics.metrics_version.to_string(),
            font_family: shaped.font_family.clone(),
            direction: direction_name(shaped.direction).to_string(),
            script: script_name(shaped.script).to_string(),
            glyph_count: shaped.glyphs.len(),
            cluster_count: shaped.clusters.len(),
            advance_milli_css_px: milli(shaped.advance_css_px),
            glyph_map,
            cursor_stops,
            selection,
            break_opportunities: shaped.break_opportunities.clone(),
            warnings: shaped.warnings.iter().map(warning_token).collect(),
        };
        if report.encode().len() > MAX_SHAPE_REPORT_BYTES {
            return Err(BridgeError::TooLarge);
        }
        Ok(report)
    }

    pub fn encode(&self) -> String {
        let glyphs = self
            .glyph_map
            .iter()
            .map(|glyph| {
                format!(
                    "{}:{}:{}:{}:{}",
                    glyph.glyph_index,
                    glyph.cluster_start_byte,
                    glyph.cluster_end_byte,
                    glyph.x_milli_css_px,
                    glyph.advance_milli_css_px
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        let cursors = self
            .cursor_stops
            .iter()
            .map(|stop| format!("{}:{}", stop.byte_offset, stop.x_milli_css_px))
            .collect::<Vec<_>>()
            .join(",");
        let breaks = self
            .break_opportunities
            .iter()
            .map(usize::to_string)
            .collect::<Vec<_>>()
            .join(",");
        let selection = match &self.selection {
            Some(range) => format!(
                "{}:{}:{}:{}:{}",
                range.start_byte,
                range.end_byte,
                range.x_milli_css_px,
                range.width_milli_css_px,
                range.is_rtl
            ),
            None => "none".to_string(),
        };
        format!(
            "metrics_version={};font={};direction={};script={};glyph_count={};cluster_count={};advance_milli={};glyphs={};cursor={};selection={};breaks={};warnings={}",
            self.metrics_version,
            hex_encode(self.font_family.as_bytes()),
            self.direction,
            self.script,
            self.glyph_count,
            self.cluster_count,
            self.advance_milli_css_px,
            glyphs,
            cursors,
            selection,
            breaks,
            self.warnings.join(",")
        )
    }
}

pub fn build_report(
    text: &str,
    font_family: &str,
    font_size_milli_css_px: u32,
    bold: bool,
    italic: bool,
    selection: Option<(usize, usize)>,
) -> Result<ShapeReport, BridgeError> {
    if font_family.len() > MAX_SHAPE_FONT_FAMILY_BYTES {
        return Err(BridgeError::TooLarge);
    }
    let style = TextStyle {
        font_family: font_family.to_string(),
        font_size_css_px: f64::from(font_size_milli_css_px) / 1000.0,
        bold,
        italic,
    };
    let registry = FontRegistry::pinned_defaults();
    let shaped = shape_text(text, &style, &registry).map_err(|error| match error {
        ShapingError::TooLarge => BridgeError::TooLarge,
        ShapingError::InvalidSize | ShapingError::InvalidRange => BridgeError::InvalidShaping,
    })?;
    ShapeReport::from_shaped(&shaped, selection)
}

pub fn render_report(text: &str) -> Result<ShapeReport, BridgeError> {
    build_report(text, "Helvetica", 12_000, false, false, None)
}

fn check_budget(text_len: usize, budget: usize) -> Result<(), BridgeError> {
    let estimate = text_len.saturating_add(4096);
    if estimate > budget {
        return Err(BridgeError::MemoryLimit { requested: estimate, budget });
    }
    Ok(())
}

pub fn render_for_budget(text: &str, budget: usize) -> Result<ShapeReport, BridgeError> {
    check_budget(text.len(), budget)?;
    render_report(text)
}

pub fn query_for_budget(
    text: &str,
    budget: usize,
    font_family: &str,
    font_size_milli_css_px: u32,
    bold: bool,
    italic: bool,
    selection: Option<(usize, usize)>,
) -> Result<ShapeReport, BridgeError> {
    check_budget(text.len(), budget)?;
    let report = build_report(text, font_family, font_size_milli_css_px, bold, italic, selection)?;
    let response_estimate = text
        .len()
        .saturating_mul(2)
        .saturating_add(report.encode().len())
        .saturating_add(512);
    let limit = budget.min(super::MAX_BRIDGE_MESSAGE_BYTES.saturating_mul(2));
    if response_estimate > limit {
        return Err(BridgeError::MemoryLimit { requested: response_estimate, budget: limit });
    }
    Ok(report)
}

pub fn shape_outcome(report: &ShapeReport) -> BridgeOutcome {
    BridgeOutcome::Shaped {
        glyph_count: report.glyph_count,
        warning_count: report.warnings.len(),
    }
}
