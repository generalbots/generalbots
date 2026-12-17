//! Rust guard for botui/ui/suite/tests/webtest-office-search/00_harness.js.
//! The JS file is a fixture harness with no assertions of its own; this module
//! pins the harness API and result semantics consumed by the search suites.

use super::support::{read, require_match, require_text};

const HARNESS: &str = "botui/ui/suite/tests/webtest-office-search/00_harness.js";

#[test]
fn office_search_harness_exports_full_helper_surface() {
    let src = read(HARNESS);
    require_text(&src, "module.exports = {", "module export block");
    for exported in [
        "fs: fs",
        "path: path",
        "vm: vm",
        "SUITE_DIR: SUITE_DIR",
        "REPO_DIR: REPO_DIR",
        "test: test",
        "staticTest: staticTest",
        "knownBug: knownBug",
        "assert: assert",
        "assertEqual: assertEqual",
        "readFile: readFile",
        "readRepo: readRepo",
        "fileExists: fileExists",
        "repoFileExists: repoFileExists",
        "sourceHas: sourceHas",
        "sourceLacks: sourceLacks",
        "repoSourceHas: repoSourceHas",
        "repoSourceLacks: repoSourceLacks",
        "loadModules: loadModules",
        "note: note",
        "finish: finish",
    ] {
        require_text(&src, exported, "harness export");
    }
}

#[test]
fn office_search_harness_records_kinds_and_failure_exit() {
    let src = read(HARNESS);
    require_text(
        &src,
        r#"function test(name, fn) { record(name, "RUNTIME", fn); }"#,
        "runtime test wrapper",
    );
    require_text(
        &src,
        r#"function staticTest(name, fn) { record("[STATIC] " + name, "STATIC", fn); }"#,
        "static wrapper prefixes name",
    );
    require_text(
        &src,
        r#"function knownBug(name, fn) { record("KNOWN BUG — " + name, "KNOWN BUG", fn); }"#,
        "known bug wrapper prefixes name",
    );
    require_text(&src, "PASS++;", "pass counter increments");
    require_text(&src, "FAIL++;", "fail counter increments");
    require_text(
        &src,
        "process.exitCode = FAIL > 0 ? 1 : 0;",
        "failures produce nonzero exit code",
    );
    require_text(&src, "function loadModules(relPaths, sandbox)", "VM loader");
    require_text(&src, "vm.createContext(sandbox)", "isolated VM context");
    require_match(
        &src,
        r"knownBug.*KNOWN BUG —",
        "documented known-bug marker",
    );
}
