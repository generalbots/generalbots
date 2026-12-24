//! Real save, source-update and calculation status fields (#4690).
//!
//! The save reply already reports `model_saved` and the typed `write_back`
//! state. This module adds two separate machine-readable objects so a client
//! never conflates them:
//!
//! * `source_update` names the exact destination file, whether the opened
//!   source was updated in place or a sibling copy was produced, the pending
//!   retry code, and a copy action when the source refused the write;
//! * `calculation` reports formula cache coverage honestly. Saving does not
//!   recalculate, so `verified_fresh` is never claimed for an old cache.

use botsheet_core::engine::value::CellValue;
use botsheet_core::state::{SaveBackCode, SaveBackState};
use botsheet_core::types::Worksheet;
use serde_json::{json, Value};

/// Builds the `source_update` object from the typed write-back state.
pub fn source_update_json(state: &SaveBackState) -> Value {
    let destination = state.path().map(str::to_string);
    match state {
        SaveBackState::NoTarget => json!({
            "state": "no_source",
            "persisted_draft": true,
            "source_updated": false,
            "destination": Value::Null,
            "converted_sibling": Value::Null,
            "retry": Value::Null,
            "copy_action": Value::Null,
        }),
        SaveBackState::Ok { in_place, .. } => {
            let update_state = if *in_place {
                "updated_in_place"
            } else {
                "saved_sibling"
            };
            let converted_sibling = if *in_place {
                Value::Null
            } else {
                json!(destination.clone())
            };
            json!({
                "state": update_state,
                "persisted_draft": true,
                "source_updated": *in_place,
                "destination": destination,
                "converted_sibling": converted_sibling,
                "retry": Value::Null,
                "copy_action": Value::Null,
            })
        }
        SaveBackState::PendingRetry {
            code,
            attempts,
            next_retry_in_ms,
            ..
        } => {
            let retry = json!({
                "code": code.as_str(),
                "attempts": attempts,
                "next_retry_in_ms": next_retry_in_ms,
            });
            json!({
                "state": "pending_retry",
                "persisted_draft": true,
                "source_updated": false,
                "destination": destination,
                "converted_sibling": Value::Null,
                "retry": retry,
                "copy_action": Value::Null,
            })
        }
        SaveBackState::Failed { code, attempts, .. } => {
            let update_state = if *code == SaveBackCode::Conflict {
                "conflict"
            } else {
                "failed"
            };
            let copy_action = if *code == SaveBackCode::WriteDenied {
                match destination.as_deref() {
                    Some(path) => json!({
                        "action": "save_copy",
                        "destination": crate::storage::save_copy::copy_destination(path),
                        "reason": "source_read_only",
                    }),
                    None => Value::Null,
                }
            } else {
                Value::Null
            };
            let retry = json!({
                "code": code.as_str(),
                "attempts": attempts,
                "terminal": true,
            });
            json!({
                "state": update_state,
                "persisted_draft": true,
                "source_updated": false,
                "destination": destination,
                "converted_sibling": Value::Null,
                "retry": retry,
                "copy_action": copy_action,
            })
        }
    }
}

/// Honest calculation status: never reports cached formula results as freshly
/// calculated by a save.
pub fn calculation_json(worksheets: &[Worksheet]) -> Value {
    let mut formula_cells = 0usize;
    let mut missing_cache = 0usize;
    let mut error_cells = 0usize;
    for worksheet in worksheets {
        for cell in worksheet.data.values() {
            if cell.formula.is_none() {
                continue;
            }
            formula_cells += 1;
            let value_empty = cell
                .value
                .as_deref()
                .map(str::trim)
                .unwrap_or("")
                .is_empty();
            let typed_missing = matches!(cell.typed.as_ref(), None | Some(CellValue::Empty));
            if value_empty || typed_missing {
                missing_cache += 1;
            }
            let error_value = cell
                .value
                .as_deref()
                .is_some_and(|value| value.starts_with('#'));
            if matches!(cell.typed.as_ref(), Some(CellValue::Error(_))) || error_value {
                error_cells += 1;
            }
        }
    }
    let state = if formula_cells == 0 {
        "no_formulas"
    } else if missing_cache > 0 {
        "missing_cache"
    } else {
        "cached_unverified"
    };
    json!({
        "state": state,
        "verified_fresh": false,
        "formula_cells": formula_cells,
        "missing_cache": missing_cache,
        "error_cells": error_cells,
    })
}

