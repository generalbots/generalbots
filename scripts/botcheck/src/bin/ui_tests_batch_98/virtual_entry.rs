//! Port of `botui/ui/suite/tests/webtest-docs-virtualize.js` (entry file).

use super::support::{count_matches, require_file, require_text, suite};

#[test]
fn virtualize_entry_loads_large_harness_and_suites() {
    let entry = suite("tests/webtest-docs-virtualize.js");
    require_text(
        &entry,
        r#"var harness = require("./webtest-docs-large/00_harness");"#,
        "entry loads the large-doc harness",
    );
    for path in [
        "./webtest-docs-virtualize/10_model",
        "./webtest-docs-virtualize/20_projection",
        "./webtest-docs-virtualize/30_remount_selection",
        "./webtest-docs-virtualize/31_edge_typing",
    ] {
        let needle = format!("require(\"{path}\");");
        require_text(&entry, &needle, "entry requires expected suite");
        require_file(&format!("tests/{path}.js"));
    }
    require_text(&entry, "harness.finish();", "entry finishes the offline report");
    assert_eq!(count_matches(&entry, "require("), 5);
    assert_eq!(count_matches(&entry, "harness.finish();"), 1);
}
