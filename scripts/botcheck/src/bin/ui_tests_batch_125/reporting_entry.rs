//! Rust port of botui/ui/suite/tests/webtest-sheet-reporting.js.

use super::support::{exists, find_index, require_text, suite};

const ENTRY: &str = "tests/webtest-sheet-reporting.js";
const HARNESS: &str = "tests/webtest-sheet-reporting/00_harness.js";
const REPORTING: &str = "tests/webtest-sheet-reporting/10_reporting.js";
const MORE: &str = "tests/webtest-sheet-reporting/11_reporting_more.js";

#[test]
fn reporting_entry_loads_harness_and_suites_in_order() {
    let entry = suite(ENTRY);
    require_text(&entry, "\"use strict\";", "strict entry");
    require_text(
        &entry,
        "var harness = require(\"./webtest-sheet-reporting/00_harness\");",
        "entry loads shared harness",
    );
    require_text(
        &entry,
        "require(\"./webtest-sheet-reporting/10_reporting\");",
        "entry loads core/print suite",
    );
    require_text(
        &entry,
        "require(\"./webtest-sheet-reporting/11_reporting_more\");",
        "entry loads preview/dashboard/schedule suite",
    );
    require_text(&entry, "harness.finish();", "entry finishes harness");

    let harness_at = find_index(&entry, "00_harness", "harness require");
    let reporting_at = find_index(&entry, "10_reporting", "reporting require");
    let more_at = find_index(&entry, "11_reporting_more", "more require");
    let finish_at = find_index(&entry, "harness.finish();", "finish call");
    assert!(harness_at < reporting_at, "harness loads before reporting suite");
    assert!(reporting_at < more_at, "reporting suite loads before reporting_more");
    assert!(more_at < finish_at, "reports finish after suites register");

    for rel in [
        "botui/ui/suite/tests/webtest-sheet-reporting.js",
        "botui/ui/suite/tests/webtest-sheet-reporting/00_harness.js",
        "botui/ui/suite/tests/webtest-sheet-reporting/10_reporting.js",
        "botui/ui/suite/tests/webtest-sheet-reporting/11_reporting_more.js",
    ] {
        assert!(exists(rel), "mapped JavaScript test must exist: {rel}");
    }
    for rel in [HARNESS, REPORTING, MORE] {
        assert!(!suite(rel).is_empty(), "mapped suite is non-empty: {rel}");
    }
}
