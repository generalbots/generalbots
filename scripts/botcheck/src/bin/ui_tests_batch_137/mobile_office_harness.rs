//! Rust port of botui/ui/suite/tests/webtest-ui-mobile-office/00_harness.js.
//! The harness defines the runner, assertion helpers, file/VM readers and the
//! final report contract; runtime VM execution is outside this Rust port.

use super::support::{require_text, suite};
use std::path::PathBuf;

const HARNESS: &str = "tests/webtest-ui-mobile-office/00_harness.js";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Status {
    Pass,
    Fail,
}

struct ResultEntry {
    name: String,
    kind: &'static str,
    status: Status,
}

#[derive(Default)]
struct Report {
    pass: usize,
    fail: usize,
    results: Vec<ResultEntry>,
}

impl Report {
    fn record<F: FnOnce() -> Result<(), String>>(&mut self, name: &str, kind: &'static str, f: F) {
        match f() {
            Ok(()) => {
                self.pass += 1;
                self.results.push(ResultEntry {
                    name: name.to_string(),
                    kind,
                    status: Status::Pass,
                });
            }
            Err(error) => {
                self.fail += 1;
                self.results.push(ResultEntry {
                    name: format!("{name} — {error}"),
                    kind,
                    status: Status::Fail,
                });
            }
        }
    }

    fn count(&self, kind: &str) -> usize {
        self.results
            .iter()
            .filter(|entry| entry.kind == kind && entry.status == Status::Pass)
            .count()
    }

    fn exit_code(&self) -> i32 {
        if self.fail > 0 {
            1
        } else {
            0
        }
    }
}

#[test]
fn mobile_office_harness_constants_and_paths() {
    let source = suite(HARNESS);
    for needle in [
        "var fs = require(\"fs\");",
        "var path = require(\"path\");",
        "var vm = require(\"vm\");",
        "var SUITE_DIR = path.resolve(__dirname, \"..\", \"..\");",
        "var REPO_DIR = path.resolve(__dirname, \"..\", \"..\", \"..\", \"..\", \"..\");",
        "var PASS = 0;",
        "var FAIL = 0;",
        "var RESULTS = [];",
    ] {
        require_text(&source, needle, "mobile-office harness constant");
    }
    let root = super::support::repo_root();
    assert_eq!(
        normalized_tail(&root.join("botui/ui/suite/tests/webtest-ui-mobile-office/../..")),
        normalized_tail(&root.join("botui/ui/suite")),
        "SUITE_DIR maps to botui/ui/suite"
    );
    assert_eq!(
        normalized_tail(
            &root.join("botui/ui/suite/tests/webtest-ui-mobile-office/../../../../../")
        ),
        normalized_tail(&root),
        "REPO_DIR maps to repository root"
    );
}

#[test]
fn mobile_office_harness_runner_helpers_and_finish_contract() {
    let source = suite(HARNESS);
    for needle in [
        "function record(name, kind, fn) {",
        "function test(name, fn) { record(name, \"RUNTIME\", fn); }",
        "function staticTest(name, fn) { record(\"[STATIC] \" + name, \"STATIC\", fn); }",
        "function knownBug(name, fn) { record(\"KNOWN BUG — \" + name, \"KNOWN BUG\", fn); }",
        "function assert(condition, msg) {",
        "function assertEqual(actual, expected, msg) {",
        "throw new Error((msg || \"values differ\") + \" :: <\" + actual + \"> != <\" + expected + \">\");",
        "function readFile(relPath) {",
        "function readRepo(relPath) {",
        "function fileExists(relPath) {",
        "function sourceHas(relPath, pattern, msg) {",
        "function sourceLacks(relPath, pattern, msg) {",
        "function loadModules(relPaths, sandbox) {",
        "var context = vm.createContext(sandbox);",
        "vm.runInContext(readFile(relPath), context, { filename: relPath });",
        "function note(line) {",
        "function finish() {",
        "console.log(\"MOBILE OFFICE (#2515) — OFFLINE TEST RESULTS\");",
        "process.exitCode = FAIL > 0 ? 1 : 0;",
    ] {
        require_text(&source, needle, "mobile-office harness helper");
    }
    let mut report = Report::default();
    report.record("runtime ok", "RUNTIME", || Ok(()));
    report.record("static ok", "STATIC", || Ok(()));
    report.record("bug noted", "KNOWN BUG", || Ok(()));
    report.record("runtime fail", "RUNTIME", || Err("boom".to_string()));
    assert_eq!(report.pass, 3, "passing records");
    assert_eq!(report.fail, 1, "failing records");
    assert_eq!(report.count("RUNTIME"), 1, "runtime pass count");
    assert_eq!(report.count("STATIC"), 1, "static pass count");
    assert_eq!(report.count("KNOWN BUG"), 1, "known bug pass count");
    assert_eq!(report.exit_code(), 1, "failures set non-zero exit code");
}

#[test]
fn mobile_office_harness_exports_full_surface() {
    let source = suite(HARNESS);
    require_text(&source, "module.exports = {", "harness exports block");
    for export in [
        "fs: fs,",
        "path: path,",
        "vm: vm,",
        "SUITE_DIR: SUITE_DIR,",
        "REPO_DIR: REPO_DIR,",
        "test: test,",
        "staticTest: staticTest,",
        "knownBug: knownBug,",
        "assert: assert,",
        "assertEqual: assertEqual,",
        "readFile: readFile,",
        "readRepo: readRepo,",
        "fileExists: fileExists,",
        "sourceHas: sourceHas,",
        "sourceLacks: sourceLacks,",
        "loadModules: loadModules,",
        "note: note,",
        "finish: finish,",
    ] {
        require_text(&source, export, "mobile-office harness export");
    }
}

fn normalized_tail(path: &PathBuf) -> String {
    let text = path.to_string_lossy();
    let mut parts = Vec::new();
    for part in text.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                let _ = parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
}
