//! #2435 — cell-edit protection rules.

use super::*;
use super::super::cell_ops_format::apply_style_patch;
use super::super::validation_test_support::{alice, cell, load, state};
use axum::extract::{Extension, State};
use axum::Json;
use botsheet_core::types::CellStyle;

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
