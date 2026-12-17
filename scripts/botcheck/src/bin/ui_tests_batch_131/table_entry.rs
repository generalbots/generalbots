//! Rust port of botui/ui/suite/tests/webtest-slides-table.js.
//! The entry script loads the shared table harness, loads 10_table.js and calls
//! finish(); the runtime assertions live in the sibling table modules.

use super::support::{exists, find_index, require_text, suite};

const ENTRY: &str = "tests/webtest-slides-table.js";
const HARNESS: &str = "tests/webtest-slides-table/00_harness.js";
const TABLE: &str = "tests/webtest-slides-table/10_table.js";

#[test]
fn slides_table_entry_loads_harness_and_suite_in_order() {
    assert!(exists("botui/ui/suite/tests/webtest-slides-table.js"), "entry exists");
    let entry = suite(ENTRY);
    require_text(&entry, "\"use strict\";", "strict entry");
    require_text(&entry, "var harness = require(\"./webtest-slides-table/00_harness\");", "harness require");
    require_text(&entry, "require(\"./webtest-slides-table/10_table\");", "suite require");
    require_text(&entry, "harness.finish();", "finish call");
    let harness_at = find_index(&entry, "00_harness", "harness require");
    let suite_at = find_index(&entry, "10_table", "table require");
    let finish_at = find_index(&entry, "harness.finish();", "finish call");
    assert!(harness_at < suite_at, "harness loads before table suite");
    assert!(suite_at < finish_at, "finish runs after suite registers");
    for rel in [
        "botui/ui/suite/tests/webtest-slides-table.js",
        "botui/ui/suite/tests/webtest-slides-table/00_harness.js",
        "botui/ui/suite/tests/webtest-slides-table/10_table.js",
    ] {
        assert!(exists(rel), "mapped JavaScript test exists: {rel}");
    }
    assert!(!suite(HARNESS).is_empty(), "harness is non-empty");
    assert!(!suite(TABLE).is_empty(), "suite is non-empty");
}
