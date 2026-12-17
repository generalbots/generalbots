use super::support::{exists, find_index, ordered_all, require_text, suite};

const ENTRY: &str = "tests/webtest-slides-insert.js";
const PARTS: &[&str] = &[
    "tests/webtest-slides-insert/10_insert.js",
    "tests/webtest-slides-insert/11_insert_async.js",
    "tests/webtest-slides-insert/12_insert_drop.js",
    "tests/webtest-slides-insert/13_issue4196.js",
];

#[test]
fn insert_entry_loads_harness_then_all_parts_and_finishes() {
    let entry = suite(ENTRY);
    require_text(&entry, "\"use strict\";", "strict entry");
    require_text(
        &entry,
        "var harness = require(\"./webtest-slides-insert/00_harness\");",
        "entry loads insert harness",
    );
    ordered_all(
        &entry,
        &[
            "var harness = require(\"./webtest-slides-insert/00_harness\");",
            "require(\"./webtest-slides-insert/10_insert\");",
            "require(\"./webtest-slides-insert/11_insert_async\");",
            "require(\"./webtest-slides-insert/12_insert_drop\");",
            "require(\"./webtest-slides-insert/13_issue4196\");",
            "harness.finish();",
        ],
        "insert entry order",
    );
    let harness_at = find_index(&entry, "00_harness", "harness require");
    for part in PARTS {
        let stem = part.trim_start_matches("tests/").trim_end_matches(".js");
        let at = find_index(&entry, &format!("require(\"./{stem}\")"), "part require");
        assert!(harness_at < at, "{part} must load after harness");
    }
    let finish_at = find_index(&entry, "harness.finish();", "finish call");
    for part in PARTS {
        let stem = part.trim_start_matches("tests/").trim_end_matches(".js");
        let at = find_index(&entry, &format!("require(\"./{stem}\")"), "part require");
        assert!(at < finish_at, "{part} must register before finish");
    }
    for rel in [
        "botui/ui/suite/tests/webtest-slides-insert.js",
        "botui/ui/suite/tests/webtest-slides-insert/00_harness.js",
        "botui/ui/suite/tests/webtest-slides-insert/10_insert.js",
        "botui/ui/suite/tests/webtest-slides-insert/11_insert_async.js",
        "botui/ui/suite/tests/webtest-slides-insert/12_insert_drop.js",
        "botui/ui/suite/tests/webtest-slides-insert/13_issue4196.js",
    ] {
        assert!(exists(rel), "mapped JavaScript test must exist: {rel}");
    }
    for part in PARTS {
        let source = suite(*part);
        assert!(!source.is_empty(), "mapped suite is non-empty: {part}");
        require_text(&source, "\"use strict\";", "strict part");
    }
}
