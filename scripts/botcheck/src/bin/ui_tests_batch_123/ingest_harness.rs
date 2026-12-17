use super::support::{exists, read, require_match, require_text};

const HARNESS: &str = "botui/ui/suite/tests/webtest-sheet-ingest/00_harness.js";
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
fn ingest_harness_pins_paths_sources_sandbox_and_exports() {
    let harness = read(HARNESS);
    for token in [
        "var fs = require(\"fs\");",
        "var path = require(\"path\");",
        "var vm = require(\"vm\");",
        "var SUITE_DIR = path.resolve(__dirname, \"..\", \"..\");",
        "var MODULE_DIR = \"sheet/js/modules-sheet-advanced/\";",
        "var SOURCES = [",
        "var FIXED_ISO = \"2026-03-20T12:00:00.000Z\";",
        "var FIXED_MS = new Date(FIXED_ISO).getTime();",
        "function test(name, fn) {",
        "function assert(condition, message) {",
        "function equal(actual, expected, message) {",
        "function deep(actual, expected, message) {",
        "function uid(prefix) {",
        "function readFile(relPath) {",
        "function stubT(key, fallback, params) {",
        "function makeStorage() {",
        "function makeDom() {",
        "function FixedDate() {",
        "FixedDate.now = function () { return FIXED_MS; };",
        "function loadModules() {",
        "var sandbox = {",
        "document: dom.document,",
        "localStorage: storage,",
        "Date: FixedDate,",
        "gbT = stubT;",
        "win.localStorage = storage;",
        "win.SheetCore = { currentSheetId: function () { return \"sheet-A\"; } };",
        "win.__LOADED_SHEET = { id: \"sheet-A\" };",
        "win.addEventListener = function (name, handler) {",
        "var context = vm.createContext(sandbox);",
        "vm.runInContext(readFile(rel), context, { filename: rel });",
        "core: win.SheetIngestCore,",
        "sim: win.SheetIngestSim,",
        "preview: win.SheetIngestPreview,",
        "map: win.SheetIngestMap,",
        "review: win.SheetIngestReview,",
        "batch: win.SheetIngestBatch,",
        "policy: win.SheetIngestPolicy,",
        "boot: win.SheetIngest,",
        "trigger: trigger,",
        "fixedIso: FIXED_ISO,",
        "reset: function () { storage.clear(); },",
        "win.SheetIngestSim.ensureParse(target, \"stmt\");",
        "win.SheetIngestSim.ensureParse(target, \"inv\");",
        "var gbLog = globalThis.gbLog || { debug: function (line) { console.log(line); } };",
        "function finish() {",
        "SHEET UNSTRUCTURED INGEST \u{2014} OFFLINE TEST RESULTS (#2494)",
        "MODE: runtime (one vm sandbox; nine shipped modules, stubbed host globals) + labelled [STATIC] source checks",
        "process.exitCode = FAIL > 0 ? 1 : 0;",
        "test: test, assert: assert, equal: equal, deep: deep, uid: uid,",
        "readFile: readFile, loadModules: loadModules, finish: finish,",
        "SOURCES: SOURCES, SUITE_DIR: SUITE_DIR,",
    ] {
        require_text(&harness, token, "ingest harness contract");
    }
    for name in SOURCES {
        require_text(
            &harness,
            &format!("\"{name}\""),
            "harness lists all nine shipped modules",
        );
        let rel = format!("{MODULE_DIR}{name}");
        assert!(exists(&rel), "missing shipped ingest module {rel}");
    }
    require_match(
        &harness,
        r#"trigger\.id = "sheetIngestBtn";\s+dom\.document\.body\.appendChild\(trigger\);"#,
        "harness mounts the toolbar trigger",
    );
    require_match(
        &harness,
        r#"RESULTS\.forEach\(function \(result\) \{[\s\S]*TOTAL: " \+ \(PASS \+ FAIL\)"#,
        "harness reports per-test results and totals",
    );
}

#[test]
fn ingest_harness_sandbox_host_stubs_are_deterministic() {
    let harness = read(HARNESS);
    require_text(
        &harness,
        "var FIXED_ISO = \"2026-03-20T12:00:00.000Z\";",
        "fixed ISO timestamp",
    );
    require_text(
        &harness,
        "function stubT(key, fallback, params) {",
        "translation stub",
    );
    require_text(
        &harness,
        "out = out.split(\"{ $\" + name + \" }\").join(value).split(\"{\" + name + \"}\").join(value);",
        "stubT supports both placeholder forms",
    );
    require_text(
        &harness,
        "return { document: doc, makeNode: makeNode, all: all, documentEvents: documentEvents, windowEvents: windowEvents };",
        "DOM fixture exposes document and event maps",
    );
    require_text(
        &harness,
        "return { toISOString: function () { return FIXED_ISO; } };",
        "FixedDate returns fixed ISO",
    );
    require_text(
        &harness,
        "\"gb-sheet-ingest:\"",
        "harness keeps the workbook-scoped storage key prefix",
    );
}
