//! Product-source check retained from
//! `webtest-docs-virtualize/00_virtual_harness.js`.

use super::support::{require_file, suite};

const MODULES: &[&str] = &[
    "docs/modules/94_virtual_model.js",
    "docs/modules/94c_virtual_projection.js",
    "docs/modules/94b_virtual_search.js",
    "docs/modules/95_virtual_dom.js",
    "docs/modules/95b_virtual_selection.js",
    "docs/modules/95_virtual_editor.js",
    "docs/modules/96a_virtual_clipboard.js",
    "docs/modules/96_virtual_integration.js",
];

#[test]
fn virtual_harness_loads_shared_dom_and_virtual_modules() {
    for module in MODULES {
        require_file(module);
        assert!(!suite(module).trim().is_empty(), "{module} must be shipped");
    }
}
