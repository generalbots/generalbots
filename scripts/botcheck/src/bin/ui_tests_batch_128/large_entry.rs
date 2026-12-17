use super::support::{exists, find_index, ordered_all, require_text, suite};

const ENTRY: &str = "tests/webtest-slides-large.js";
const PARTS: &[&str] = &[
    "tests/webtest-slides-large/01_sources.js",
    "tests/webtest-slides-large/02_sandbox.js",
    "tests/webtest-slides-large/10_media.js",
    "tests/webtest-slides-large/11_writes.js",
    "tests/webtest-slides-large/12_render.js",
    "tests/webtest-slides-large/13_delta_vm.js",
    "tests/webtest-slides-large/14_static_deferred.js",
];

#[test]
fn large_entry_loads_harness_then_all_parts_and_finishes() {
    let entry = suite(ENTRY);
    require_text(&entry, "\"use strict\";", "strict entry");
    require_text(
        &entry,
        "var harness = require(\"./webtest-slides-large/00_harness\");",
        "entry loads large harness",
    );
    ordered_all(
        &entry,
        &[
            "var harness = require(\"./webtest-slides-large/00_harness\");",
            "require(\"./webtest-slides-large/01_sources\");",
            "require(\"./webtest-slides-large/02_sandbox\");",
            "require(\"./webtest-slides-large/10_media\");",
            "require(\"./webtest-slides-large/11_writes\");",
            "require(\"./webtest-slides-large/12_render\");",
            "require(\"./webtest-slides-large/13_delta_vm\");",
            "require(\"./webtest-slides-large/14_static_deferred\");",
            "harness.finish();",
        ],
        "large entry order",
    );
    let harness_at = find_index(&entry, "00_harness", "harness require");
    let finish_at = find_index(&entry, "harness.finish();", "finish call");
    for part in PARTS {
        let stem = part.trim_start_matches("tests/").trim_end_matches(".js");
        let at = find_index(&entry, &format!("require(\"./{stem}\")"), "part require");
        assert!(harness_at < at, "{part} must load after harness");
        assert!(at < finish_at, "{part} must register before finish");
    }
    for rel in [
        "botui/ui/suite/tests/webtest-slides-large.js",
        "botui/ui/suite/tests/webtest-slides-large/00_harness.js",
        "botui/ui/suite/tests/webtest-slides-large/01_sources.js",
        "botui/ui/suite/tests/webtest-slides-large/02_sandbox.js",
        "botui/ui/suite/tests/webtest-slides-large/10_media.js",
        "botui/ui/suite/tests/webtest-slides-large/11_writes.js",
        "botui/ui/suite/tests/webtest-slides-large/12_render.js",
        "botui/ui/suite/tests/webtest-slides-large/13_delta_vm.js",
        "botui/ui/suite/tests/webtest-slides-large/14_static_deferred.js",
    ] {
        assert!(exists(rel), "mapped JavaScript test must exist: {rel}");
    }
    for part in PARTS {
        let source = suite(*part);
        assert!(!source.is_empty(), "mapped suite is non-empty: {part}");
    }
}
