//! Rust port of botui/ui/suite/tests/webtest-test-floor.js.
//! The entry script loads the shared test-floor harness, loads 10_measure.js
//! and 20_criteria.js, and calls finish(). Those two body files are pending.txt
//! lines 1017-1019, outside batch 131; this port pins the entry contract.

use super::support::{exists, find_index, require_text, suite};

const ENTRY: &str = "tests/webtest-test-floor.js";
const HARNESS: &str = "tests/webtest-test-floor/00_harness.js";
const MEASURE: &str = "tests/webtest-test-floor/10_measure.js";
const CRITERIA: &str = "tests/webtest-test-floor/20_criteria.js";

#[test]
fn test_floor_entry_loads_harness_measure_and_criteria_in_order() {
    assert!(exists("botui/ui/suite/tests/webtest-test-floor.js"), "entry exists");
    let entry = suite(ENTRY);
    require_text(&entry, "\"use strict\";", "strict entry");
    require_text(&entry, "var h = require(\"./webtest-test-floor/00_harness\");", "harness require");
    require_text(&entry, "require(\"./webtest-test-floor/10_measure\");", "measure require");
    require_text(&entry, "require(\"./webtest-test-floor/20_criteria\");", "criteria require");
    require_text(&entry, "h.finish();", "finish call");
    let harness_at = find_index(&entry, "00_harness", "harness require");
    let measure_at = find_index(&entry, "10_measure", "measure require");
    let criteria_at = find_index(&entry, "20_criteria", "criteria require");
    let finish_at = find_index(&entry, "h.finish();", "finish call");
    assert!(harness_at < measure_at, "harness loads before measure suite");
    assert!(measure_at < criteria_at, "measure loads before criteria suite");
    assert!(criteria_at < finish_at, "finish runs after criteria registers");
    for rel in [
        "botui/ui/suite/tests/webtest-test-floor.js",
        "botui/ui/suite/tests/webtest-test-floor/00_harness.js",
        "botui/ui/suite/tests/webtest-test-floor/10_measure.js",
        "botui/ui/suite/tests/webtest-test-floor/20_criteria.js",
    ] {
        assert!(exists(rel), "mapped JavaScript file exists: {rel}");
    }
    for rel in [HARNESS, MEASURE, CRITERIA] {
        assert!(!suite(rel).is_empty(), "test-floor file is non-empty: {rel}");
    }
}
