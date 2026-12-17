//! Rust port of botui/ui/suite/tests/webtest-ui-mobile-office.js.
//! The entry file wires the harness to the runtime/static modules (later
//! pending lines) and ends with harness.finish().

use super::support::{exists, find_index, require_text, suite};

const ENTRY: &str = "tests/webtest-ui-mobile-office.js";

#[test]
fn mobile_office_entry_wires_harness_modules_and_finish() {
    let source = suite(ENTRY);
    require_text(
        &source,
        "var harness = require(\"./webtest-ui-mobile-office/00_harness\");",
        "harness require",
    );
    for module in [
        "10_docs_runtime",
        "11_slides_runtime",
        "12_desktop_gating",
        "13_sheet_overflow",
        "20_static_gaps",
    ] {
        let needle = format!("require(\"./webtest-ui-mobile-office/{module}\");");
        require_text(&source, &needle, "component require");
        let rel = format!("botui/ui/suite/tests/webtest-ui-mobile-office/{module}.js");
        assert!(exists(&rel), "required mobile-office module exists: {rel}");
    }
    require_text(&source, "harness.finish();", "finish call");
    let harness_at = find_index(&source, "00_harness", "harness first");
    let last_module = find_index(&source, "20_static_gaps", "last module");
    let finish_at = find_index(&source, "harness.finish();", "finish last");
    assert!(harness_at < last_module && last_module < finish_at);
}
