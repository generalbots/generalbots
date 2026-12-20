//! Shipped sheet ingest modules and OCR namespace source contracts.

use super::support::{require_text, suite};

const MODULES: &[&str] = &[
    "sheet/js/modules-sheet-advanced/59_ingest_core.js",
    "sheet/js/modules-sheet-advanced/59a_ingest_sim.js",
    "sheet/js/modules-sheet-advanced/59b_ingest_cells.js",
    "sheet/js/modules-sheet-advanced/62_ingest_review.js",
];

#[test]
fn ocr_ingest_modules_are_strict_and_non_vacuous() {
    for module in MODULES {
        let src = suite(module);
        require_text(&src, "\"use strict\";", module);
        assert!(src.len() > 200, "shipped ingest module is non-vacuous: {module}");
    }
}

#[test]
fn ocr_ingest_modules_export_expected_surfaces() {
    let core = suite("sheet/js/modules-sheet-advanced/59_ingest_core.js");
    require_text(&core, "window.SheetIngestCore = {", "core export");
    require_text(&core, "THRESHOLD: THRESHOLD,", "core threshold export");
    let sim = suite("sheet/js/modules-sheet-advanced/59a_ingest_sim.js");
    require_text(&sim, "window.SheetIngestSim = {", "sim export");
    require_text(&sim, "simulateParse: simulateParse,", "sim parse export");
    require_text(&sim, "ensureParse: ensureParse,", "sim ensureParse export");
    let cells = suite("sheet/js/modules-sheet-advanced/59b_ingest_cells.js");
    require_text(
        &cells,
        "Object.keys(api).forEach(function (key) { C[key] = api[key]; });",
        "cells API extends core",
    );
    let review = suite("sheet/js/modules-sheet-advanced/62_ingest_review.js");
    require_text(&review, "window.SheetIngestReview = {", "review export");
    require_text(&review, "render: render,", "review render export");
    require_text(&review, "buildPreview: buildPreview,", "review preview export");
    require_text(&review, "reviewableCells: reviewableCells,", "review queue export");
}
