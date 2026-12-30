//! #2435 — cell-edit protection rules.

use super::*;
use super::super::cell_ops_format::apply_style_patch;
use super::super::cells_batch::BatchCellsRequest;
use super::super::validation_test_support::{
    add_second_sheet, alice, cell, load, new_sheet, state,
};
use axum::extract::{Extension, State};
use axum::Json;
use botsheet_core::types::{CellStyle, FormatRequest};

fn protection(protected: bool, locked: &[&str]) -> botsheet_core::types::SheetProtection {
    botsheet_core::types::SheetProtection {
        protected,
        locked_cells: locked.iter().map(|cell| cell.to_string()).collect(),
        ..Default::default()
    }
}

#[test]
fn unprotected_sheet_allows_every_cell() {
    assert!(!cell_edit_blocked(Some(&protection(false, &[])), 0, 0));
    assert!(!cell_edit_blocked(None, 5, 5));
}

#[test]
fn protected_sheet_locks_every_cell_by_default() {
    assert!(cell_edit_blocked(Some(&protection(true, &[])), 0, 0));
    assert!(cell_edit_blocked(Some(&protection(true, &[])), 9, 3));
}

#[test]
fn protected_sheet_can_lock_an_explicit_list() {
    let p = protection(true, &["1,1", "2,0"]);
    assert!(cell_edit_blocked(Some(&p), 1, 1));
    assert!(cell_edit_blocked(Some(&p), 2, 0));
    assert!(!cell_edit_blocked(Some(&p), 0, 0));
}

#[test]
fn style_patches_survive_a_workbook_cell_round_trip() {
    let mut style = CellStyle {
        background: Some("gold".into()),
        font_size: Some(16),
        ..Default::default()
    };
    for patch in [
        CellStyle { font_weight: Some("bold".into()), ..Default::default() },
        CellStyle { font_style: Some("italic".into()), ..Default::default() },
    ] {
        apply_style_patch(&mut style, &patch);
    }
    let saved = serde_json::to_string(&style).unwrap();
    let restored: CellStyle = serde_json::from_str(&saved).unwrap();
    assert_eq!(restored.background.as_deref(), Some("gold"));
    assert_eq!(restored.font_size, Some(16));
    assert_eq!(restored.font_weight.as_deref(), Some("bold"));
    assert_eq!(restored.font_style.as_deref(), Some("italic"));
}

/// #4792 C4 — positive fresh-workbook recalculation through the real handler.
/// An explicit zero-based `worksheet_index` lets the first edit materialize a
/// blank workbook and a later edit recalculate a dependent formula.
#[tokio::test(flavor = "current_thread")]
async fn fresh_sheet_edit_with_worksheet_index_recalculates_formula_chain() {
    let state = state();
    let sheet_id = "4792-fresh-recalc";
    let Json(first) = handle_update_cell(
        State(state.clone()),
        Some(Extension(alice())),
        Json(cell(sheet_id, 0, 0, 0, "=1+2")),
    )
    .await
    .expect("fresh root formula accepted");
    assert!(first.success);

    let Json(dependent) = handle_update_cell(
        State(state.clone()),
        Some(Extension(alice())),
        Json(cell(sheet_id, 0, 0, 1, "=A1*2")),
    )
    .await
    .expect("dependent formula accepted");
    assert!(dependent.success);

    let Json(edited) = handle_update_cell(
        State(state.clone()),
        Some(Extension(alice())),
        Json(cell(sheet_id, 0, 0, 0, "=5+5")),
    )
    .await
    .expect("root edit accepted");
    assert!(edited.success);
    assert!(
        edited.recalc.evaluated >= 1,
        "dependent formula must recalculate after the root edit"
    );

    let sheet = load(&state, sheet_id).await;
    assert_eq!(sheet.worksheets.len(), 1);
    assert_eq!(
        sheet.worksheets[0]
            .data
            .get("0,0")
            .and_then(|cell| cell.value.as_deref()),
        Some("10")
    );
    let b1 = sheet.worksheets[0]
        .data
        .get("0,1")
        .expect("dependent formula cell persists");
    assert_eq!(b1.value.as_deref(), Some("20"));
    assert_eq!(b1.formula.as_deref(), Some("=A1*2"));
}

/// #4792/#4180/#4828 — `/api/sheet/cell` shares the zero-based
/// `worksheet_index` default of the other write requests instead of rejecting
/// legacy JSON that omits the field.
#[test]
fn cell_write_requests_default_omitted_worksheet_index_to_zero() {
    let update: CellUpdateRequest = serde_json::from_str(
        r#"{"sheet_id":"sheet-1","row":2,"col":3,"value":"42"}"#,
    )
    .expect("CellUpdateRequest must accept JSON without worksheet_index");
    let format: FormatRequest = serde_json::from_str(r#"{"sheet_id":"sheet-1"}"#)
        .expect("FormatRequest defaults worksheet_index");
    let batch: BatchCellsRequest = serde_json::from_str(
        r#"{"sheet_id":"sheet-1","cells":[{"row":0,"col":0,"value":"1"}]}"#,
    )
    .expect("BatchCellsRequest defaults worksheet_index");
    assert_eq!(update.worksheet_index, 0);
    assert_eq!(update.row, 2);
    assert_eq!(update.col, 3);
    assert_eq!(format.worksheet_index, 0);
    assert_eq!(batch.worksheet_index, 0);
}

#[test]
fn cell_update_request_keeps_an_explicit_nonzero_worksheet_index() {
    let update: CellUpdateRequest = serde_json::from_str(
        r#"{"sheet_id":"sheet-1","worksheet_index":2,"row":0,"col":1,"value":"=A1+1"}"#,
    )
    .expect("explicit worksheet_index must deserialize");
    assert_eq!(update.worksheet_index, 2);
}

#[tokio::test(flavor = "current_thread")]
async fn cell_update_handler_accepts_omitted_index_and_honors_explicit_nonzero() {
    let state = state();
    let sheet_id = new_sheet(&state).await;
    add_second_sheet(&state, &sheet_id).await;

    let omitted: CellUpdateRequest = serde_json::from_value(serde_json::json!({
        "sheet_id": sheet_id,
        "row": 0,
        "col": 0,
        "value": "7",
    }))
    .expect("omitted worksheet_index deserializes");
    assert_eq!(omitted.worksheet_index, 0);
    let Json(first) = handle_update_cell(
        State(state.clone()),
        Some(Extension(alice())),
        Json(omitted),
    )
    .await
    .expect("first worksheet edit accepted");
    assert!(first.success);

    let explicit: CellUpdateRequest = serde_json::from_value(serde_json::json!({
        "sheet_id": sheet_id,
        "worksheet_index": 1,
        "row": 0,
        "col": 0,
        "value": "9",
    }))
    .expect("explicit worksheet_index deserializes");
    assert_eq!(explicit.worksheet_index, 1);
    let Json(second) = handle_update_cell(
        State(state.clone()),
        Some(Extension(alice())),
        Json(explicit),
    )
    .await
    .expect("second worksheet edit accepted");
    assert!(second.success);

    let sheet = load(&state, &sheet_id).await;
    assert_eq!(sheet.worksheets.len(), 2);
    assert_eq!(
        sheet.worksheets[0]
            .data
            .get("0,0")
            .and_then(|cell| cell.value.as_deref()),
        Some("7")
    );
    assert_eq!(
        sheet.worksheets[1]
            .data
            .get("0,0")
            .and_then(|cell| cell.value.as_deref()),
        Some("9")
    );
}
