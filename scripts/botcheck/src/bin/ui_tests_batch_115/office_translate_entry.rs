use super::support::{exists, find_index, require_text, suite};

#[test]
fn office_translate_entry_loads_harness_and_all_three_runtime_modules() {
    let entry = suite("tests/webtest-office-translate.js");
    require_text(&entry, "\"use strict\";", "strict entry");
    require_text(
        &entry,
        "var harness = require(\"./webtest-office-translate/00_harness\");",
        "entry loads harness",
    );
    require_text(
        &entry,
        "require(\"./webtest-office-translate/10_translate_runtime\");",
        "entry loads translate runtime",
    );
    require_text(
        &entry,
        "require(\"./webtest-office-translate/20_glossary_variant_runtime\");",
        "entry loads glossary runtime",
    );
    require_text(
        &entry,
        "require(\"./webtest-office-translate/30_static_gaps\");",
        "entry loads static gaps",
    );
    require_text(&entry, "harness.finish();", "entry finishes harness");
    let harness_at = find_index(&entry, "00_harness", "harness require");
    let runtime_at = find_index(&entry, "10_translate_runtime", "runtime require");
    let glossary_at = find_index(&entry, "20_glossary_variant_runtime", "glossary require");
    let gaps_at = find_index(&entry, "30_static_gaps", "gaps require");
    let finish_at = find_index(&entry, "harness.finish();", "finish call");
    assert!(harness_at < runtime_at, "harness loads first");
    assert!(runtime_at < glossary_at, "translate runtime before glossary");
    assert!(glossary_at < gaps_at, "glossary before static gaps");
    assert!(gaps_at < finish_at, "finish runs after all modules register tests");
    for file in [
        "botui/ui/suite/tests/webtest-office-translate/00_harness.js",
        "botui/ui/suite/tests/webtest-office-translate/10_translate_runtime.js",
        "botui/ui/suite/tests/webtest-office-translate/20_glossary_variant_runtime.js",
        "botui/ui/suite/tests/webtest-office-translate/30_static_gaps.js",
    ] {
        assert!(exists(file), "missing mapped test file {file}");
    }
}