/// Typed fallback when the persisted workbook/source cannot be inspected for
/// calculation coverage. Never claims a cache state or freshness it did not
/// read.
pub fn calculation_not_checked(error: &str) -> Value {
    let lowered = error.to_ascii_lowercase();
    let (reason, retryable) = if lowered.contains("drive not available")
        || lowered.contains("failed to load sheet")
        || lowered.contains("storage")
        || lowered.contains("timed out")
    {
        ("storage_unavailable", true)
    } else if lowered.contains("access denied") {
        ("access_denied", false)
    } else if lowered.contains("sheet not found") || lowered.contains("not found") {
        ("sheet_not_found", false)
    } else if lowered.contains("failed to parse") || lowered.contains("unreadable") {
        ("workbook_unreadable", false)
    } else {
        ("source_unavailable", true)
    };
    json!({
        "state": "not_checked",
        "verified_fresh": false,
        "reason": reason,
        "retryable": retryable,
        "formula_cells": Value::Null,
        "missing_cache": Value::Null,
        "error_cells": Value::Null,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use botsheet_core::types::CellData;

    fn formula_cell(value: Option<&str>, typed: Option<CellValue>) -> CellData {
        let mut cell = CellData::default();
        cell.formula = Some("=A1+1".to_string());
        cell.value = value.map(str::to_string);
        cell.typed = typed;
        cell
    }

    #[test]
    fn source_update_separates_in_place_sibling_retry_and_conflict() {
        let in_place = SaveBackState::ok(1, "drive/budget.xlsx", true);
        let body = source_update_json(&in_place);
        assert_eq!(body["state"], "updated_in_place");
        assert_eq!(body["source_updated"], true);
        assert_eq!(body["destination"], "drive/budget.xlsx");
        assert_eq!(body["converted_sibling"], Value::Null);

        let sibling = SaveBackState::ok(1, "drive/budget.gbsheet.xlsx", false);
        let body = source_update_json(&sibling);
        assert_eq!(body["state"], "saved_sibling");
        assert_eq!(body["source_updated"], false);
        assert_eq!(body["converted_sibling"], "drive/budget.gbsheet.xlsx");

        let pending = SaveBackState::PendingRetry {
            code: SaveBackCode::StorageFailed,
            attempts: 1,
            next_retry_in_ms: 500,
            path: "drive/budget.xlsx".to_string(),
        };
        let body = source_update_json(&pending);
        assert_eq!(body["state"], "pending_retry");
        assert_eq!(body["retry"]["code"], "storage_failed");

        let conflict = SaveBackState::Failed {
            code: SaveBackCode::Conflict,
            attempts: 1,
            path: "drive/budget.xlsx".to_string(),
        };
        assert_eq!(source_update_json(&conflict)["state"], "conflict");
    }

    #[test]
    fn read_only_source_offers_a_copy_action_with_exact_destination() {
        let denied = SaveBackState::Failed {
            code: SaveBackCode::WriteDenied,
            attempts: 1,
            path: "drive/budget.xlsx".to_string(),
        };
        let body = source_update_json(&denied);
        assert_eq!(body["source_updated"], false);
        assert_eq!(body["copy_action"]["action"], "save_copy");
        assert_eq!(
            body["copy_action"]["destination"],
            "drive/budget.gbsheet.xlsx"
        );
        assert_eq!(body["copy_action"]["reason"], "source_read_only");
    }

    #[test]
    fn calculation_status_never_claims_cached_results_are_fresh() {
        let empty = vec![Worksheet::default()];
        let body = calculation_json(&empty);
        assert_eq!(body["state"], "no_formulas");
        assert_eq!(body["verified_fresh"], false);

        let mut ws = Worksheet::default();
        ws.data.insert(
            "0,0".to_string(),
            formula_cell(Some("2"), Some(CellValue::Number(2.0))),
        );
        let body = calculation_json(&[ws]);
        assert_eq!(body["state"], "cached_unverified");
        assert_eq!(body["verified_fresh"], false);
        assert_eq!(body["formula_cells"], 1);

        let mut missing = Worksheet::default();
        missing
            .data
            .insert("0,0".to_string(), formula_cell(None, None));
        let body = calculation_json(&[missing]);
        assert_eq!(body["state"], "missing_cache");
        assert_eq!(body["missing_cache"], 1);
        assert_eq!(body["verified_fresh"], false);
    }

    #[test]
    fn unavailable_calculation_status_is_typed_and_never_fresh() {
        let missing = calculation_not_checked("Sheet not found");
        assert_eq!(missing["state"], "not_checked");
        assert_eq!(missing["verified_fresh"], false);
        assert_eq!(missing["reason"], "sheet_not_found");
        assert_eq!(missing["retryable"], false);
        assert!(missing["formula_cells"].is_null());
        let storage = calculation_not_checked("Failed to load sheet");
        assert_eq!(storage["reason"], "storage_unavailable");
        assert_eq!(storage["retryable"], true);
        let denied = calculation_not_checked("Access denied: sheet is not shared with this user");
        assert_eq!(denied["reason"], "access_denied");
    }
}
