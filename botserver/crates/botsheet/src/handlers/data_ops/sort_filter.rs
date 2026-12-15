//! Sort and filter mutations.

use crate::auth::{resolve_user_id, SheetUser};
use crate::state::SheetState;
use crate::types::{
    CellData, ClearFilterRequest, FilterConfig, FilterRequest, SaveResponse, SortRequest,
};
use axum::{
    extract::{Extension, State},
    http::StatusCode,
    Json,
};
use botsheet_core::engine::lexer::{lex, TokenKind};
use botsheet_core::engine::value::CellValue;
use botsheet_core::engine::Reference;
use chrono::Utc;
use std::sync::Arc;

/// Moves a formula's relative row references by `dr`, leaving absolute rows
/// (`$2`) and every sheet-qualified reference untouched. Sorting relocates a
/// whole record, so each formula must travel with its row (#3743).
fn translate_formula(formula: &str, dr: i64) -> String {
    if dr == 0 {
        return formula.to_string();
    }
    let Some(body) = formula.strip_prefix('=') else {
        return formula.to_string();
    };
    let Ok(tokens) = lex(body) else {
        return formula.to_string();
    };
    let mut out = String::with_capacity(formula.len());
    out.push('=');
    let mut cursor = 0usize;
    let mut previous_was_sheet_ref = false;
    let mut in_sheet_range = false;
    for token in tokens {
        if token.kind == TokenKind::Eof {
            break;
        }
        match &token.kind {
            TokenKind::SheetRef(_) => {
                previous_was_sheet_ref = true;
                in_sheet_range = false;
            }
            TokenKind::Colon => {
                in_sheet_range = previous_was_sheet_ref;
                previous_was_sheet_ref = false;
            }
            TokenKind::Reference(raw) => {
                if token.start > cursor {
                    out.push_str(&body[cursor..token.start]);
                }
                if in_sheet_range {
                    out.push_str(raw);
                } else {
                    out.push_str(&translate_reference(raw, dr));
                }
                cursor = token.end;
                previous_was_sheet_ref = false;
                in_sheet_range = false;
            }
            _ => {
                previous_was_sheet_ref = false;
                in_sheet_range = false;
            }
        }
    }
    out.push_str(&body[cursor..]);
    out
}

fn translate_reference(raw: &str, dr: i64) -> String {
    match raw.split_once(':') {
        Some((first, last)) => {
            format!("{}:{}", translate_single_reference(first, dr), translate_single_reference(last, dr))
        }
        None => translate_single_reference(raw, dr),
    }
}

fn translate_single_reference(raw: &str, dr: i64) -> String {
    match Reference::parse(raw) {
        Some(reference) if reference.sheet.is_none() => reference.translate(dr, 0).to_string(),
        _ => raw.to_string(),
    }
}

/// Ordering classes for a sort key, in ascending order (#3767): typed numbers,
/// numeric-looking text, non-numeric text, then empty cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum SortClass {
    Number,
    NumericText,
    Text,
    Empty,
}

struct SortKey {
    class: SortClass,
    number: Option<f64>,
    text: String,
}

/// Accepts display text that is unambiguously numeric (optional sign, decimal
/// part and exponent); non-finite values and forms the JS client cannot mirror
/// (`inf`, hex, …) are deliberately not numeric text.
fn numeric_text(text: &str) -> Option<f64> {
    let trimmed = text.trim();
    let first = trimmed.as_bytes().first()?;
    if !(first.is_ascii_digit() || matches!(first, b'+' | b'-' | b'.')) {
        return None;
    }
    let value = trimmed.parse::<f64>().ok()?;
    value.is_finite().then_some(value)
}

fn sort_key(cell: Option<&CellData>) -> SortKey {
    let text = cell.and_then(|c| c.value.clone()).unwrap_or_default();
    let number = match cell.and_then(|c| c.typed.as_ref()) {
        Some(CellValue::Number(n)) if n.is_finite() => Some(*n),
        _ => None,
    };
    let (class, number) = match number {
        Some(n) => (SortClass::Number, Some(n)),
        None => match numeric_text(&text) {
            Some(n) => (SortClass::NumericText, Some(n)),
            None if text.trim().is_empty() => (SortClass::Empty, None),
            None => (SortClass::Text, None),
        },
    };
    SortKey { class, number, text }
}

