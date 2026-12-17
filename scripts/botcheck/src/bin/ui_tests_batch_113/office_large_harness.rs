use super::support::{find_index, read, require_text};

const RUNNER: &str = "botui/ui/suite/tests/webtest-office-large.js";
const HARNESS: &str = "botui/ui/suite/tests/webtest-office-large/00_harness.js";

#[test]
fn office_large_runner_requires_matrix_docs_and_finishes() {
    let runner = read(RUNNER);
    require_text(
        &runner,
        "var harness = require(\"./webtest-office-large/00_harness\");",
        "runner loads the shared harness",
    );
    let modules = [
        "require(\"./webtest-office-large/01_matrix\");",
        "require(\"./webtest-office-large/10_docs\");",
        "require(\"./webtest-office-large/11_sheet\");",
        "require(\"./webtest-office-large/12_slides\");",
        "require(\"./webtest-office-large/20_vm\");",
        "require(\"./webtest-office-large/30_complete\");",
    ];
    let mut previous = find_index(
        &runner,
        "var harness = require(\"./webtest-office-large/00_harness\");",
        "runner harness import",
    );
    for module in modules {
        let at = find_index(&runner, module, "runner module require");
        assert!(
            at > previous,
            "runner must require {module} after the previous module"
        );
        previous = at;
    }
    let finish_at = find_index(&runner, "harness.finish();", "runner finish call");
    assert!(
        finish_at > previous,
        "runner calls harness.finish() after every module"
    );
}

#[test]
fn office_large_harness_exports_assertions_and_anchors() {
    let harness = read(HARNESS);
    assert!(
        harness.len() > 4000,
        "non-vacuity: 00_harness.js is the shared audit harness"
    );
    for needle in [
        "function assert(condition, msg) {",
        "function equal(actual, ",
        "function exists(relPath) {",
        "function src(relPath) {",
        "function findLine(relPath, pattern) {",
        "function ref(evidence) {",
        "function countLines(relPath, pattern) {",
        "function record(kind, name, detail) {",
        "function matrixCell(app, capability, status, verify, evidence, note) {",
        "function loadModules(relPaths, sandbox) {",
        "function runtime(name, fn) {",
        "function finish() {",
    ] {
        require_text(&harness, needle, "harness helper definition");
    }
    for needle in [
        "module.exports = {",
        "findLine: findLine, ref: ref, countLines: countLines,",
        "matrixCell: matrixCell, loadModules: loadModules, runtime: runtime,",
        "finish: finish,",
        "matrix: function () { return MATRIX.slice(); },",
        "counts: function () { return { PASS: PASS, GAP: GAP, FAIL: FAIL }; }",
        "process.exitCode = FAIL > 0 ? 1 : 0;",
        "FAIL = stale evidence anchor or broken probe; must be fixed before trusting this audit.",
        "GAP = determinate missing capability with a file:line anchor; does not fail the run.",
    ] {
        require_text(&harness, needle, "harness export or outcome rule");
    }
}
