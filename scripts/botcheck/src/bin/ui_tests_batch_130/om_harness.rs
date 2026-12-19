//! Shipped object-model module checks carried over from the retired
//! JavaScript harness port. The harness itself was deleted; the product
//! modules remain.

use super::support::{require_text, suite};

const MODULES: &[&str] = &[
    "slides/modules/46_om_state.js",
    "slides/modules/47_om_ops.js",
    "slides/modules/47_om_ops_media.js",
    "slides/modules/48_om_canvas.js",
    "slides/modules/49_om_dialog.js",
    "slides/modules/49_om_dialog_media.js",
    "slides/modules/50_om_init.js",
];

#[test]
fn om_shipped_modules_are_strict_and_present() {
    assert_eq!(MODULES.len(), 7, "all seven shipped modules are present");
    for rel in MODULES {
        let src = suite(rel);
        require_text(&src, "\"use strict\";", "strict shipped module");
        assert!(!src.is_empty(), "shipped om module non-empty: {rel}");
    }
}
