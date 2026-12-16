use super::support::{read, require_text, suite, suite_exists};

const FORMS_MODULES: &[&str] = &[
    "docs/modules/58_forms_state.js",
    "docs/modules/59_forms_templates.js",
    "docs/modules/60_forms_controls.js",
    "docs/modules/61_forms_merge.js",
    "docs/modules/62_forms_dialog_shell.js",
    "docs/modules/63_forms_dialog_templates.js",
    "docs/modules/64_forms_dialog_merge.js",
    "docs/modules/65_forms_dialog_security.js",
    "docs/modules/66_forms_protection.js",
    "docs/modules/67_forms_init.js",
];

#[test]
fn docs_forms_harness_lists_ten_modules_and_dom_stubs() {
    let harness = read("botui/ui/suite/tests/webtest-docs-forms/00_harness.js");
    require_text(&harness, "\"use strict\";", "strict harness");
    require_text(&harness, "var fs = require(\"fs\");", "fs module");
    require_text(&harness, "var path = require(\"path\");", "path module");
    require_text(&harness, "var vm = require(\"vm\");", "vm module");
    require_text(&harness, "var FORMS_MODULES = [", "forms module list");
    for module in FORMS_MODULES {
        require_text(&harness, &format!("\"{module}\","), "harness module entry");
        assert!(suite_exists(module), "{module} must exist");
    }
    for needle in [
        "function matchesOne(node, selector)",
        "function queryAll(root, selector)",
        "function createDom()",
        "function decodeEntities(value)",
        "function loadForms(options)",
        "function makeArticle(f, docId)",
        "windowStub.gbT = function (key, fallback) { return fallback; };",
        "randomUUID: function () { return \"aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee\"; }",
        "now: opts.now == null ? 1700000000000 : opts.now",
        "vmMath.random = function () { return 0.25; };",
        "FORMS_MODULES.forEach(function (rel) {",
        "vm.runInContext(readFile(rel), context, { filename: rel });",
        "article.setAttribute(\"contenteditable\", \"true\");",
        "process.exitCode = FAIL > 0 ? 1 : 0;",
        "DOCS FORMS / PROTECTION OFFLINE RESULTS (#2427)",
        "module.exports = {",
    ] {
        require_text(&harness, needle, "forms harness contract");
    }
}

#[test]
fn forms_modules_start_in_strict_mode() {
    for module in FORMS_MODULES {
        let source = suite(module);
        require_text(&source, "\"use strict\";", module);
    }
}