/// Total order for one sort cell: class rank, then numeric value, then display
/// text. The caller adds the row's original position so equal keys stay stable.
/// Only this key comparison is reversed for descending; ties keep their order.
fn compare_sort_cells(a: Option<&CellData>, b: Option<&CellData>) -> std::cmp::Ordering {
    let key_a = sort_key(a);
    let key_b = sort_key(b);
    key_a
        .class
        .cmp(&key_b.class)
        .then_with(|| match (key_a.number, key_b.number) {
            (Some(left), Some(right)) => left.total_cmp(&right),
            _ => std::cmp::Ordering::Equal,
        })
        .then_with(|| key_a.text.cmp(&key_b.text))
}

pub async fn handle_sort_range(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Json(req): Json<SortRequest>,
) -> Result<Json<SaveResponse>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = resolve_user_id(user.as_deref())?;
    let session = state
        .sessions
        .get_or_load(&state, &user_id, &req.sheet_id)
        .await
        .map_err(|e| {
            (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "error": e })),
            )
        })?;

    let mut sheet = session.sheet.write().await;
    if let Err(e) = botsheet_core::state::ensure_write_allowed(&user_id, &sheet) {
        return Err((
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": e })),
        ));
    }
    if req.worksheet_index >= sheet.worksheets.len() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Invalid worksheet index" })),
        ));
    }

    let worksheet = &mut sheet.worksheets[req.worksheet_index];

    let mut rows: Vec<(u32, Vec<Option<CellData>>)> = Vec::new();
    for row in req.start_row..=req.end_row {
        let mut row_data = Vec::new();
        for col in req.start_col..=req.end_col {
            let key = format!("{},{}", row, col);
            row_data.push(worksheet.data.get(&key).cloned());
        }
        rows.push((row, row_data));
    }

    let sort_col_idx = (req.sort_col - req.start_col) as usize;
    rows.sort_by(|a, b| {
        // #3767 — reverse only the key comparison for descending. The row's
        // original position breaks ties afterwards, so equal keys keep their
        // order in both directions instead of flipping with the direction.
        let key = compare_sort_cells(
            a.1.get(sort_col_idx).and_then(|c| c.as_ref()),
            b.1.get(sort_col_idx).and_then(|c| c.as_ref()),
        );
        let key = if req.ascending { key } else { key.reverse() };
        key.then_with(|| a.0.cmp(&b.0))
    });

    for (row_offset, (source_row, row_data)) in rows.iter().enumerate() {
        let target_row = req.start_row + row_offset as u32;
        let dr = i64::from(target_row) - i64::from(*source_row);
        for (col_offset, cell) in row_data.iter().enumerate() {
            let key = format!(
                "{},{}",
                target_row,
                req.start_col + col_offset as u32
            );
            if let Some(c) = cell {
                let mut moved = c.clone();
                if let Some(formula) = moved.formula.as_mut() {
                    *formula = translate_formula(formula, dr);
                }
                worksheet.data.insert(key, moved);
            } else {
                worksheet.data.remove(&key);
            }
        }
    }

    // Re-sorting moves values between rows; recompute which rows the active
    // filters hide so the grid stays consistent (#790).
    worksheet.hidden_rows = Some(botsheet_core::filter::compute_hidden_rows(worksheet));

    sheet.updated_at = Utc::now();
    state.sessions.record(
        &session,
        &state,
        &user_id,
        "sheet_mutation",
        serde_json::json!({ "sheet_id": req.sheet_id }),
    );

    Ok(Json(SaveResponse {
        id: req.sheet_id,
        success: true,
        message: Some("Range sorted".to_string()),
    }))
}

pub async fn handle_filter_data(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Json(req): Json<FilterRequest>,
) -> Result<Json<SaveResponse>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = resolve_user_id(user.as_deref())?;
    let session = state
        .sessions
        .get_or_load(&state, &user_id, &req.sheet_id)
        .await
        .map_err(|e| {
            (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "error": e })),
            )
        })?;

    let mut sheet = session.sheet.write().await;
    if let Err(e) = botsheet_core::state::ensure_write_allowed(&user_id, &sheet) {
        return Err((
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": e })),
        ));
    }
    if req.worksheet_index >= sheet.worksheets.len() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Invalid worksheet index" })),
        ));
    }

    let worksheet = &mut sheet.worksheets[req.worksheet_index];
    let filters = worksheet
        .filters
        .get_or_insert_with(std::collections::HashMap::new);

    filters.insert(
        req.col,
        FilterConfig {
            filter_type: req.filter_type,
            values: req.values,
            condition: req.condition,
            value1: req.value1,
            value2: req.value2,
        },
    );

    // Materialize the hidden rows the filter implies so grid views can render
    // them without re-evaluating filter semantics (#790).
    worksheet.hidden_rows = Some(botsheet_core::filter::compute_hidden_rows(worksheet));

    sheet.updated_at = Utc::now();
    state.sessions.record(
        &session,
        &state,
        &user_id,
        "sheet_mutation",
        serde_json::json!({ "sheet_id": req.sheet_id }),
    );

    Ok(Json(SaveResponse {
        id: req.sheet_id,
        success: true,
        message: Some("Filter applied".to_string()),
    }))
}

