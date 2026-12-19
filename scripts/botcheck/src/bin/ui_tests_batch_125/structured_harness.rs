//! Shipped structured-data module loading surface.

use super::support::{require_text, suite};

const MODULE_RELS: &[&str] = &[
    "sheet/js/modules-sheet-advanced/37a_structured_geometry.js",
    "sheet/js/modules-sheet-advanced/38_structured_core.js",
    "sheet/js/modules-sheet-advanced/38a_structured_commit.js",
    "sheet/js/modules-sheet-advanced/39_structured_sparklines.js",
    "sheet/js/modules-sheet-advanced/40_structured_slicer.js",
    "sheet/js/modules-sheet-advanced/41a_structured_goalseek_solver.js",
    "sheet/js/modules-sheet-advanced/41_structured_goalseek.js",
    "sheet/js/modules-sheet-advanced/42_structured_scenarios.js",
];

#[test]
fn structured_shipped_modules_export_expected_namespaces() {
    let expected_exports: &[(&str, &str)] = &[
        ("37a_structured_geometry.js", "SheetStructuredGeometry"),
        ("38_structured_core.js", "SheetStructured"),
        ("38a_structured_commit.js", "SheetStructuredCommit"),
        ("39_structured_sparklines.js", "SheetStructuredSparklines"),
        ("40_structured_slicer.js", "SheetStructuredSlicer"),
        ("41a_structured_goalseek_solver.js", "SheetStructuredGoalSeekSolver"),
        ("41_structured_goalseek.js", "SheetStructuredGoalSeek"),
        ("42_structured_scenarios.js", "SheetStructuredScenarios"),
    ];
    assert_eq!(expected_exports.len(), MODULE_RELS.len(), "every module has an export binding");
    for (rel, export) in expected_exports {
        let full = format!("sheet/js/modules-sheet-advanced/{rel}");
        assert!(MODULE_RELS.iter().any(|item| **item == full), "module table lists {rel}");
        let module = suite(&full);
        require_text(&module, &format!("window.{export} ="), "module exports window binding");
    }
}
