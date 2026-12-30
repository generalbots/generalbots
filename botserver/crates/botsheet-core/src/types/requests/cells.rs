//! Cell-level requests: updates, formatting, export, sharing and validation.

use serde::{Deserialize, Serialize};

use super::super::core::*;
use crate::dependency_graph::{RecalcOutcome, WorkbookRecalcOutcome};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CellUpdateRequest {
    pub sheet_id: String,
    /// Zero-based worksheet index. Omitted by older single-sheet clients, so it
    /// defaults to the first worksheet like `FormatRequest` and
    /// `BatchCellsRequest`.
    #[serde(default)]
    pub worksheet_index: usize,
    pub row: u32,
    pub col: u32,
    pub value: String,
    /// Raw formula text when the input starts with `=` (#4139). An older client
    /// omits this field; the handler still recognizes the `=` prefix in `value`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub formula: Option<String>,
    /// Quote-prefixed input (`'=A1+B1`): `value` is the literal text without
    /// the apostrophe and must never be evaluated as a formula (#4139).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<bool>,
    /// Version cursor: the last op `seq` this client applied (#3208). A write
    /// based on a version older than the cell's committed one is rejected as
    /// stale instead of overwriting silently.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FormatRequest {
    #[serde(alias = "id")]
    pub sheet_id: String,
    #[serde(default)]
    pub worksheet_index: usize,
    #[serde(default)]
    pub start_row: u32,
    #[serde(default)]
    pub start_col: u32,
    #[serde(default)]
    pub end_row: u32,
    #[serde(default)]
    pub end_col: u32,
    #[serde(default)]
    pub style: CellStyle,
    /// Toolbar shorthand: "A1:A100"; overrides the explicit bounds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range: Option<String>,
    /// Custom number format ("0.00", "R$ #,##0.00"); written to CellData.format.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportRequest {
    pub id: String,
    pub format: String,
    /// Print preview only: orientation/scale selected in the dialog. They are
    /// ignored by the data exporters and default to portrait / 100% in PDF.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orientation: Option<String>,
    /// Dialog percentage (`10` = 10%, `200` = 200%); the print handler converts
    /// it once to the PDF writer's fraction. A value below `1.0` is accepted as
    /// the legacy writer factor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShareRequest {
    // The sheet modal posts the workbook as `id`; the API calls it sheet_id.
    #[serde(alias = "id")]
    pub sheet_id: String,
    pub email: String,
    pub permission: String,
    /// Explicit grant key (user id). When absent the grant is keyed by email.
    #[serde(default)]
    pub user_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FormulaResult {
    pub value: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FormulaRequest {
    pub sheet_id: String,
    pub worksheet_index: usize,
    pub formula: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MergeCellsRequest {
    pub sheet_id: String,
    pub worksheet_index: usize,
    pub start_row: u32,
    pub start_col: u32,
    pub end_row: u32,
    pub end_col: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FreezePanesRequest {
    pub sheet_id: String,
    pub worksheet_index: usize,
    pub frozen_rows: u32,
    pub frozen_cols: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidateCellRequest {
    pub sheet_id: String,
    pub worksheet_index: usize,
    pub row: u32,
    pub col: u32,
    pub value: String,
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidationResult {
    pub valid: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_message: Option<String>,
    /// `accepted`, `rejected` or `unresolved` when produced by the shared
    /// evaluator; omitted by legacy callers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    /// Stable machine reason for a rejection or unresolved rule.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// True when a missing dependency prevented evaluation (never a pass).
    #[serde(default, skip_serializing_if = "is_false")]
    pub unresolved: bool,
    /// True when the violated rule is advisory and does not block writes.
    #[serde(default, skip_serializing_if = "is_false")]
    pub advisory: bool,
}

/// Why a recalculation pass left a cell at its previous value (#3202).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkippedReason {
    /// The configured per-edit cap was reached before this formula.
    Cap,
    /// The cell participates in a reference cycle and is never evaluated.
    Cycle,
}

/// One cell the pass did not recalculate, addressed the way worksheet data is
/// keyed (`"row,col"`) plus its numeric coordinates for the grid.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkippedCell {
    pub key: String,
    pub row: u32,
    pub col: u32,
    /// Worksheet the cell lives on when it is not the edited one (#3203);
    /// absent means the edited worksheet, the pre-existing wire shape.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheet: Option<String>,
    pub reason: SkippedReason,
}

/// Recalculation summary attached to a cell-update response so the editor can
/// tell the user exactly which cells were not recalculated.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecalcReport {
    /// Formula cells evaluated in this pass.
    pub evaluated: usize,
    /// True when the configured cap stopped the pass.
    pub hit_cap: bool,
    /// Cells kept at their previous value, with the reason.
    pub skipped: Vec<SkippedCell>,
}

impl RecalcReport {
    /// Converts a core pass outcome into the wire shape. The skipped lists are
    /// already coordinate-ordered by the recalculation itself.
    pub fn from_outcome(outcome: &RecalcOutcome) -> Self {
        let mut skipped: Vec<SkippedCell> = Vec::with_capacity(outcome.skipped_total());
        for &(row, col) in &outcome.skipped_by_cap {
            skipped.push(SkippedCell {
                key: format!("{row},{col}"),
                row,
                col,
                sheet: None,
                reason: SkippedReason::Cap,
            });
        }
        for &(row, col) in &outcome.skipped_cycles {
            skipped.push(SkippedCell {
                key: format!("{row},{col}"),
                row,
                col,
                sheet: None,
                reason: SkippedReason::Cycle,
            });
        }
        Self {
            evaluated: outcome.evaluated,
            hit_cap: outcome.hit_cap,
            skipped,
        }
    }

    /// Converts a workbook-wide pass into the wire shape (#3203). Cells on a
    /// worksheet other than `edited_sheet` carry that worksheet's display name
    /// so the editor can address them; the edited sheet keeps the historical
    /// shape (no `sheet`).
    pub fn from_workbook_outcome(
        outcome: &WorkbookRecalcOutcome,
        worksheets: &[Worksheet],
        edited_sheet: &str,
    ) -> Self {
        let mut skipped: Vec<SkippedCell> = Vec::with_capacity(outcome.skipped_total());
        for (sheet, row, col) in &outcome.skipped_by_cap {
            skipped.push(SkippedCell {
                key: format!("{row},{col}"),
                row: *row,
                col: *col,
                sheet: foreign_sheet(sheet, worksheets, edited_sheet),
                reason: SkippedReason::Cap,
            });
        }
        for (sheet, row, col) in &outcome.skipped_cycles {
            skipped.push(SkippedCell {
                key: format!("{row},{col}"),
                row: *row,
                col: *col,
                sheet: foreign_sheet(sheet, worksheets, edited_sheet),
                reason: SkippedReason::Cycle,
            });
        }
        Self {
            evaluated: outcome.evaluated,
            hit_cap: outcome.hit_cap,
            skipped,
        }
    }
}

/// Worksheet name to report for a skipped cell, or `None` when it is the
/// edited worksheet (whose name the client already knows).
///
/// The graph keys worksheets by their lowercased name, so the name is mapped
/// back to the worksheet's own spelling before it reaches the client.
fn foreign_sheet(sheet: &str, worksheets: &[Worksheet], edited_sheet: &str) -> Option<String> {
    let name = match worksheets
        .iter()
        .find(|worksheet| worksheet.name.eq_ignore_ascii_case(sheet))
    {
        Some(worksheet) => worksheet.name.clone(),
        None => sheet.to_string(),
    };
    if name.eq_ignore_ascii_case(edited_sheet) {
        None
    } else {
        Some(name)
    }
}

/// Response of a cell update: the historical save envelope plus the
/// recalculation report (#3202).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CellUpdateResponse {
    pub id: String,
    pub success: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// Always present: an empty `skipped` list means the pass was complete.
    pub recalc: RecalcReport,
    /// Sheet version the accepted write took (#3208). The writer advances its
    /// cursor to it; peers receive the same seq over the collaboration socket.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seq: Option<u64>,
}

impl CellUpdateResponse {
    /// Builds the response for a committed edit. The edit itself succeeded even
    /// when `recalc.skipped` is non-empty: those cells keep their old value.
    pub fn new(id: String, message: Option<String>, outcome: &RecalcOutcome) -> Self {
        Self {
            id,
            success: true,
            message,
            recalc: RecalcReport::from_outcome(outcome),
            seq: None,
        }
    }

    /// Response for an edit whose cascade spanned the workbook (#3203).
    pub fn new_workbook(
        id: String,
        message: Option<String>,
        worksheets: &[Worksheet],
        edited_sheet: &str,
        outcome: &WorkbookRecalcOutcome,
    ) -> Self {
        Self {
            id,
            success: true,
            message,
            recalc: RecalcReport::from_workbook_outcome(outcome, worksheets, edited_sheet),
            seq: None,
        }
    }

    /// Attaches the version the write took, so the client can move its cursor
    /// forward without a second round-trip (#3208).
    pub fn with_seq(mut self, seq: u64) -> Self {
        self.seq = Some(seq);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dependency_graph::RecalcOutcome;

    fn outcome_with_skips() -> RecalcOutcome {
        RecalcOutcome {
            evaluated: 4,
            skipped_by_cap: vec![(4, 0), (5, 0)],
            skipped_cycles: vec![(6, 1)],
            hit_cap: true,
        }
    }

    #[test]
    fn report_lists_every_skipped_cell_with_its_reason() {
        let report = RecalcReport::from_outcome(&outcome_with_skips());
        assert_eq!(report.evaluated, 4);
        assert!(report.hit_cap);
        assert_eq!(report.skipped.len(), 3);
        assert_eq!(
            report.skipped[0],
            SkippedCell {
                key: "4,0".to_string(),
                row: 4,
                col: 0,
                sheet: None,
                reason: SkippedReason::Cap,
            }
        );
        assert_eq!(report.skipped[1].key, "5,0");
        assert_eq!(report.skipped[2].reason, SkippedReason::Cycle);
        assert_eq!(report.skipped[2].key, "6,1");
    }

    #[test]
    fn complete_pass_reports_an_empty_skipped_list() {
        let report = RecalcReport::from_outcome(&RecalcOutcome {
            evaluated: 7,
            ..RecalcOutcome::default()
        });
        assert_eq!(report.evaluated, 7);
        assert!(!report.hit_cap);
        assert!(report.skipped.is_empty());
    }

    #[test]
    fn cell_update_response_carries_the_skipped_list() {
        let response = CellUpdateResponse::new(
            "sheet-1".to_string(),
            Some("Cell updated".to_string()),
            &outcome_with_skips(),
        );
        let json = match serde_json::to_value(&response) {
            Ok(value) => value,
            Err(e) => {
                log::warn!("cell update response serialization failed: {e}");
                serde_json::Value::Null
            }
        };
        assert_eq!(json["id"], "sheet-1");
        assert_eq!(json["success"], true);
        assert_eq!(json["recalc"]["evaluated"], 4);
        assert_eq!(json["recalc"]["hit_cap"], true);
        assert_eq!(json["recalc"]["skipped"][0]["key"], "4,0");
        assert_eq!(json["recalc"]["skipped"][0]["reason"], "cap");
        assert_eq!(json["recalc"]["skipped"][2]["reason"], "cycle");
        // Same-sheet skips keep the historical shape: no `sheet` field.
        assert!(json["recalc"]["skipped"][0].get("sheet").is_none());
    }

    #[test]
    fn workbook_report_names_the_foreign_worksheet() {
        let outcome = WorkbookRecalcOutcome {
            evaluated: 2,
            skipped_by_cap: vec![("Sheet1".to_string(), 3, 0)],
            skipped_cycles: vec![("Sheet2".to_string(), 1, 1)],
            hit_cap: true,
        };
        let response = CellUpdateResponse::new_workbook(
            "sheet-1".to_string(),
            None,
            &[
                Worksheet {
                    name: "Sheet1".to_string(),
                    ..Default::default()
                },
                Worksheet {
                    name: "Sheet2".to_string(),
                    ..Default::default()
                },
            ],
            "Sheet1",
            &outcome,
        );
        assert_eq!(response.recalc.skipped.len(), 2);
        // A cell on the edited worksheet is addressed without repeating the name.
        assert_eq!(response.recalc.skipped[0].sheet, None);
        assert_eq!(response.recalc.skipped[0].reason, SkippedReason::Cap);
        // A cell on another worksheet carries the name the client must target.
        assert_eq!(response.recalc.skipped[1].sheet, Some("Sheet2".to_string()));
        assert_eq!(response.recalc.skipped[1].reason, SkippedReason::Cycle);
        assert_eq!(response.recalc.evaluated, 2);
        assert!(response.recalc.hit_cap);
    }
}
