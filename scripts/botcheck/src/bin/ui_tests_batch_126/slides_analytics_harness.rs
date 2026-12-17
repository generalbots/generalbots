//! Port of `botui/ui/suite/tests/webtest-slides-analytics/00_harness.js`.

use super::support::{ordered_all, require_text, suite};

const HARNESS: &str = "tests/webtest-slides-analytics/00_harness.js";

#[test]
fn analytics_harness_modules_and_loader_contract() {
    let h = suite(HARNESS);
    require_text(&h, "\"use strict\";", "strict harness");
    require_text(&h, "var fs = require(\"fs\");", "harness reads files");
    require_text(&h, "var path = require(\"path\");", "harness resolves paths");
    require_text(&h, "var vm = require(\"vm\");", "harness loads scripts in vm");
    require_text(
        &h,
        "var SUITE_DIR = path.resolve(__dirname, \"..\", \"..\");",
        "suite dir",
    );
    require_text(&h, "var ANALYTICS_MODULES = [", "module list");
    ordered_all(
        &h,
        &[
            "\"slides/modules/66_analytics_state.js\",",
            "\"slides/modules/67_analytics_compute.js\",",
            "\"slides/modules/68_analytics_qa.js\",",
            "\"slides/modules/69_analytics_polls.js\"",
        ],
        "analytics module order",
    );
    require_text(&h, "function test(name, fn) {", "test runner registered");
    require_text(&h, "function assert(condition, msg) {", "assert helper");
    require_text(&h, "function readFile(relPath) {", "readFile helper");
    require_text(&h, "function loadAnalytics() {", "loadAnalytics helper");
    require_text(
        &h,
        "var sandbox = { window: {}, document: {}, console: { warn: function () {} } };",
        "sandbox stubs",
    );
    require_text(
        &h,
        "sandbox.window.gbT = function (key, fallback) { return fallback; };",
        "gbT fallback stub",
    );
    require_text(&h, "var context = vm.createContext(sandbox);", "sandbox context");
    require_text(&h, "ANALYTICS_MODULES.forEach(function (rel) {", "module loop");
    require_text(
        &h,
        "vm.runInContext(readFile(rel), context, { filename: rel });",
        "modules executed in vm",
    );
    require_text(&h, "return sandbox.window.GBSlidesAnalytics;", "returns namespace");
}

#[test]
fn analytics_harness_assertions_report_and_exports() {
    let h = suite(HARNESS);
    for needle in [
        "PASS++;",
        "FAIL++;",
        "RESULTS.push({ name: name, status: \"PASS\" });",
        "RESULTS.push({ name: name, status: \"FAIL\", error: e.message });",
        "function finish() {",
        "process.exitCode = FAIL > 0 ? 1 : 0;",
        "SLIDES ANALYTICS — OFFLINE TEST RESULTS (#2489)",
        "\"TOTAL: \" + (PASS + FAIL)",
        "\"MODE: runtime (vm sandbox; stubbed window/document/gbT) + labelled static source checks\"",
        "module.exports = {",
        "test: test,",
        "assert: assert,",
        "readFile: readFile,",
        "loadAnalytics: loadAnalytics,",
        "finish: finish,",
        "SUITE_DIR: SUITE_DIR,",
        "ANALYTICS_MODULES: ANALYTICS_MODULES,",
    ] {
        require_text(&h, needle, "analytics harness contract");
    }
}
