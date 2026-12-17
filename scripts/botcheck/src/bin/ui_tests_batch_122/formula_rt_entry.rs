//! Rust port of botui/ui/suite/tests/webtest-sheet-formula-rt.js.
//! Entry-point wiring for the harness and three round-trip suites.

use super::support::{exists, find_index, require_text, suite};

const ENTRY: &str = "tests/webtest-sheet-formula-rt.js";
const HARNESS: &str = "tests/webtest-sheet-formula-rt/00_harness.js";
const ROUNDTRIP: &str = "tests/webtest-sheet-formula-rt/10_roundtrip.js";
const ERRORS: &str = "tests/webtest-sheet-formula-rt/20_errors_persistence.js";
const SEMANTICS: &str = "tests/webtest-sheet-formula-rt/30_formula_semantics.js";

#[test]
fn formula_rt_entry_loads_harness_and_three_suites_in_order() {
    let entry = suite(ENTRY);
    require_text(&entry, "\"use strict\";", "strict entry");
    require_text(
        &entry,
        "var harness = require(\"./webtest-sheet-formula-rt/00_harness\");",
        "entry loads shared harness",
    );
    require_text(
        &entry,
        "require(\"./webtest-sheet-formula-rt/10_roundtrip\");",
        "entry loads round-trip suite",
    );
    require_text(
        &entry,
        "require(\"./webtest-sheet-formula-rt/20_errors_persistence\");",
        "entry loads errors/persistence suite",
    );
    require_text(
        &entry,
        "require(\"./webtest-sheet-formula-rt/30_formula_semantics\");",
        "entry loads formula semantics suite",
    );
    require_text(&entry, "harness.finish();", "entry finishes harness");

    let harness_at = find_index(&entry, "00_harness", "harness require");
    let roundtrip_at = find_index(&entry, "10_roundtrip", "roundtrip require");
    let errors_at = find_index(&entry, "20_errors_persistence", "errors require");
    let semantics_at = find_index(&entry, "30_formula_semantics", "semantics require");
    let finish_at = find_index(&entry, "harness.finish();", "finish call");
    assert!(harness_at < roundtrip_at, "harness must load before suites");
    assert!(roundtrip_at < errors_at, "roundtrip before errors/persistence");
    assert!(errors_at < semantics_at, "errors/persistence before semantics");
    assert!(semantics_at < finish_at, "finish runs after all suites register");

    for rel in [
        "botui/ui/suite/tests/webtest-sheet-formula-rt.js",
        "botui/ui/suite/tests/webtest-sheet-formula-rt/00_harness.js",
        "botui/ui/suite/tests/webtest-sheet-formula-rt/10_roundtrip.js",
        "botui/ui/suite/tests/webtest-sheet-formula-rt/20_errors_persistence.js",
        "botui/ui/suite/tests/webtest-sheet-formula-rt/30_formula_semantics.js",
    ] {
        assert!(exists(rel), "mapped JavaScript test must exist: {rel}");
    }
    for rel in [HARNESS, ROUNDTRIP, ERRORS, SEMANTICS] {
        assert!(!suite(rel).is_empty(), "mapped suite is non-empty: {rel}");
    }
}
