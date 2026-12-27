//! Authoritative cell-validation enforcement shared by every write path
//! (#4834).
//!
//! Every HTTP cell/block/paste write, WebSocket edit and offline replay calls
//! this module under the worksheet write guard after access, protection and
//! policy checks and before any sequence, history, register, cell or peer
//! mutation. Formula candidates are evaluated against the proposed workbook
//! state by the caller and passed as typed values.

use crate::auth::SheetError;
use axum::{http::StatusCode, Json};
use botsheet_core::engine::CellValue;
use botsheet_core::types::{
    evaluate_validation_rule, CellData, RuleOutcome, Spreadsheet, ValidationRule, Worksheet,
};
use serde::Serialize;
use serde_json::json;

const MAX_REPORTED_VIOLATIONS: usize = 64;

#[derive(Debug, Clone, Serialize)]
pub struct ValidationViolation {
    pub reason: &'static str,
    pub message: String,
    pub worksheet: String,
    pub worksheet_index: usize,
    pub row: u32,
    pub col: u32,
    pub address: String,
    pub advisory: bool,
    pub unresolved: bool,
    pub code: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct ValidationRefusal {
    pub code: &'static str,
    pub reason: &'static str,
    pub message: String,
    pub worksheet: String,
    pub worksheet_index: usize,
    pub row: u32,
    pub col: u32,
    pub address: String,
    pub advisory: bool,
    pub unresolved: bool,
    pub violations: Vec<ValidationViolation>,
}

fn cell_address(row: u32, col: u32) -> String {
    botsheet_core::formulas::cell_to_a1(row, col).unwrap_or_else(|| format!("{row},{col}"))
}

fn worksheet_name(worksheet: &Worksheet, index: usize) -> String {
    let name = worksheet.name.trim();
    if name.is_empty() {
        format!("Sheet{}", index + 1)
    } else {
        name.to_string()
    }
}

fn violation_for(
    worksheet: &Worksheet,
    worksheet_index: usize,
    row: u32,
    col: u32,
    value: &CellValue,
    rule: &ValidationRule,
) -> Option<ValidationViolation> {
    match evaluate_validation_rule(rule, value) {
        RuleOutcome::Accepted => None,
        RuleOutcome::Rejected {
            reason,
            message: _,
            advisory: true,
        } => {
            log::debug!(
                "advisory validation rule violated at {} row {row} col {col}: {reason}",
                worksheet_name(worksheet, worksheet_index)
            );
            None
        }
        RuleOutcome::Rejected {
            reason,
            message,
            advisory,
        } => Some(ValidationViolation {
            reason,
            message: message.unwrap_or_else(|| "Invalid value".to_string()),
            worksheet: worksheet_name(worksheet, worksheet_index),
            worksheet_index,
            row,
            col,
            address: cell_address(row, col),
            advisory,
            unresolved: false,
            code: "sheet_validation_failed",
        }),
        RuleOutcome::Unresolved { reason, message } => Some(ValidationViolation {
            reason,
            message,
            worksheet: worksheet_name(worksheet, worksheet_index),
            worksheet_index,
            row,
            col,
            address: cell_address(row, col),
            advisory: false,
            unresolved: true,
            code: "sheet_validation_unresolved",
        }),
    }
}

/// Validates every candidate against its worksheet's current rules. Returns
/// the structured refusal for the first violation (with all violations up to a
/// bounded cap) and never mutates the workbook.
pub fn check_cells(
    sheet: &Spreadsheet,
    worksheet_index: usize,
    candidates: &[(u32, u32, CellValue)],
) -> Result<(), ValidationRefusal> {
    let Some(worksheet) = sheet.worksheets.get(worksheet_index) else {
        return Ok(());
    };
    let Some(validations) = worksheet.validations.as_ref() else {
        return Ok(());
    };
    if validations.is_empty() {
        return Ok(());
    }
    let mut violations = Vec::new();
    for (row, col, value) in candidates {
        let key = format!("{row},{col}");
        let Some(rule) = validations.get(&key) else {
            continue;
        };
        if let Some(violation) =
            violation_for(worksheet, worksheet_index, *row, *col, value, rule)
        {
            let stop = violations.len() + 1 >= MAX_REPORTED_VIOLATIONS;
            violations.push(violation);
            if stop {
                break;
            }
        }
    }
    let Some(first) = violations.first().cloned() else {
        return Ok(());
    };
    Err(ValidationRefusal {
        code: first.code,
        reason: first.reason,
        message: first.message.clone(),
        worksheet: first.worksheet.clone(),
        worksheet_index: first.worksheet_index,
        row: first.row,
        col: first.col,
        address: first.address.clone(),
        advisory: first.advisory,
        unresolved: first.unresolved,
        violations,
    })
}

/// Validates a single proposed write.
pub fn check_cell(
    sheet: &Spreadsheet,
    worksheet_index: usize,
    row: u32,
    col: u32,
    value: &CellValue,
) -> Result<(), ValidationRefusal> {
    check_cells(sheet, worksheet_index, &[(row, col, value.clone())])
}

/// Converts a validation refusal into the HTTP `422` response every handler
/// returns. The body names the worksheet and A1 address for the writer.
pub fn refusal_http(refusal: &ValidationRefusal, sheet_id: &str) -> SheetError {
    (
        StatusCode::UNPROCESSABLE_ENTITY,
        Json(refusal_json(refusal, Some(sheet_id))),
    )
}

/// Stable JSON shape shared with the WebSocket refusal frame.
pub fn refusal_json(
    refusal: &ValidationRefusal,
    sheet_id: Option<&str>,
) -> serde_json::Value {
    let mut body = json!({
        "success": false,
        "error": refusal.message,
        "message": refusal.message,
        "code": refusal.code,
        "reason": refusal.reason,
        "worksheet": refusal.worksheet,
        "worksheet_index": refusal.worksheet_index,
        "row": refusal.row,
        "col": refusal.col,
        "address": refusal.address,
        "advisory": refusal.advisory,
        "unresolved": refusal.unresolved,
        "violations": refusal.violations,
    });
    if let Some(id) = sheet_id {
        if let Some(object) = body.as_object_mut() {
            object.insert("sheet_id".to_string(), json!(id));
        }
    }
    body
}

/// Protection + enterprise policy checks shared by the socket write paths
/// that did not route through the HTTP range guard.
pub fn check_protection_and_policy(
    sheet: &Spreadsheet,
    user_id: &str,
    worksheet_index: usize,
    row: u32,
    col: u32,
) -> Result<(), SheetError> {
    let Some(worksheet) = sheet.worksheets.get(worksheet_index) else {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Invalid worksheet index" })),
        ));
    };
    if crate::handlers::cell_ops::cell_edit_blocked(worksheet.protection.as_ref(), row, col) {
        return Err((
            StatusCode::FORBIDDEN,
            Json(json!({
                "error": "Worksheet is protected; unprotect it before editing cells",
                "code": botsheet_core::types::policy_codes::WORKSHEET_PROTECTED,
            })),
        ));
    }
    if let Some(error) = crate::handlers::policy::deny_write(&sheet.id, row, col, false) {
        return Err(error);
    }
    if let Some(error) = crate::handlers::policy::deny_role_write(sheet, user_id, row, col) {
        return Err(error);
    }
    Ok(())
}

