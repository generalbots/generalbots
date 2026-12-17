//! Rust port of botui/ui/suite/tests/webtest-sheet-structured.js.

use super::support::{exists, find_index, require_text, suite};

const ENTRY: &str = "tests/webtest-sheet-structured.js";
const HARNESS: &str = "tests/webtest-sheet-structured/00_harness.js";
const STRUCTURED: &str = "tests/webtest-sheet-structured/10_structured.js";

#[test]
fn structured_entry_loads_harness_and_suite_in_order() {
    let entry = suite(ENTRY);
    require_text(&entry, "\"use strict\";", "strict entry");
    require_text(
        &entry,
        "var harness = require(\"./webtest-sheet-structured/00_harness\");",
        "entry loads shared harness",
    );
    require_text(
        &entry,
        "require(\"./webtest-sheet-structured/10_structured\");",
        "entry loads structured suite",
    );
    require_text(&entry, "harness.finish();", "entry finishes harness");

    let harness_at = find_index(&entry, "00_harness", "harness require");
    let suite_at = find_index(&entry, "10_structured", "structured require");
    let finish_at = find_index(&entry, "harness.finish();", "finish call");
    assert!(harness_at < suite_at, "harness loads before structured suite");
    assert!(suite_at < finish_at, "finish runs after suite registers");

    for rel in [
        "botui/ui/suite/tests/webtest-sheet-structured.js",
        "botui/ui/suite/tests/webtest-sheet-structured/00_harness.js",
        "botui/ui/suite/tests/webtest-sheet-structured/10_structured.js",
    ] {
        assert!(exists(rel), "mapped JavaScript test must exist: {rel}");
    }
    for rel in [HARNESS, STRUCTURED] {
        assert!(!suite(rel).is_empty(), "mapped suite is non-empty: {rel}");
    }
}
