//! Offline source contract for Sheet issue #4475.

use std::fs;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repository root")
}

fn read(path: &str) -> String {
    fs::read_to_string(root().join(path)).unwrap_or_else(|error| panic!("cannot read {path}: {error}"))
}

#[test]
fn new_sheet_recovers_only_its_window_after_a_valid_response() {
    let sidebar = read("botui/ui/suite/sheet/sheet-inline/01_sidebar_a.js");
    let start = sidebar.find("function newSheet(arg)").expect("New handler");
    let end = sidebar[start..]
        .find("\nfunction _sheetCatalogState")
        .map(|offset| start + offset)
        .expect("New handler end");
    let new_sheet = &sidebar[start..end];

    for contract in [
        "inst.newSheetRequestSeq",
        "body.isConnected !== false",
        "inst.body === body",
        "typeof s.id !== 'string'",
        "s.id === 'current' || s.id === 'loading'",
        "typeof s.name !== 'string'",
        "!s.worksheets.length",
        "typeof ws.name !== 'string'",
        "!ws.data || typeof ws.data !== 'object'",
        "if (!r.ok) throw",
        "inst.loadError = null",
        "window.SheetOpenPipeline.prime(s, VG",
        "window.SheetAPI = D.SheetAPI || window.SheetAPI",
        "window.SheetUndo.bindDocument()",
        "window.SheetUndo.updateButtons()",
        "body.dataset.__sheetBootFailed === '1'",
        "window.__gbSheetInitCollab(inst)",
        "window.__SHEET_LOAD_ERROR = null",
    ] {
        assert!(new_sheet.contains(contract), "missing New recovery contract: {contract}");
    }
    assert!(!new_sheet.contains("window.__SHEET_NEW_REQUEST_SEQ__"), "New sequencing is per instance");
    assert!(!new_sheet.contains("document.getElementById('sheetName')"), "New does not mutate another window's title");
    assert!(!new_sheet.contains("document.getElementById('sheet-content')"), "New does not render into another window");
    assert!(!new_sheet.contains("ctx.inst.loadedSheet = null"), "starting New preserves the current workbook");
}

#[test]
fn failed_boot_in_one_window_cannot_poison_another_window() {
    let boot = read("botui/ui/suite/sheet/js/constants/06_boot.js");
    assert!(boot.contains("((!inst && !myData) ? window.__SHEET_LOAD_ERROR : null)"));
    assert!(boot.contains("((!inst && !myData) ? window.__LOADED_SHEET : null)"));
    assert!(boot.contains("((!inst && !myData) ? window.__SHEET_BOOT : null)"));
    assert!(boot.contains("myBody.dataset.__sheetBootFailed = '1'"));
    assert!(boot.contains("delete myBody.dataset.__sheetBootFailed"));
}

#[test]
fn undo_rebind_does_not_clear_history_for_the_same_workbook() {
    let undo = read("botui/ui/suite/sheet/js/modules-sheet-advanced/04_undo.js");
    assert!(
        undo.contains("let boundDocument = null;"),
        "undo keeps the currently bound workbook identity"
    );
    assert!(
        undo.contains("if (!changed && boundDocument === documentKey) return true;"),
        "repeated button actions reuse the current workbook history"
    );
    assert!(
        undo.contains("boundDocument = documentKey;"),
        "switching to a new workbook resets history under a new identity"
    );
}