/// Copies a value/formula pair into a proposed worksheet model for evaluating
/// batch formula results against the state the write would produce.
pub fn apply_proposed_cell(
    worksheet: &mut Worksheet,
    row: u32,
    col: u32,
    display: Option<String>,
    formula: Option<String>,
    typed: Option<CellValue>,
) {
    let key = format!("{row},{col}");
    let cell = worksheet.data.entry(key).or_insert_with(|| CellData {
        value: None,
        typed: None,
        formula: None,
        style: None,
        format: None,
        note: None,
        locked: None,
        has_comment: None,
        array_formula_id: None,
    });
    cell.value = display;
    cell.formula = formula;
    cell.typed = typed;
}

/// Evaluates a batch of `(row, col, raw input)` candidates against a proposed
/// copy of the workbook so formulas referencing other cells in the same write
/// see the proposed values. Literal cells are applied first, then formulas in
/// row-major order. Returns one typed value per input.
pub fn propose_batch_values(
    worksheets: &[Worksheet],
    worksheet_index: usize,
    inputs: &[(u32, u32, String, bool)],
) -> Vec<CellValue> {
    let has_formula = inputs
        .iter()
        .any(|(_, _, text, force_text)| !*force_text && text.starts_with('='));
    if !has_formula {
        return inputs
            .iter()
            .map(|(_, _, text, force_text)| {
                if *force_text {
                    CellValue::Text(text.clone())
                } else {
                    CellValue::parse(text)
                }
            })
            .collect();
    }
    if worksheet_index >= worksheets.len() {
        return inputs
            .iter()
            .map(|(_, _, text, force_text)| {
                if *force_text {
                    CellValue::Text(text.clone())
                } else {
                    CellValue::parse(text)
                }
            })
            .collect();
    }
    let mut proposed = worksheets.to_vec();
    let mut results: Vec<Option<CellValue>> = vec![None; inputs.len()];
    for (index, (row, col, text, force_text)) in inputs.iter().enumerate() {
        if *force_text || !text.starts_with('=') {
            let typed = if *force_text {
                CellValue::Text(text.clone())
            } else {
                CellValue::parse(text)
            };
            apply_proposed_cell(
                &mut proposed[worksheet_index],
                *row,
                *col,
                Some(text.clone()),
                None,
                Some(typed.clone()),
            );
            results[index] = Some(typed);
        }
    }
    for (index, (row, col, text, force_text)) in inputs.iter().enumerate() {
        if *force_text || !text.starts_with('=') {
            continue;
        }
        let evaluated = botsheet_core::engine::evaluate_typed_in(text, &proposed, worksheet_index);
        apply_proposed_cell(
            &mut proposed[worksheet_index],
            *row,
            *col,
            Some(evaluated.display()),
            Some(text.clone()),
            Some(evaluated.clone()),
        );
        results[index] = Some(evaluated);
    }
    results
        .into_iter()
        .map(|value| value.unwrap_or(CellValue::Empty))
        .collect()
}
