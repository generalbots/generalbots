//! #2435 — cell-edit protection rules.

use super::*;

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
