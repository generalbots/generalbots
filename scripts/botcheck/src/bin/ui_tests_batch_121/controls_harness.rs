//! Shipped sheet controls module loading surface.

use super::support::{read, require_text};

pub const MODULE_DIR: &str = "botui/ui/suite/sheet/js/modules-sheet-advanced/";

pub const CONTROL_MODULES: &[&str] = &[
    "44_controls_core.js",
    "44a_controls_api.js",
    "44b_controls_review.js",
    "45_controls_protection.js",
    "46_controls_inputs.js",
    "47_controls_acl.js",
    "48_controls_classification.js",
    "49_controls_links.js",
    "50_controls_audit.js",
    "51_controls_snapshot.js",
];

pub fn module_source(file_name: &str) -> String {
    read(&format!("{MODULE_DIR}{file_name}"))
}

#[test]
fn controls_harness_loads_ten_shipped_modules() {
    assert_eq!(CONTROL_MODULES.len(), 10);
    let exports = [
        "window.SheetControls =",
        "window.SheetControlsApi =",
        "window.SheetControlsReview =",
        "window.SheetControlsProtection =",
        "window.SheetControlsInputs =",
        "window.SheetControlsAcl =",
        "window.SheetControlsClassification =",
        "window.SheetControlsLinks =",
        "window.SheetControlsAudit =",
        "window.SheetControlsSnapshot =",
    ];
    assert_eq!(exports.len(), CONTROL_MODULES.len());
    for (index, &file_name) in CONTROL_MODULES.iter().enumerate() {
        let source = module_source(file_name);
        require_text(&source, "\"use strict\";", file_name);
        require_text(&source, exports[index], file_name);
    }
}
