use super::support::{require_text, suite};

#[test]
fn docs_find_entry_requires_harness_and_find_scripts() {
    let entry = suite("tests/webtest-docs-find.js");
    require_text(
        &entry,
        r#"var harness = require("./webtest-docs-find/00_harness");"#,
        "entry loads find harness",
    );
    require_text(
        &entry,
        r#"require("./webtest-docs-find/10_find");"#,
        "entry runs find assertions",
    );
    require_text(
        &entry,
        r#"require("./webtest-docs-find/20_replace_scopes");"#,
        "entry runs replace scope assertions",
    );
    require_text(&entry, "harness.finish();", "entry finishes harness report");

    let harness = suite("tests/webtest-docs-find/00_harness.js");
    require_text(&harness, "function finish() {", "find harness finish defined");
    require_text(&harness, "module.exports = {", "find harness exports helpers");
    let find = suite("tests/webtest-docs-find/10_find.js");
    require_text(
        &find,
        r#"var SOURCE = "docs/modules/21_find_replace.js";"#,
        "find assertions target find/replace module",
    );
    let scopes = suite("tests/webtest-docs-find/20_replace_scopes.js");
    require_text(&scopes, "RUNTIME #3739:", "replace scopes assertions present");
}
