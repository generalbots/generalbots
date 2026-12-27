use super::chart::ChartDefinition;
use super::media::SheetImage;
use super::pivot::PivotTable;
use super::print_setup::PrintSetup;
use super::rich_text::RichTextRun;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Serde helper that (de)serializes `Option<Vec<u8>>` as a base64 string.
/// A raw `Vec<u8>` serializes as a JSON number array (1 MB xlsx → ~5 MB JSON).
mod base64_opt_bytes {
    use base64::engine::general_purpose::STANDARD;
    use base64::Engine as _;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(bytes: &Option<Vec<u8>>, s: S) -> Result<S::Ok, S::Error> {
        match bytes {
            Some(b) => s.serialize_str(&STANDARD.encode(b)),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Vec<u8>>, D::Error> {
        match Option::<String>::deserialize(d)? {
            Some(s) => STANDARD
                .decode(s.as_bytes())
                .map(Some)
                .map_err(serde::de::Error::custom),
            None => Ok(None),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CellComment {
    pub id: String,
    pub author_id: String,
    pub author_name: String,
    pub content: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    #[serde(default)]
    pub replies: Vec<CommentReply>,
    #[serde(default)]
    pub resolved: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommentReply {
    pub id: String,
    pub author_id: String,
    pub author_name: String,
    pub content: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SheetProtection {
    pub protected: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub password_hash: Option<String>,
    #[serde(default)]
    pub locked_cells: Vec<String>,
    #[serde(default)]
    pub allow_select_locked: bool,
    #[serde(default)]
    pub allow_select_unlocked: bool,
    #[serde(default)]
    pub allow_format_cells: bool,
    #[serde(default)]
    pub allow_format_columns: bool,
    #[serde(default)]
    pub allow_format_rows: bool,
    #[serde(default)]
    pub allow_insert_columns: bool,
    #[serde(default)]
    pub allow_insert_rows: bool,
    #[serde(default)]
    pub allow_insert_hyperlinks: bool,
    #[serde(default)]
    pub allow_delete_columns: bool,
    #[serde(default)]
    pub allow_delete_rows: bool,
    #[serde(default)]
    pub allow_sort: bool,
    #[serde(default)]
    pub allow_filter: bool,
    #[serde(default)]
    pub allow_pivot_tables: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExternalLink {
    pub id: String,
    pub source_path: String,
    pub link_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_sheet: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_range: Option<String>,
    pub status: String,
    pub last_updated: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArrayFormula {
    pub id: String,
    pub formula: String,
    pub start_row: u32,
    pub start_col: u32,
    pub end_row: u32,
    pub end_col: u32,
    #[serde(default)]
    pub is_dynamic: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NamedRange {
    pub id: String,
    pub name: String,
    pub scope: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub worksheet_index: Option<usize>,
    pub start_row: u32,
    pub start_col: u32,
    pub end_row: u32,
    pub end_col: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comment: Option<String>,
}

// #2447 — the WS envelope lives in its own module so this file stays
// under the 450-line limit and the browser-frame deserializers are testable.
pub use super::collab_message::CollabMessage;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Collaborator {
    pub id: String,
    pub name: String,
    pub color: String,
    pub cursor_row: Option<u32>,
    pub cursor_col: Option<u32>,
    pub connected_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Spreadsheet {
    pub id: String,
    pub name: String,
    pub owner_id: String,
    pub worksheets: Vec<Worksheet>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub named_ranges: Option<Vec<NamedRange>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub external_links: Option<Vec<ExternalLink>>,
    /// Original xlsx bucket in Drive (set when loaded via load-from-drive).
    /// When present, every save also writes back as xlsx to this location.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_bucket: Option<String>,
    /// Original xlsx path in Drive.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_path: Option<String>,
    /// Original xlsx package bytes for the save-back merge (#788); base64.
    #[serde(skip_serializing_if = "Option::is_none", with = "base64_opt_bytes", default)]
    pub source_bytes: Option<Vec<u8>>,
    /// Per-user access map: user id -> permission ("view" | "edit").
    /// Owner access is implicit; legacy `default-user` sheets stay open (#789).
    #[serde(default)]
    pub acl: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
/// A structured table (#790): a named rectangular range with header row.
pub struct TableConfig {
    pub id: String,
    pub name: String,
    pub start_row: u32,
    pub start_col: u32,
    pub end_row: u32,
    pub end_col: u32,
    /// Whether the first row contains headers used for column filtering.
    #[serde(default = "default_true")]
    pub has_header_row: bool,
    /// Column header names in table order, when known from the raw package.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub columns: Option<Vec<String>>,
}

fn default_true() -> bool {
    true
}

/// A hyperlink attached to a cell (E6). External URLs round-trip through the
/// worksheet relationships; internal links are stored inline as `location=`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Hyperlink {
    /// Target URL, or the internal location when `is_internal` is true.
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tooltip: Option<String>,
    /// True for an internal reference (e.g. `Sheet2!A1`), false for a URL.
    #[serde(default)]
    pub is_internal: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Worksheet {
    pub name: String,
    pub data: HashMap<String, CellData>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub column_widths: Option<HashMap<u32, u32>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub row_heights: Option<HashMap<u32, u32>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frozen_rows: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frozen_cols: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub merged_cells: Option<Vec<MergedCell>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filters: Option<HashMap<u32, FilterConfig>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hidden_rows: Option<Vec<u32>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hidden_columns: Option<Vec<u32>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub validations: Option<HashMap<String, ValidationRule>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub conditional_formats: Option<Vec<ConditionalFormatRule>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub charts: Option<Vec<ChartConfig>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comments: Option<HashMap<String, CellComment>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub protection: Option<SheetProtection>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub array_formulas: Option<Vec<ArrayFormula>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tables: Option<Vec<TableConfig>>,
    /// Sheet visibility from `<sheet state="...">`: "hidden" or "veryHidden".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sheet_state: Option<String>,
    /// Hyperlinks keyed by `"row,col"` (0-based, matching `data`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hyperlinks: Option<HashMap<String, Hyperlink>>,
    /// Page setup, margins and header/footer (E11).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub print_setup: Option<PrintSetup>,
    /// AutoFilter range in A1 notation, e.g. "A1:D10" (E6).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub autofilter: Option<String>,
    /// Manual page breaks: 1-based row indices (E11).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub row_page_breaks: Option<Vec<u32>>,
    /// Manual page breaks: 1-based column indices (E11).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub column_page_breaks: Option<Vec<u32>>,
    /// Images anchored to the sheet, 0-based row/col (E6).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub images: Option<Vec<SheetImage>>,
    /// Print areas as A1 ranges, e.g. "A1:D10" (E11).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub print_areas: Option<Vec<String>>,
    /// Rich-text runs keyed by `"row,col"` (0-based), run-formatted cells only (E6).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rich_text: Option<HashMap<String, Vec<RichTextRun>>>,
    /// Pivot tables anchored to this sheet (#3192). Definitions are parsed
    /// into the model; the package parts stay in `source_bytes` so the
    /// Preserve save path writes them back byte-identical.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pivots: Option<Vec<PivotTable>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CellData {
    /// Raw display value as rendered in the grid.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    /// Typed value produced by the formula engine (#781). When present it is
    /// the source of truth for arithmetic and format rendering; `value` is the
    /// display string derived from it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub typed: Option<crate::engine::value::CellValue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub formula: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style: Option<CellStyle>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub locked: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub has_comment: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub array_formula_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CellStyle {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_size: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_weight: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_style: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_decoration: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_align: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vertical_align: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub border: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MergedCell {
    pub start_row: u32,
    pub start_col: u32,
    pub end_row: u32,
    pub end_col: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FilterConfig {
    pub filter_type: String,
    pub values: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub condition: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value1: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value2: Option<String>,
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidationRule {
    pub validation_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub operator: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value1: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value2: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allowed_values: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub list_source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub list_expression: Option<String>,
    #[serde(default)]
    pub allow_blank: bool,
    /// Advisory (warning-only) rule: reports violations without blocking writes.
    #[serde(default, skip_serializing_if = "is_false")]
    pub advisory: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConditionalFormatRule {
    pub id: String,
    pub start_row: u32,
    pub start_col: u32,
    pub end_row: u32,
    pub end_col: u32,
    pub rule_type: String,
    pub condition: String,
    pub style: CellStyle,
    pub priority: u32,
    #[serde(default)]
    pub stop_if_true: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChartConfig {
    pub id: String,
    pub chart_type: String,
    pub title: String,
    pub data_range: String,
    pub label_range: String,
    pub position: ChartPosition,
    pub options: ChartOptions,
    pub datasets: Vec<ChartDataset>,
    pub labels: Vec<String>,
    /// Full chart definition (part, anchor, raw type, series, categories,
    /// title) retained in the model, so a later read never re-parses the
    /// package (#3193). Absent for charts created from the UI.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub definition: Option<ChartDefinition>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChartPosition {
    pub row: u32,
    pub col: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ChartOptions {
    pub show_legend: bool,
    pub show_grid: bool,
    pub stacked: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub legend_position: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub x_axis_title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub y_axis_title: Option<String>,
    /// Client-side chart configuration not modelled as OOXML fields yet
    /// (advanced picker palette, bounds, analysis overlays and series
    /// presentation). Kept when the workbook JSON round-trips so a reopened
    /// chart keeps its saved configuration.
    #[serde(flatten)]
    pub extra: std::collections::BTreeMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChartDataset {
    pub label: String,
    pub data: Vec<f64>,
    pub color: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background_color: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpreadsheetMetadata {
    pub id: String,
    pub name: String,
    pub owner_id: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub worksheet_count: usize,
    /// Per-user access map copied from the workbook so the lightweight
    /// listing sidecar can enforce read access without loading cell data.
    #[serde(default)]
    pub acl: HashMap<String, String>,
}
