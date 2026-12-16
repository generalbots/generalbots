use super::support::{require_text, suite};

#[test]
fn docs_eq_entry_requires_harness_and_equations_suite() {
    let entry = suite("tests/webtest-docs-eq.js");
    require_text(
        &entry,
        r#"var harness = require("./webtest-docs-eq/00_harness");"#,
        "entry loads shared harness",
    );
    require_text(
        &entry,
        r#"require("./webtest-docs-eq/10_eq");"#,
        "entry runs equations suite",
    );
    require_text(&entry, "harness.finish();", "entry finishes harness report");

    let harness = suite("tests/webtest-docs-eq/00_harness.js");
    require_text(&harness, "function finish() {", "harness finish defined");
    require_text(&harness, "function test(name, fn) {", "harness test runner defined");
    let assertions = suite("tests/webtest-docs-eq/10_eq.js");
    require_text(
        &assertions,
        r#"var SOURCE = "docs/modules/38_equations_latex.js";"#,
        "suite targets equation module",
    );
    require_text(&assertions, "test(\"RUNTIME #2483:", "runtime assertions present");
    require_text(&assertions, "test(\"STATIC #2483:", "static assertions present");
}
