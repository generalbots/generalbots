//! Rust port of botui/ui/suite/tests/webtest-slides-diagram/00_harness.js.
//! Four-module load order, sandbox stubs, loadModules exports and reporting.

use super::support::{ordered_all, require_all, require_text, suite};

const HARNESS: &str = "tests/webtest-slides-diagram/00_harness.js";
const PREFIX: &str = "slides/modules/";

pub const MODULES: &[&str] = &[
    "31_diag_presets.js",
    "32_diag_icons.js",
    "33_diag_flow.js",
    "34_diag_org.js",
];

pub fn module(name: &str) -> String {
    suite(&format!("{PREFIX}{name}"))
}

#[test]
fn diagram_harness_loads_four_shipped_modules_in_order() {
    let h = suite(HARNESS);
    require_all(
        &h,
        &[
            "var fs = require(\"fs\");",
            "var path = require(\"path\");",
            "var vm = require(\"vm\");",
            "var SUITE_DIR = path.resolve(__dirname, \"..\", \"..\");",
            "var MODULE_RELS = [",
            "function loadModules() {",
            "var context = vm.createContext(sandbox);",
            "MODULE_RELS.forEach(function (rel) {",
            "vm.runInContext(readFile(rel), context, { filename: rel });",
        ],
        "diagram harness loader contract",
    );
    assert_eq!(MODULES.len(), 4, "expected four shipped diagram modules");
    for name in MODULES {
        require_text(&h, &format!("  \"slides/modules/{name}\""), "harness MODULE_RELS entry");
        let source = module(name);
        require_text(&source, "\"use strict\";", "strict diagram module");
        assert!(!source.is_empty(), "shipped diagram module is non-empty: {name}");
    }
    ordered_all(
        &h,
        &[
            "\"slides/modules/31_diag_presets.js\",",
            "\"slides/modules/32_diag_icons.js\",",
            "\"slides/modules/33_diag_flow.js\",",
            "\"slides/modules/34_diag_org.js\"",
        ],
        "diagram module load order",
    );
    require_all(
        &module("31_diag_presets.js"),
        &["var SD_PRESETS = [", "var SDPresets = {", "NODE_W: 150,", "NODE_H: 68,", "ORIGIN_X: 40,", "ORIGIN_Y: 56,"],
        "diagram presets namespace",
    );
    require_all(
        &module("32_diag_icons.js"),
        &["var SD_ICONS = [", "var SDIcons = {", "all: function () {", "search: function (query) {"],
        "diagram icons namespace",
    );
    require_all(
        &module("33_diag_flow.js"),
        &["var SDFlow = {", "PORTS: [\"n\", \"e\", \"s\", \"w\"],", "portPoint: function (node, port) {", "recompute: function (diagram) {"],
        "diagram flow namespace",
    );
    require_all(
        &module("34_diag_org.js"),
        &["var SDOrg = {", "separatorOf: function (line) {", "csvLine: function (line, separator) {", "build: function (text) {"],
        "diagram org namespace",
    );
}

#[test]
fn diagram_harness_sandbox_stubs_and_progress_report() {
    let h = suite(HARNESS);
    require_all(
        &h,
        &[
            "var uid = 0;",
            "var sandbox = {",
            "console: { warn: function () {}, log: function () {} },",
            "SLIDE_W: 960,",
            "SLIDE_H: 540,",
            "sdT: function (key, fallback) { return fallback; },",
            "sdUid: function (prefix) { uid += 1; return prefix + \"_\" + uid; },",
            "GBSlidesDiagrams: { slideIndex: function () { return 0; } },",
            "window: {",
            "gbT: function (key, fallback) { return fallback; }",
            "document: {}",
            "var PASS = 0;",
            "var FAIL = 0;",
            "var RESULTS = [];",
            "function test(name, fn) {",
            "if (!condition) throw new Error(msg || \"Assertion failed\");",
            "function readFile(relPath) {",
            "SLIDES DIAGRAM/FLOWCHART — OFFLINE TEST RESULTS",
            "process.exitCode = FAIL > 0 ? 1 : 0;",
        ],
        "diagram harness sandbox/report contract",
    );
}

#[test]
fn diagram_harness_load_modules_return_exports() {
    let h = suite(HARNESS);
    require_all(
        &h,
        &[
            "function finish() {",
            "report();",
            "presets: sandbox.SDPresets,",
            "presetDefs: sandbox.SD_PRESETS,",
            "icons: sandbox.SDIcons,",
            "iconDefs: sandbox.SD_ICONS,",
            "flow: sandbox.SDFlow,",
            "org: sandbox.SDOrg,",
            "resetUid: function () { uid = 0; },",
            "source: function (rel) { return readFile(rel); }",
        ],
        "diagram harness loadModules exports",
    );
    ordered_all(
        &h,
        &[
            "module.exports = {",
            "test: test,",
            "assert: assert,",
            "readFile: readFile,",
            "loadModules: loadModules,",
            "finish: finish,",
            "SUITE_DIR: SUITE_DIR,",
            "MODULE_RELS: MODULE_RELS",
        ],
        "diagram harness module exports",
    );
}
