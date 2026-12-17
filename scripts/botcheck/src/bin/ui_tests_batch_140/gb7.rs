//! Port of `botui/ui/suite/tests/webtest_gb7.js`.

use super::support::{exists, find_index, read, require_text};

const WRAPPER: &str = "botui/ui/suite/tests/webtest_gb7.js";
const HARNESS: &str = "botui/ui/suite/tests/webtest-gb7/00_harness.js";

const SUBTESTS: &[&str] = &[
    "10_security",
    "20_features",
    "30_syntax",
    "40_behaviour",
    "50_issues",
    "55_sanitize_xss",
    "57_multichat_failclosed",
];

#[test]
fn gb7_entry_wires_harness_and_every_suite_module_in_order() {
    let wrapper = read(WRAPPER);
    require_text(
        &wrapper,
        "var harness = require(\"./webtest-gb7/00_harness\");",
        "gb7 wrapper loads the shared harness",
    );
    assert!(exists(HARNESS), "missing gb7 harness source");

    let harness_pos = find_index(&wrapper, "./webtest-gb7/00_harness", "harness require");
    let mut previous = harness_pos;
    for name in SUBTESTS {
        let require_line = format!("require(\"./webtest-gb7/{name}\");");
        require_text(&wrapper, &require_line, "gb7 wrapper loads its suite module");
        let path = format!("botui/ui/suite/tests/webtest-gb7/{name}.js");
        assert!(exists(&path), "missing gb7 suite module {path}");
        let at = find_index(&wrapper, &format!("./webtest-gb7/{name}"), "suite require");
        assert!(
            at > previous,
            "gb7 wrapper order changed around {name}: {at} <= {previous}"
        );
        previous = at;
    }
    let finish_at = find_index(&wrapper, "harness.finish();", "harness finish");
    assert!(finish_at > previous, "harness.finish() must follow every module");
    assert_eq!(
        wrapper.match_indices("harness.finish();").count(),
        1,
        "gb7 wrapper finishes the harness exactly once"
    );
}

#[test]
fn gb7_harness_contract_used_by_the_entry_suite() {
    let harness = read(HARNESS);
    require_text(&harness, "module.exports = {", "gb7 harness export table");
    for export in [
        "SUITE_DIR,",
        "TESTS_DIR,",
        "test,",
        "assert,",
        "readFile,",
        "fileExists,",
        "featureFiles,",
        "allJsFiles,",
        "loadScript,",
        "memoryStorage,",
        "finish,",
    ] {
        require_text(&harness, export, "gb7 harness export required by subtests");
    }
    require_text(&harness, "function finish()", "gb7 harness finish helper");
    require_text(
        &harness,
        "Promise.all(PENDING).then(report);",
        "async subtests are awaited by finish",
    );
    require_text(
        &harness,
        "process.exit(FAIL > 0 ? 1 : 0);",
        "gb7 harness fails the process when any subtest fails",
    );
    require_text(
        &harness,
        "function readFile(relPath)",
        "gb7 harness source reader",
    );
    require_text(
        &harness,
        "function assert(condition, msg)",
        "gb7 harness assertion helper",
    );
}
