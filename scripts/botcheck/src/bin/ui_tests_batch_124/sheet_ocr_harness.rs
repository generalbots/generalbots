//! Rust port of botui/ui/suite/tests/webtest-sheet-ocr/00_harness.js.
//! The JS harness loads four shipped sheet ingest IIFEs in a VM sandbox with a
//! fixed clock, in-memory storage, DOM stubs and a local ctx recorder. Since
//! this Rust port may not execute Node or QuickJS, harness setup contracts are
//! asserted against the shipped sources and mirrored by the ingest models.

use super::support::{require_text, suite};

const HARNESS: &str = "tests/webtest-sheet-ocr/00_harness.js";
const MODULES: &[&str] = &[
    "sheet/js/modules-sheet-advanced/59_ingest_core.js",
    "sheet/js/modules-sheet-advanced/59a_ingest_sim.js",
    "sheet/js/modules-sheet-advanced/59b_ingest_cells.js",
    "sheet/js/modules-sheet-advanced/62_ingest_review.js",
];

#[test]
fn ocr_harness_declares_modules_clock_and_labels() {
    let harness = suite(HARNESS);
    assert!(harness.len() > 4000, "non-vacuity: shipped OCR harness source");
    require_text(&harness, "var MODULES = [", "module list");
    for module in MODULES {
        require_text(&harness, &format!("\"{module}\","), "harness module entry");
        let src = suite(module);
        require_text(&src, "\"use strict\";", module);
        assert!(src.len() > 200, "shipped ingest module is non-vacuous: {module}");
    }
    let core_at = harness.find("\"59_ingest_core.js\"");
    let sim_at = harness.find("\"59a_ingest_sim.js\"");
    let cells_at = harness.find("\"59b_ingest_cells.js\"");
    let review_at = harness.find("\"62_ingest_review.js\"");
    assert!(
        core_at.is_some()
            && sim_at.is_some()
            && cells_at.is_some()
            && review_at.is_some()
            && core_at < sim_at
            && sim_at < cells_at
            && cells_at < review_at,
        "module load order: core, sim, cells, review"
    );
    require_text(&harness, "var FIXED_ISO = \"2026-03-20T12:00:00.000Z\";", "fixed ISO");
    require_text(&harness, "var FIXED_MS = new Date(FIXED_ISO).getTime();", "fixed MS");
    require_text(
        &harness,
        "var LABELS = [\"RUNTIME\", \"BUG\", \"BASELINE-OBSERVE\", \"STATIC\"];",
        "report labels",
    );
    require_text(&harness, "function stubT(key, fallback, params) {", "translation stub");
    require_text(&harness, "function makeStorage() {", "storage stub");
    require_text(&harness, "function makeDom() {", "DOM stub");
    require_text(&harness, "function FixedDate() {", "fixed Date stub");
    require_text(&harness, "FixedDate.now = function () { return FIXED_MS; };", "Date.now stub");
}

#[test]
fn ocr_harness_loads_modules_into_stubbed_sandbox() {
    let harness = suite(HARNESS);
    require_text(&harness, "function loadModules() {", "sandbox loader");
    require_text(&harness, "MODULES.forEach(function (rel) {", "iterates modules");
    require_text(
        &harness,
        "vm.runInContext(read(rel), context, { filename: rel });",
        "executes shipped module in context",
    );
    require_text(
        &harness,
        "core: win.SheetIngestCore,",
        "exports core namespace",
    );
    require_text(&harness, "sim: win.SheetIngestSim,", "exports sim namespace");
    require_text(&harness, "review: win.SheetIngestReview,", "exports review namespace");
    require_text(
        &harness,
        "SheetCore: { currentSheetId: function () { return \"ocr-sheet\"; } },",
        "fixed worksheet id stub",
    );
    require_text(&harness, "gbT: stubT,", "gbT stub");
    require_text(
        &harness,
        "setStatus: function (message, isError) {",
        "status recorder",
    );
    require_text(
        &harness,
        "statuses.push({ message: message, isError: Boolean(isError) });",
        "status captures error flag",
    );
    require_text(&harness, "rerender: function () { counters.rerender += 1; },", "rerender counter");
    require_text(&harness, "clearSelection: function () { counters.clearSelection += 1; },", "clearSelection counter");
    require_text(&harness, "selectCell: function () { counters.selectCell += 1; },", "selectCell counter");
    require_text(&harness, "state: function () { return win.SheetIngestCore.state(); },", "state accessor");
}

#[test]
fn ocr_harness_seed_and_reset_helpers_and_module_exports() {
    let harness = suite(HARNESS);
    require_text(&harness, "reset: function () {", "reset helper");
    require_text(&harness, "storage.clear();", "reset clears storage");
    require_text(&harness, "statuses.length = 0;", "reset clears statuses");
    require_text(&harness, "seed: function () {", "seed helper");
    require_text(
        &harness,
        "win.SheetIngestCore.mutate(function (target) {",
        "seed mutates state",
    );
    require_text(&harness, "win.SheetIngestSim.ensureParse(target, \"stmt\");", "seed stmt parse");
    require_text(&harness, "win.SheetIngestSim.ensureParse(target, \"inv\");", "seed inv parse");
    require_text(&harness, "module.exports = {", "harness exports");
    require_text(&harness, "MODULES: MODULES, FIXED_ISO: FIXED_ISO,", "harness exports constants");
    require_text(&harness, "loadModules: loadModules, finish: finish,", "harness exports helpers");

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
