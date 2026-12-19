use super::support::{exists, require_text, suite};

const MODULE_DIR: &str = "botui/ui/suite/sheet/js/modules-sheet-advanced/";
const SOURCES: &[&str] = &[
    "59_ingest_core.js",
    "59a_ingest_sim.js",
    "59b_ingest_cells.js",
    "60_ingest_preview.js",
    "61_ingest_map.js",
    "62_ingest_review.js",
    "63_ingest_batch.js",
    "64_ingest_policy.js",
    "65_ingest_boot.js",
];

#[test]
fn ingest_shipped_modules_exist_and_are_strict() {
    for name in SOURCES {
        let rel = format!("{MODULE_DIR}{name}");
        assert!(exists(&rel), "missing shipped ingest module {rel}");
        let source = suite(&format!("sheet/js/modules-sheet-advanced/{name}"));
        require_text(&source, "\"use strict\";", name);
    }
}
