//! Rust port of `botui/ui/suite/tests/webtest-slides-om.js`.

use super::support::{exists, find_index, require_text, suite};

#[test]
fn slides_om_entry_loads_harness_body_modules_and_finishes() {
    let entry = suite("tests/webtest-slides-om.js");
    require_text(&entry, "\"use strict\";", "strict entry");
    require_text(
        &entry,
        "var harness = require(\"./webtest-slides-om/00_harness\");",
        "loads om harness",
    );
    require_text(&entry, "require(\"./webtest-slides-om/10_om\");", "loads core assertions");
    require_text(&entry, "require(\"./webtest-slides-om/11_om_ui\");", "loads ui assertions");
    require_text(&entry, "harness.finish();", "finishes harness");
    let harness_at = find_index(&entry, "00_harness", "harness require");
    let core_at = find_index(&entry, "10_om", "core require");
    let ui_at = find_index(&entry, "11_om_ui", "ui require");
    let finish_at = find_index(&entry, "harness.finish();", "finish call");
    assert!(harness_at < core_at, "harness loads before core suite");
    assert!(core_at < ui_at, "core suite loads before ui suite");
    assert!(ui_at < finish_at, "finish runs after registrations");
    for rel in [
        "botui/ui/suite/tests/webtest-slides-om.js",
        "botui/ui/suite/tests/webtest-slides-om/00_harness.js",
        "botui/ui/suite/tests/webtest-slides-om/10_om.js",
        "botui/ui/suite/tests/webtest-slides-om/11_om_ui.js",
    ] {
        assert!(exists(rel), "mapped slides-om file exists: {rel}");
    }
}
