//! Port of `botui/ui/suite/tests/webtest-docs-structure.js` (entry file).

use super::support::{count_matches, require_text, suite};

#[test]
fn structure_entry_loads_harness_and_structure_suite_and_finishes() {
    let entry = suite("tests/webtest-docs-structure.js");
    require_text(&entry, "\"use strict\";", "strict entry");
    require_text(
        &entry,
        r#"var harness = require("./webtest-docs-structure/00_harness");"#,
        "entry loads structure harness",
    );
    require_text(
        &entry,
        r#"require("./webtest-docs-structure/10_structure");"#,
        "entry loads structure tests",
    );
    require_text(&entry, "harness.finish();", "entry finishes offline report");
    assert_eq!(count_matches(&entry, "require("), 2);
    assert_eq!(count_matches(&entry, "harness.finish();"), 1);

    let tests = suite("tests/webtest-docs-structure/10_structure.js");
    assert!(!tests.trim().is_empty(), "structure test module must not be empty");
    require_text(&tests, r#"var h = require("./00_harness");"#, "structure tests use harness");
    require_text(&tests, "var loadStructure = h.loadStructure;", "structure tests load modules");
    require_text(&tests, "test(\"RUNTIME #2426:", "structure runtime assertions present");
}
