//! Rust port of botui/ui/suite/tests/webtest-slides-delivery/00_harness.js.
//! Eight-module load order, sandbox stubs, reset hooks and exports.

use super::support::{ordered_all, require_all, require_text, suite};

const HARNESS: &str = "tests/webtest-slides-delivery/00_harness.js";
const PREFIX: &str = "slides/modules/";

pub const MODULES: &[&str] = &[
    "51_delivery_state.js",
    "52_delivery_console.js",
    "53_delivery_shows.js",
    "54_delivery_sections.js",
    "55_delivery_captions.js",
    "56_delivery_rehearsal.js",
    "57_delivery_handouts.js",
    "58_delivery_recording.js",
];

pub fn module(name: &str) -> String {
    suite(&format!("{PREFIX}{name}"))
}

#[test]
fn delivery_harness_loads_eight_shipped_modules_in_order() {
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
            "var D = windowStub.GBSlidesDelivery;",
        ],
        "delivery harness loader contract",
    );
    assert_eq!(MODULES.len(), 8, "expected eight shipped delivery modules");
    for name in MODULES {
        require_text(&h, &format!("  \"slides/modules/{name}\""), "harness MODULE_RELS entry");
        let source = module(name);
        require_text(&source, "\"use strict\";", "strict delivery module");
        assert!(!source.is_empty(), "shipped delivery module is non-empty: {name}");
    }
    ordered_all(
        &h,
        &[
            "\"slides/modules/51_delivery_state.js\",",
            "\"slides/modules/52_delivery_console.js\",",
            "\"slides/modules/53_delivery_shows.js\",",
            "\"slides/modules/54_delivery_sections.js\",",
            "\"slides/modules/55_delivery_captions.js\",",
            "\"slides/modules/56_delivery_rehearsal.js\",",
            "\"slides/modules/57_delivery_handouts.js\",",
            "\"slides/modules/58_delivery_recording.js\"",
        ],
        "delivery module load order",
    );
}

#[test]
fn delivery_harness_sandbox_element_and_document_stubs() {
    let h = suite(HARNESS);
    require_all(
        &h,
        &[
            "var clock = 0;",
            "var uid = 0;",
            "var store = {};",
            "var tickerId = 0;",
            "function element(tag) {",
            "tagName: String(tag || \"\").toUpperCase(),",
            "setAttribute: function (name, value) {",
            "el.attributes[name] = String(value);",
            "if (name === \"id\") el.id = String(value);",
            "getAttribute: function (name) {",
            "appendChild: function (child) {",
            "removeChild: function (child) {",
            "addEventListener: function () {},",
            "removeEventListener: function () {},",
            "querySelector: function () { return null; },",
            "querySelectorAll: function () { return []; },",
            "focus: function () {}",
            "var body = element(\"body\");",
            "if (child.id) byId[child.id] = child;",
            "if (child.id) delete byId[child.id];",
            "var documentStub = {",
            "body: body,",
            "head: element(\"head\"),",
            "activeElement: null,",
            "createElement: function (tag) { return element(tag); },",
            "getElementById: function (id) { return byId[id] || null; },",
            "querySelectorAll: function () { return []; },",
            "addEventListener: function () {},",
            "removeEventListener: function () {}",
        ],
        "delivery harness DOM stub contract",
    );
    require_all(
        &h,
        &[
            "var windowStub = {",
            "gbT: function (key, fallback) { return fallback; },",
            "getSlidesPresentationId: function () { return \"demo-deck\"; },",
            "localStorage: {",
            "getItem: function (key) {",
            "setItem: function (key, value) { store[key] = String(value); },",
            "removeItem: function (key) { delete store[key]; }",
            "setInterval: function () { tickerId += 1; return tickerId; },",
            "clearInterval: function () {}",
            "console: { warn: function () {}, log: function () {} },",
            "Date: { now: function () { return clock; } },",
            "window: windowStub,",
            "document: documentStub",
        ],
        "delivery harness window/clock stub contract",
    );
}

#[test]
fn delivery_harness_hooks_reset_storage_and_exports() {
    let h = suite(HARNESS);
    require_all(
        &h,
        &[
            "D.uid = function (prefix) { uid += 1; return (prefix || \"delivery\") + \"_\" + uid; };",
            "D.slideCount = function () { return state.slideCount; };",
            "D.currentSlide = function () { return state.current; };",
            "D.jump = function (index) {",
            "state.jumps.push(index);",
            "D.status = function (key, fallback, params) {",
            "state.statuses.push({ key: key, fallback: fallback, params: params });",
            "D.console.render = function () { state.renderCalls += 1; };",
            "if (D.recording.isActive()) D.recording.stop();",
            "D.console.pause();",
            "D.console.reset();",
            "D.rehearsal.pause();",
            "D.rehearsal.reset();",
            "store = {};",
            "uid = 0;",
            "state.jumps = [];",
            "state.statuses = [];",
            "state.renderCalls = 0;",
            "setClock: function (ms) { clock = ms; },",
            "advanceClock: function (ms) { clock += ms; },",
            "source: function (rel) { return readFile(rel); },",
            "raw: function () {",
            "setRaw: function (text) { store[D.storeKey()] = text; }",
            "SLIDES DELIVERY — OFFLINE TEST RESULTS",
            "process.exitCode = FAIL > 0 ? 1 : 0;",
        ],
        "delivery harness hook/reset contract",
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
        "delivery harness exports",
    );
}
