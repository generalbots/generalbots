//! Print/report request for the server-side PDF printer (#3200).
//!
//! The print-and-report workspace used to keep print areas and page setup in
//! localStorage and render a DOM approximation. The request carries the same
//! dialog state to the server, which is the only place that owns the layout
//! engine and the workbook bytes.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PrintReportRequest {
    /// Workbook id; `current` resolves to the user's latest saved workbook.
    pub id: String,
    /// Worksheet index; defaults to the first sheet.
    #[serde(default)]
    pub worksheet: Option<usize>,
    /// Print area in A1 notation (`A1:H60`, or `Sheet1!A1:H60`).
    pub range: String,
    /// `portrait` (default) or `landscape`; falls back to the sheet's page setup.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orientation: Option<String>,
    /// `A4` (default), `A3`, `Letter` or `Legal`; falls back to the page setup.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paper: Option<String>,
    /// `fit` (default) scales the columns onto `fit_to_width` page-widths,
    /// `percent` uses `percent` verbatim.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale_mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fit_to_width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub percent: Option<u32>,
    /// Title rows repeated on every page, 1-based (`1:3`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repeat_rows: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gridlines: Option<bool>,
    /// Page numbers in the footer; defaults to `true`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_numbers: Option<bool>,
    /// Report title shown at the top of every page; defaults to the sheet name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}
