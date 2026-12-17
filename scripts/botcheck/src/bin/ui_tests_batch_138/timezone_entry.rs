use super::support::{exists, require_text, suite};

const ENTRY: &str = "tests/webtest-ui-timezone.js";

#[test]
fn timezone_entry_wires_harness_and_measure_runtime_criteria() {
    let src = suite(ENTRY);
    for line in [
        r#"var h = require("./webtest-ui-timezone/00_harness");"#,
        r#"require("./webtest-ui-timezone/10_measure");"#,
        r#"require("./webtest-ui-timezone/20_runtime");"#,
        r#"require("./webtest-ui-timezone/30_criteria");"#,
        "h.finish();",
    ] {
        require_text(&src, line, "timezone entry wiring");
    }
    for rel in [
        "botui/ui/suite/tests/webtest-ui-timezone/00_harness.js",
        "botui/ui/suite/tests/webtest-ui-timezone/10_measure.js",
        "botui/ui/suite/tests/webtest-ui-timezone/20_runtime.js",
        "botui/ui/suite/tests/webtest-ui-timezone/30_criteria.js",
    ] {
        assert!(exists(rel), "missing timezone suite module {rel}");
    }
}
