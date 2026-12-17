//! Shipped insert module checks carried over from the retired JavaScript
//! harness port. The harness itself was deleted; the product modules remain.

use super::support::{require_text, suite};

const MODULES: &[&str] = &[
    "slides/modules/10_insert_catalog.js",
    "slides/modules/11_insert_dialog.js",
    "slides/modules/11a_insert_reuse.js",
    "slides/modules/11b_insert_fields.js",
    "slides/modules/12_insert_actions.js",
    "slides/modules/13_insert_place.js",
];

#[test]
fn insert_shipped_modules_are_strict_and_present() {
    assert_eq!(MODULES.len(), 6, "six shipped insert modules remain");
    for file in MODULES {
        let source = suite(file);
        assert!(!source.is_empty(), "shipped insert module is non-empty: {file}");
        require_text(&source, "\"use strict\";", "strict shipped module");
    }
}
