//! Rust port of botui/ui/suite/tests/webtest-sheet-functions.js.
//! Entry-point wiring for the functions harness and runtime suite.

use super::support::{exists, find_index, require_text, suite};

const ENTRY: &str = "tests/webtest-sheet-functions.js";
const HARNESS: &str = "tests/webtest-sheet-functions/00_harness.js";
const RUNTIME: &str = "tests/webtest-sheet-functions/10_functions.js";

#[test]
fn functions_entry_loads_harness_then_runtime_and_finishes() {
    let entry = suite(ENTRY);
    require_text(&entry, "\"use strict\";", "strict entry");
    require_text(
        &entry,
        "var harness = require(\"./webtest-sheet-functions/00_harness\");",
        "entry loads functions harness",
    );
    require_text(
        &entry,
        "require(\"./webtest-sheet-functions/10_functions\");",
        "entry loads functions runtime suite",
    );
    require_text(&entry, "harness.finish();", "entry finishes harness");
    let harness_at = find_index(&entry, "00_harness", "harness require");
    let runtime_at = find_index(&entry, "10_functions", "runtime require");
    let finish_at = find_index(&entry, "harness.finish();", "finish call");
    assert!(harness_at < runtime_at, "harness loads before runtime suite");
    assert!(runtime_at < finish_at, "finish runs after runtime registration");
    for rel in [
        "botui/ui/suite/tests/webtest-sheet-functions.js",
        "botui/ui/suite/tests/webtest-sheet-functions/00_harness.js",
        "botui/ui/suite/tests/webtest-sheet-functions/10_functions.js",
    ] {
        assert!(exists(rel), "mapped JavaScript test must exist: {rel}");
    }
    assert!(!suite(HARNESS).is_empty(), "functions harness is non-empty");
    assert!(!suite(RUNTIME).is_empty(), "functions runtime suite is non-empty");
}
