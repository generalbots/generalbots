use super::support::{exists, require_text, suite};

const ENTRY: &str = "tests/webtest-ui-bootbudget.js";

#[test]
fn bootbudget_entry_wires_harness_measure_and_criteria() {
    let src = suite(ENTRY);
    for line in [
        r#"var h = require("./webtest-ui-bootbudget/00_harness");"#,
        r#"require("./webtest-ui-bootbudget/10_measure");"#,
        r#"require("./webtest-ui-bootbudget/20_criteria");"#,
        "h.finish();",
    ] {
        require_text(&src, line, "bootbudget entry wiring");
    }
    for rel in [
        "botui/ui/suite/tests/webtest-ui-bootbudget/00_harness.js",
        "botui/ui/suite/tests/webtest-ui-bootbudget/10_measure.js",
        "botui/ui/suite/tests/webtest-ui-bootbudget/20_criteria.js",
    ] {
        assert!(exists(rel), "missing bootbudget suite module {rel}");
    }
}

#[test]
fn bootbudget_harness_exports_helpers_for_measure_and_criteria() {
    let src = suite("tests/webtest-ui-bootbudget/00_harness.js");
    require_text(&src, "function finish() {", "harness finish helper");
    require_text(&src, "report();", "finish invokes report");
    require_text(
        &src,
        "SUITE_DIR, UI_DIR, TESTS_DIR, COUNT_KEYS,",
        "harness exports directory roots and keys",
    );
    require_text(
        &src,
        "measureAll, all, measure, finish,",
        "harness exports measurement helpers",
    );
}
