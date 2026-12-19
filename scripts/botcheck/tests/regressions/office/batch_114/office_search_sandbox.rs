//! Product-module existence guard extracted from the retired search harness.
//! The JavaScript fixture and its stub contract were removed with the migrated
//! suite; the shipped search modules it loaded must still exist.

use super::support::exists;

const MODULES: &[&str] = &[
    "js/command-palette-catalog.js",
    "js/command-palette-rank.js",
    "js/command-palette-editor.js",
    "js/command-palette-chat.js",
    "js/command-palette-nav.js",
    "js/command-palette.js",
    "js/gb-search.js",
];

#[test]
fn office_search_sandbox_modules_exist() {
    for module in MODULES {
        let rel = format!("botui/ui/suite/{module}");
        assert!(exists(&rel), "sandbox loads missing module {rel}");
    }
}
