//! Server-side report printing for a worksheet range (#3200).
//!
//! The print-and-report workspace used to render a local DOM approximation and
//! never reached the server. This module produces real PDF bytes for a print
//! area with engine parity: cell text comes from the same
//! [`display_cell`](botsheet_core::engine::formats::display_cell) renderer the
//! grid uses, so a `R$ #,##0.00` cell prints exactly as it displays, merged
//! cells keep their span, stored column widths/row heights drive the geometry,
//! and title rows repeat on every page.
//!
//! Split by responsibility: `report` (public model), `report_layout` (page
//! geometry) and `report_draw` (content streams).

use botsheet_core::types::Worksheet;

use super::report_draw;

/// A rectangular print area in A1 terms, inclusive and zero-based.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReportRange {
    pub first_row: u32,
    pub last_row: u32,
    pub first_col: u32,
    pub last_col: u32,
}

/// Why a report request cannot be rendered. Both variants map onto a `422`:
/// the request is well formed but names something the workbook does not have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportError {
    /// The `range` field is not a single A1 area (`A1:H60`, `Sheet1!A1:H60`).
    InvalidRange,
    /// The requested worksheet index does not exist in the workbook.
    InvalidWorksheet,
}

impl ReportError {
    /// Stable code the client can branch on, mirroring the policy refusals.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::InvalidRange => "invalid_range",
            Self::InvalidWorksheet => "invalid_worksheet",
        }
    }

    #[must_use]
    pub fn message(self) -> &'static str {
        match self {
            Self::InvalidRange => "The print range is not a valid A1 area such as A1:H60",
            Self::InvalidWorksheet => "The workbook has no worksheet with that index",
        }
    }
}

impl ReportRange {
    /// Parses an A1 area using the workbook's own range grammar, so a range
    /// accepted by a policy or a print area is accepted here.
    pub fn parse(text: &str) -> Result<Self, ReportError> {
        let ((first_row, first_col), (last_row, last_col)) =
            botsheet_core::types::parse_policy_range(text).ok_or(ReportError::InvalidRange)?;
        Ok(Self {
            first_row,
            last_row,
            first_col,
            last_col,
        })
    }

    /// Number of cells covered by the area, used to refuse absurd print ranges.
    #[must_use]
    pub fn cell_count(self) -> u64 {
        let rows = u64::from(self.last_row.saturating_sub(self.first_row) + 1);
        let cols = u64::from(self.last_col.saturating_sub(self.first_col) + 1);
        rows.saturating_mul(cols)
    }

    /// The area in A1 notation (no sheet prefix), used in the page header.
    #[must_use]
    pub fn to_a1(self) -> String {
        format!(
            "{}{}:{}{}",
            column_letters(self.first_col),
            self.first_row + 1,
            column_letters(self.last_col),
            self.last_row + 1
        )
    }
}

/// Paper sizes the dialog offers, in points (portrait).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Paper {
    A4,
    A3,
    Letter,
    Legal,
}

impl Paper {
    #[must_use]
    pub fn size(self) -> (f32, f32) {
        match self {
            Self::A4 => (595.0, 842.0),
            Self::A3 => (842.0, 1191.0),
            Self::Letter => (612.0, 792.0),
            Self::Legal => (612.0, 1008.0),
        }
    }

    /// Maps the dialog's paper name; an unknown name falls back to A4.
    #[must_use]
    pub fn parse(name: &str) -> Self {
        match name.trim().to_ascii_lowercase().as_str() {
            "a3" => Self::A3,
            "letter" => Self::Letter,
            "legal" => Self::Legal,
            _ => Self::A4,
        }
    }
}

/// How the grid is scaled onto the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScaleMode {
    /// Shrink until `n` page-widths hold every column (`0` disables fitting).
    Fit(u32),
    /// Fixed percentage, 10–200.
    Percent(u32),
}

/// Everything the print dialog selects, resolved by the handler.
#[derive(Debug, Clone)]
pub struct ReportOptions {
    pub landscape: bool,
    pub paper: Paper,
    pub scale: ScaleMode,
    /// Zero-based inclusive rows repeated at the top of every page.
    pub repeat_rows: Option<(u32, u32)>,
    pub gridlines: bool,
    pub page_numbers: bool,
    pub title: Option<String>,
    /// Classification watermark from the workbook policy (#3198).
    pub watermark: Option<String>,
}

impl Default for ReportOptions {
    fn default() -> Self {
        Self {
            landscape: false,
            paper: Paper::A4,
            scale: ScaleMode::Fit(1),
            repeat_rows: None,
            gridlines: false,
            page_numbers: true,
            title: None,
            watermark: None,
        }
    }
}

/// Renders the range as a complete PDF document.
pub fn render_report(
    worksheet: &Worksheet,
    range: ReportRange,
    options: &ReportOptions,
) -> Result<Vec<u8>, String> {
    report_draw::render(worksheet, range, options)
}

/// Zero-based column index to spreadsheet letters (`0 -> A`, `27 -> AB`).
fn column_letters(col: u32) -> String {
    let mut name = String::new();
    let mut n = u64::from(col) + 1;
    while n > 0 {
        let rem = (n - 1) % 26;
        name.insert(0, (b'A' + rem as u8) as char);
        n = (n - 1) / 26;
    }
    name
}

#[cfg(test)]
#[path = "report_tests.rs"]
mod tests;
