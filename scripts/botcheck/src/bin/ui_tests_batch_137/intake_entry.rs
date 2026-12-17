//! Rust port of botui/ui/suite/tests/webtest-ui-intake.js.
//! The entry file only wires the harness and the scan/assert modules.

use super::support::{exists, find_index, require_text, suite};

const ENTRY: &str = "tests/webtest-ui-intake.js";

#[test]
fn intake_entry_wires_harness_scan_assert_and_finish() {
    let source = suite(ENTRY);
    require_text(&source, "var h = require(\"./webtest-ui-intake/00_harness\");", "harness require");
    require_text(&source, "require(\"./webtest-ui-intake/10_scan\");", "scan require");
    require_text(&source, "require(\"./webtest-ui-intake/20_assert\");", "assert require");
    require_text(&source, "h.finish();", "finish call");
    let harness_at = find_index(&source, "00_harness", "harness first");
    let scan_at = find_index(&source, "10_scan", "scan second");
    let assert_at = find_index(&source, "20_assert", "assert third");
    let finish_at = find_index(&source, "h.finish();", "finish last");
    assert!(harness_at < scan_at && scan_at < assert_at && assert_at < finish_at);
    for rel in [
        "botui/ui/suite/tests/webtest-ui-intake/00_harness.js",
        "botui/ui/suite/tests/webtest-ui-intake/10_scan.js",
        "botui/ui/suite/tests/webtest-ui-intake/20_assert.js",
    ] {
        assert!(exists(rel), "required intake module exists: {rel}");
    }
}
