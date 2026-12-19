//! Shipped reporting module loading surface.

use super::support::{require_text, suite};

const SOURCES: &[(&str, &str)] = &[
    ("core", "53_reporting_core.js"),
    ("print", "54_reporting_print.js"),
    ("preview", "55_reporting_preview.js"),
    ("dashboard", "56_reporting_dashboard.js"),
    ("schedule", "57_reporting_schedule.js"),
    ("boot", "58_reporting_boot.js"),
];

#[test]
fn reporting_shipped_modules_are_non_empty_and_export_namespace() {
    assert_eq!(SOURCES.len(), 6, "expected six shipped reporting modules");
    for (key, file) in SOURCES {
        let module = suite(&format!("sheet/js/modules-sheet-advanced/{file}"));
        assert!(!module.is_empty(), "shipped reporting module is non-empty: {file}");
        require_text(
            &module,
            "window.SheetReporting",
            &format!("{key}: shipped reporting module exports window binding"),
        );
    }
}
