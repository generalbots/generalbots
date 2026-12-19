//! Shipped masters module checks carried over from the retired JavaScript
//! harness port. The harness itself was deleted; the product modules remain.

use super::support::{require_text, suite};

const MODULES: &[&str] = &[
    "slides/modules/60_masters_state.js",
    "slides/modules/61_masters_cascade.js",
    "slides/modules/62_masters_dialog.js",
    "slides/modules/63_masters_panels_a.js",
    "slides/modules/64_masters_panels_b.js",
    "slides/modules/64b_masters_review.js",
    "slides/modules/64c_masters_review_dom.js",
];

#[test]
fn masters_shipped_modules_are_strict_and_present() {
    assert_eq!(MODULES.len(), 7, "all seven shipped modules are present");
    for rel in MODULES {
        let source = suite(rel);
        require_text(&source, "\"use strict\";", "strict shipped module");
        assert!(!source.is_empty(), "shipped masters module is non-empty: {rel}");
    }
}
