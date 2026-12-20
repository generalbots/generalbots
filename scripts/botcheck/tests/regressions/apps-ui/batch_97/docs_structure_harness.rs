//! Product-source check retained from
//! `botui/ui/suite/tests/webtest-docs-structure/00_harness.js`.

use super::support::{require_text, suite};

const STRUCTURE_MODULES: &[&str] = &[
    "docs/modules/42_structure_core.js",
    "docs/modules/43_structure_numbering.js",
    "docs/modules/44_structure_fields.js",
    "docs/modules/45_structure_captions.js",
];

#[test]
fn structure_shipped_modules_are_strict_and_present() {
    for module in STRUCTURE_MODULES {
        let source = suite(module);
        require_text(&source, "\"use strict\";", module);
        assert!(!source.trim().is_empty(), "{module} must be shipped");
    }
}
