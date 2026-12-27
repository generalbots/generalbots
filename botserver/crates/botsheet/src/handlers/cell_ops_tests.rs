//! #2435 — cell-edit protection rules.

use super::*;
use super::super::cell_ops_format::apply_style_patch;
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
