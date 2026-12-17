//! Port of `botui/ui/suite/tests/webtest-docs-table.js` (entry file).

use super::support::{count_matches, require_file, require_text, suite};

#[test]
fn table_entry_loads_harness_suite_and_finishes() {
    let entry = suite("tests/webtest-docs-table.js");
    require_text(
        &entry,
        r#"var harness = require("./webtest-docs-table/00_harness");"#,
        "entry loads the table harness",
    );
    require_text(
        &entry,
        r#"require("./webtest-docs-table/10_table");"#,
        "entry loads the table assertions",
    );
    require_text(&entry, "harness.finish();", "entry finishes the offline report");
    assert_eq!(count_matches(&entry, "require("), 2);
    assert_eq!(count_matches(&entry, "harness.finish();"), 1);
    require_file("tests/webtest-docs-table/00_harness.js");
    require_file("tests/webtest-docs-table/10_table.js");
}
