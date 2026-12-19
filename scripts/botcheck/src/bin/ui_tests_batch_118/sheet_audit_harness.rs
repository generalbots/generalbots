//! Product audit module existence guard extracted from the retired harness.

use super::support::exists;

const MODULE_DIR: &str = "botui/ui/suite/sheet/js/modules-sheet-advanced/";

pub const ORDER: &[&str] = &[
    "25_audit_graph.js",
    "25a_audit_reports.js",
    "26_audit_eval.js",
    "26a_audit_engine.js",
    "27_audit_panel.js",
    "28_audit_sections.js",
    "28a_audit_sections2.js",
    "29_audit_overlay.js",
    "30_audit_boot.js",
];

#[test]
fn audit_harness_shipped_modules_exist() {
    for file in ORDER {
        assert!(exists(&format!("{MODULE_DIR}{file}")), "missing audit module {file}");
    }
    assert_eq!(ORDER.len(), 9, "expected nine shipped modules");
}
