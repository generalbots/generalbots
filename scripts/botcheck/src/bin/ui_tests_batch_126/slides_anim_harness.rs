//! Port of `botui/ui/suite/tests/webtest-slides-anim/00_harness.js`.

use super::support::{ordered_all, require_text, suite};

const HARNESS: &str = "tests/webtest-slides-anim/00_harness.js";

#[test]
fn anim_harness_modules_and_dom_stubs() {
    let h = suite(HARNESS);
    require_text(&h, "\"use strict\";", "strict harness");
    require_text(&h, "var fs = require(\"fs\");", "reads files");
    require_text(&h, "var path = require(\"path\");", "resolves paths");
    require_text(&h, "var vm = require(\"vm\");", "uses vm");
    require_text(
        &h,
        "var SUITE_DIR = path.resolve(__dirname, \"..\", \"..\");",
        "suite dir",
    );
    require_text(&h, "var MODULE_RELS = [", "module list");
    ordered_all(
        &h,
        &[
            "\"slides/modules/14_anim_state.js\",",
            "\"slides/modules/15_anim_engine.js\",",
            "\"slides/modules/16b_anim_motion.js\",",
            "\"slides/modules/16c_anim_editor.js\",",
            "\"slides/modules/16_anim_timeline.js\",",
            "\"slides/modules/17_anim_transitions.js\"",
        ],
        "animation module order",
    );
    require_text(&h, "var FIXED_NOW = 1700000000000;", "fixed clock");
    for needle in [
        "function makeNode(tag, ns) {",
        "appendChild: function (child) {",
        "setAttribute: function (key, value) {",
        "getAttribute: function (key) {",
        "addEventListener: function (type, fn) {",
        "removeEventListener: function (type, fn) {",
        "querySelectorAll: function () { return []; },",
        "querySelector: function () { return null; },",
        "getBoundingClientRect: function () { return { left: 0, top: 0, width: 100, height: 100 }; },",
        "focus: function () {}",
        "function findNode(root, predicate) {",
        "function loadModules(opts) {",
        "var windowStub = {",
        "gbT: settings.gbT || function (key, fallback) { return fallback; },",
        "getSlidesPresentationId: function () { return \"harness-deck\"; },",
        "matchMedia: function () { return { matches: !!settings.matchMediaMatches }; },",
        "requestAnimationFrame: null,",
        "var sandbox = {",
        "window: windowStub,",
        "document: {",
        "var context = vm.createContext(sandbox);",
        "MODULE_RELS.forEach(function (rel) {",
        "vm.runInContext(readFile(rel), context, { filename: rel });",
        "return {",
        "A: windowStub.SlidesAnimation,",
        "E: windowStub.SlidesAnimationEngine,",
        "M: windowStub.SlidesAnimationMotion,",
        "Editor: windowStub.SlidesAnimationEditor,",
        "Timeline: windowStub.SlidesAnimationTimeline,",
        "Transitions: windowStub.SlidesAnimationTransitions,",
    ] {
        require_text(&h, needle, "animation harness contract");
    }
}

#[test]
fn anim_harness_runner_report_and_exports() {
    let h = suite(HARNESS);
    for needle in [
        "PASS++;",
        "FAIL++;",
        "function test(name, fn) {",
        "function assert(condition, msg) {",
        "function readFile(relPath) {",
        "function loadModules(opts) {",
        "function finish() {",
        "process.exitCode = FAIL > 0 ? 1 : 0;",
        "SLIDES ANIMATION/TRANSITION TIMELINE — OFFLINE TEST RESULTS",
        "\"TOTAL: \" + (PASS + FAIL)",
        "\"MODE: runtime (vm sandbox, real shipped modules, stubbed window/document/gbT)\"",
        "module.exports = {",
        "test: test,",
        "assert: assert,",
        "readFile: readFile,",
        "loadModules: loadModules,",
        "finish: finish,",
        "SUITE_DIR: SUITE_DIR,",
        "MODULE_RELS: MODULE_RELS",
    ] {
        require_text(&h, needle, "animation harness runner contract");
    }
}
