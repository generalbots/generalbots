//! Rust port of botui/ui/suite/tests/webtest-ui-intake/00_harness.js.
//! Covers the harness constants, path resolution, helpers, runner and exports.

use super::support::{exists, line_of, require_text, suite};
use std::path::PathBuf;

const HARNESS: &str = "tests/webtest-ui-intake/00_harness.js";

#[test]
fn intake_harness_constants_and_source_paths_resolve() {
    let source = suite(HARNESS);
    for needle in [
        "var SUITE_DIR = path.resolve(__dirname, \"..\", \"..\");",
        "var UI_DIR = path.resolve(SUITE_DIR, \"..\");",
        "var REPO_ROOT = path.resolve(UI_DIR, \"..\", \"..\");",
        "var LOCALES = [\"en\", \"pt-BR\", \"es\", \"fr\", \"de\", \"ja\", \"ko\", \"zh-CN\"];",
        "var DRIVE_HTML = \"drive/drive.html\";",
        "var DRIVE_EVENTS = \"drive/modules/07_events.js\";",
        "var MANIFEST = \"manifest.webmanifest\";",
        "var SERVICE_WORKER = \"sw.js\";",
        "var SHARE_PAGE = \"drive/share-intake.html\";",
        "var CHAT_HTML = \"partials/chat.html\";",
        "var DESKTOP_HTML = \"desktop.html\";",
        "var SW_REGISTRATION = \"desktop-inline/05_offline_shell.js\";",
    ] {
        require_text(&source, needle, "intake harness constant");
    }
    let suite_path = normalized_tail(
        &super::support::repo_root()
            .join("botui/ui/suite/tests/webtest-ui-intake/../.."),
    );
    assert_eq!(
        suite_path,
        normalized_tail(&super::support::repo_root().join("botui/ui/suite")),
        "SUITE_DIR resolves to botui/ui/suite"
    );
    assert_eq!(
        normalized_tail(&super::support::repo_root().join("botui/ui/suite/..")),
        normalized_tail(&super::support::repo_root().join("botui/ui")),
        "UI_DIR resolves to botui/ui"
    );
    assert_eq!(
        normalized_tail(&super::support::repo_root().join("botui/ui/../..")),
        normalized_tail(&super::support::repo_root()),
        "REPO_ROOT resolves to repository root"
    );
    for rel in [
        "botui/ui/suite/drive/drive.html",
        "botui/ui/suite/drive/modules/07_events.js",
        "botui/ui/manifest.webmanifest",
        "botui/ui/sw.js",
        "botui/ui/suite/drive/share-intake.html",
        "botui/ui/suite/partials/chat.html",
        "botui/ui/suite/desktop.html",
        "botui/ui/suite/desktop-inline/05_offline_shell.js",
    ] {
        assert!(exists(rel), "harness target exists: {rel}");
    }
}

#[test]
fn intake_harness_file_readers_and_helper_contracts() {
    let source = suite(HARNESS);
    for needle in [
        "function read(absolute) {",
        "function suiteFile(relative) {",
        "function uiFile(relative) {",
        "function repoFile(relative) {",
        "function localeFile(locale, relative) {",
        "return read(path.join(SUITE_DIR, relative));",
        "return read(path.join(UI_DIR, relative));",
        "return read(path.join(REPO_ROOT, relative));",
        "return read(path.join(REPO_ROOT, \"botlib\", \"locales\", locale, relative));",
        "function record(name, kind, fn) {",
        "function test(name, fn) { record(\"[OBSERVE] \" + name, \"OBSERVE\", fn); }",
        "function baseline(name, fn) { record(\"[BASELINE-OBSERVE] \" + name, \"BASELINE-OBSERVE\", fn); }",
        "function staticTest(name, fn) { record(\"[STATIC] \" + name, \"STATIC\", fn); }",
        "function knownBug(name, fn) { record(\"KNOWN BUG — \" + name, \"KNOWN BUG\", fn); }",
        "function gap(code, criterion, why) {",
        "function assert(condition, message) {",
        "function equal(actual, expected, message) {",
        "function includes(haystack, needle, message) {",
        "function lineOf(text, index) {",
        "return text.slice(0, index).split(\"\\n\").length;",
        "function finish() {",
        "gbLog.debug(\"MOBILE INTAKE — OFFLINE STATIC AUDIT RESULTS (#2510)\");",
        "process.exitCode = FAIL > 0 ? 1 : 0;",
    ] {
        require_text(&source, needle, "intake harness helper");
    }
    // Pure-Rust mirror of lineOf on a short multi-line sample.
    let sample = "alpha\nbeta\ngamma";
    let gamma_at = match sample.find("gamma") {
        Some(at) => at,
        None => 0,
    };
    assert_eq!(line_of(sample, gamma_at), 3, "lineOf counts one-based lines");
    assert_eq!(line_of(sample, 0), 1, "lineOf first line");
}

#[test]
fn intake_harness_exports_the_full_public_surface() {
    let source = suite(HARNESS);
    require_text(&source, "module.exports = {", "harness export block");
    for export in [
        "SUITE_DIR: SUITE_DIR,",
        "UI_DIR: UI_DIR,",
        "REPO_ROOT: REPO_ROOT,",
        "LOCALES: LOCALES,",
        "DRIVE_HTML: DRIVE_HTML,",
        "DRIVE_EVENTS: DRIVE_EVENTS,",
        "MANIFEST: MANIFEST,",
        "SERVICE_WORKER: SERVICE_WORKER,",
        "SHARE_PAGE: SHARE_PAGE,",
        "CHAT_HTML: CHAT_HTML,",
        "DESKTOP_HTML: DESKTOP_HTML,",
        "SW_REGISTRATION: SW_REGISTRATION,",
        "suiteFile: suiteFile,",
        "uiFile: uiFile,",
        "repoFile: repoFile,",
        "localeFile: localeFile,",
        "test: test,",
        "baseline: baseline,",
        "staticTest: staticTest,",
        "knownBug: knownBug,",
        "gap: gap,",
        "assert: assert,",
        "equal: equal,",
        "includes: includes,",
        "lineOf: lineOf,",
        "note: note,",
        "finish: finish,",
    ] {
        require_text(&source, export, "harness export");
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
