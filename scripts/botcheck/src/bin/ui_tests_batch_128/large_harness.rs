use super::support::{require_all, require_text, suite};

const HARNESS: &str = "tests/webtest-slides-large/00_harness.js";

#[test]
fn large_harness_paths_readers_and_result_state() {
    let h = suite(HARNESS);
    require_text(&h, "\"use strict\";", "strict harness");
    require_all(
        &h,
        &[
            "var fs = require(\"fs\");",
            "var path = require(\"path\");",
            "var vm = require(\"vm\");",
            "var REPO_DIR = path.resolve(__dirname, \"..\", \"..\", \"..\", \"..\", \"..\");",
            "var SUITE_DIR = path.resolve(__dirname, \"..\", \"..\");",
            "var PASS = 0;",
            "var FAIL = 0;",
            "var RESULTS = [];",
            "function readFile(relPath) {",
            "return fs.readFileSync(path.join(SUITE_DIR, relPath), \"utf8\");",
            "function readRepo(relPath) {",
            "return fs.readFileSync(path.join(REPO_DIR, relPath), \"utf8\");",
            "function fileExists(relPath) {",
            "return fs.existsSync(path.join(REPO_DIR, relPath));",
        ],
        "large harness path and reader contract",
    );
}

#[test]
fn large_harness_assertions_and_module_loader_contract() {
    let h = suite(HARNESS);
    require_all(
        &h,
        &[
            "function test(name, fn) {",
            "function assert(condition, msg) {",
            "function assertEqual(actual, expected, msg) {",
            "throw new Error((msg || \"values differ\") + \" :: <\" + actual + \"> != <\" + expected + \">\");",
            "function deepEqual(a, b) {",
            "return JSON.stringify(a) === JSON.stringify(b);",
            "function loadModules(relPaths, sandbox) {",
            "var context = vm.createContext(sandbox);",
            "relPaths.forEach(function (relPath) {",
            "vm.runInContext(readFile(relPath), context, { filename: relPath });",
            "function note(text) {",
            "RESULTS.push({ name: \"[NOTE] \" + text, status: \"NOTE\" });",
        ],
        "large harness assertions and loader",
    );
}

#[test]
fn large_harness_report_finish_and_exports_contract() {
    let h = suite(HARNESS);
    require_all(
        &h,
        &[
            "function report() {",
            "console.log(\"SLIDES LARGE .PPTX LOAD PATH STATIC AUDIT (#2529)\");",
            "RESULTS.forEach(function (result) {",
            "console.log(\"TOTAL: \" + (PASS + FAIL) + \" | PASS: \" + PASS + \" | FAIL: \" + FAIL);",
            "process.exitCode = FAIL > 0 ? 1 : 0;",
            "function finish() {",
            "report();",
            "module.exports = {",
            "fs,",
            "path,",
            "vm,",
            "REPO_DIR,",
            "SUITE_DIR,",
            "test,",
            "assert,",
            "assertEqual,",
            "readFile,",
            "readRepo,",
            "fileExists,",
            "deepEqual,",
            "loadModules,",
            "note,",
            "finish,",
        ],
        "large harness report and exports",
    );
}