pub async fn handle_clear_filter(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Json(req): Json<ClearFilterRequest>,
) -> Result<Json<SaveResponse>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = resolve_user_id(user.as_deref())?;
    let session = state
        .sessions
        .get_or_load(&state, &user_id, &req.sheet_id)
        .await
        .map_err(|e| {
            (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "error": e })),
            )
        })?;

    let mut sheet = session.sheet.write().await;
    if let Err(e) = botsheet_core::state::ensure_write_allowed(&user_id, &sheet) {
        return Err((
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": e })),
        ));
    }
    if req.worksheet_index >= sheet.worksheets.len() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Invalid worksheet index" })),
        ));
    }

    let worksheet = &mut sheet.worksheets[req.worksheet_index];
    if let Some(ref mut filters) = worksheet.filters {
        if let Some(col) = req.col {
            filters.remove(&col);
        } else {
            filters.clear();
        }
    }

    // Clearing a filter un-hides every row (#790).
    worksheet.hidden_rows = Some(botsheet_core::filter::compute_hidden_rows(worksheet));

    sheet.updated_at = Utc::now();
    state.sessions.record(
        &session,
        &state,
        &user_id,
        "sheet_mutation",
        serde_json::json!({ "sheet_id": req.sheet_id }),
    );

    Ok(Json(SaveResponse {
        id: req.sheet_id,
        success: true,
        message: Some("Filter cleared".to_string()),
    }))
}

#[cfg(test)]
mod tests {
    use super::{compare_sort_cells, translate_formula};
    use crate::types::CellData;
    use botsheet_core::engine::value::CellValue;

    fn cell(value: &str, typed: Option<CellValue>) -> CellData {
        CellData { value: Some(value.to_string()), typed, ..Default::default() }
    }

    fn mixed_rows() -> Vec<(u32, CellData)> {
        let number = |n| Some(CellValue::Number(n));
        let text = |s: &str| Some(CellValue::Text(s.to_string()));
        vec![
            (1, cell("10", number(10.0))),
            (2, cell("2", text("2"))),
            (3, cell("2", number(2.0))),
            (4, cell("10", text("10"))),
            (5, cell("007", text("007"))),
            (6, cell("apple", text("apple"))),
            (7, cell("1", number(1.0))),
            (8, cell("2", text("2"))),
            (9, cell("banana", text("banana"))),
            (10, CellData::default()),
            (11, cell("10", number(10.0))),
            (12, cell("010", text("010"))),
            (13, cell("2", number(2.0))),
        ]
    }

    fn sort_order(mut rows: Vec<(u32, CellData)>, ascending: bool) -> Vec<String> {
        rows.sort_by(|a, b| {
            let key = compare_sort_cells(Some(&a.1), Some(&b.1));
            let key = if ascending { key } else { key.reverse() };
            key.then_with(|| a.0.cmp(&b.0))
        });
        rows.into_iter().map(|(_, c)| c.value.unwrap_or_default()).collect()
    }

    #[test]
    fn mixed_numbers_and_text_follow_one_total_order() {
        let ascending = sort_order(mixed_rows(), true);
        assert_eq!(ascending, vec![
            "1", "2", "2", "10", "10", "2", "2", "007", "010", "10", "apple", "banana", "",
        ]);
        let mut descending = ascending;
        descending.reverse();
        assert_eq!(sort_order(mixed_rows(), false), descending);
    }

    #[test]
    fn sort_moves_relative_formula_rows_with_the_record() {
        assert_eq!(translate_formula("=B3*0.2", -1), "=B2*0.2");
        assert_eq!(translate_formula("=B2*0.2", 1), "=B3*0.2");
        assert_eq!(translate_formula("=SUM(B2:B4)", -1), "=SUM(B1:B3)");
    }

    #[test]
    fn sort_keeps_absolute_and_sheet_qualified_references() {
        assert_eq!(translate_formula("=$B$3+B3", -1), "=$B$3+B2");
        assert_eq!(translate_formula("=Sheet2!B3+B3", -1), "=Sheet2!B3+B2");
        assert_eq!(translate_formula("=Sheet2!B3:B4", -1), "=Sheet2!B3:B4");
    }
}
