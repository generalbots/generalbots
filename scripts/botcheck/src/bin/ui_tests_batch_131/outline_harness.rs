//! Shipped outline module checks carried over from the retired JavaScript
//! harness port. The harness itself was deleted; the product modules remain.

use super::support::{exists, module};

const MODULES: &[&str] = &[
    "20_outline_shared.js",
    "21_outline_view.js",
    "22_find_replace.js",
    "23_sections.js",
    "25_notes_workspace.js",
    "26_accessibility.js",
    "27_deck_properties.js",
    "28_outline_init.js",
];

#[test]
fn outline_shipped_modules_exist_and_are_non_empty() {
    for name in MODULES {
        let rel = format!("slides/modules/{name}");
        assert!(exists(&format!("botui/ui/suite/{rel}")), "module exists: {rel}");
        assert!(!module(name).is_empty(), "module is non-empty: {name}");
    }
    assert_eq!(MODULES.len(), 8, "eight shipped outline modules remain");
}
