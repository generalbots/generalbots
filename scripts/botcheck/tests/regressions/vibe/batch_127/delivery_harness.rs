//! Shipped slides delivery module loading surface.

use super::support::{require_text, suite};

const PREFIX: &str = "slides/modules/";

pub const MODULES: &[&str] = &[
    "51_delivery_state.js",
    "52_delivery_console.js",
    "53_delivery_shows.js",
    "54_delivery_sections.js",
    "55_delivery_captions.js",
    "56_delivery_rehearsal.js",
    "57_delivery_handouts.js",
    "58_delivery_recording.js",
];

pub fn module(name: &str) -> String {
    suite(&format!("{PREFIX}{name}"))
}

#[test]
fn delivery_shipped_modules_are_strict_and_non_vacuous() {
    assert_eq!(MODULES.len(), 8, "expected eight shipped delivery modules");
    for name in MODULES {
        let source = module(name);
        require_text(&source, "\"use strict\";", "strict delivery module");
        assert!(!source.is_empty(), "shipped delivery module is non-empty: {name}");
    }
}
