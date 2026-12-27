//! Chart requests.

use serde::{Deserialize, Serialize};

use super::super::core::*;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChartRequest {
    // The chart modal posts the workbook as `id` and never sends an index.
    #[serde(alias = "id")]
    pub sheet_id: String,
    #[serde(default)]
    pub worksheet_index: usize,
    pub chart_type: String,
    pub data_range: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label_range: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position: Option<ChartPosition>,
    /// Toolbar shorthand for the anchor cell ("B5"); ignored when `position`
    /// is supplied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<String>,
    /// Advanced picker options (palette, bounds, labels, analysis).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub options: Option<ChartOptions>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub series_config: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub analysis: Option<serde_json::Value>,
}

/// #2026 — persist a chart's move/resize. The chart is an object on the grid:
/// dragging or resizing it must survive the next render/reload, so the position
/// is written back to the stored `ChartConfig`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MoveChartRequest {
    #[serde(alias = "id")]
    pub sheet_id: String,
    #[serde(default)]
    pub worksheet_index: usize,
    pub chart_id: String,
    pub position: ChartPosition,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeleteChartRequest {
    pub sheet_id: String,
    pub worksheet_index: usize,
    pub chart_id: String,
}

/// SHEET-01 step 4 — edit an existing chart in place. Double-clicking a chart
/// opens the editor; changing the type or the source range must redraw it
/// without deleting and re-adding the object (which would lose its position).
/// Every field is optional so the client can send only what changed.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateChartRequest {
    #[serde(alias = "id")]
    pub sheet_id: String,
    #[serde(default)]
    pub worksheet_index: usize,
    pub chart_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chart_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_range: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label_range: Option<String>,
    /// Advanced picker options, series presentation and analysis overlays.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub options: Option<ChartOptions>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub series_config: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub analysis: Option<serde_json::Value>,
}
