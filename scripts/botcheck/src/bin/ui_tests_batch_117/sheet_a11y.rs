//! Product checker source guard extracted from the retired a11y harness port.

use super::support::{exists, read, require_text};

const CHECKER: &str = "botui/ui/suite/sheet/js/modules-sheet-advanced/24_a11y_checker.js";

#[test]
fn sheet_a11y_checker_source_exists_and_exports_namespace() {
    assert!(exists(CHECKER), "missing sheet a11y checker source");
    let checker = read(CHECKER);
    require_text(&checker, "window.SheetA11yChecker = {", "checker publishes its namespace");
    require_text(&checker, "collectFindings: collectFindings,", "checker exports collectFindings");
}
