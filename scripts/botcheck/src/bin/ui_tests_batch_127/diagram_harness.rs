//! Shipped slides diagram module loading surface.

use super::support::{require_all, require_text, suite};

const PREFIX: &str = "slides/modules/";

pub const MODULES: &[&str] = &[
    "31_diag_presets.js",
    "32_diag_icons.js",
    "33_diag_flow.js",
    "34_diag_org.js",
];

pub fn module(name: &str) -> String {
    suite(&format!("{PREFIX}{name}"))
}

#[test]
fn diagram_shipped_modules_are_strict_and_export_namespaces() {
    assert_eq!(MODULES.len(), 4, "expected four shipped diagram modules");
    for name in MODULES {
        let source = module(name);
        require_text(&source, "\"use strict\";", "strict diagram module");
        assert!(!source.is_empty(), "shipped diagram module is non-empty: {name}");
    }
    require_all(
        &module("31_diag_presets.js"),
        &["var SD_PRESETS = [", "var SDPresets = {", "NODE_W: 150,", "NODE_H: 68,", "ORIGIN_X: 40,", "ORIGIN_Y: 56,"],
        "diagram presets namespace",
    );
    require_all(
        &module("32_diag_icons.js"),
        &["var SD_ICONS = [", "var SDIcons = {", "all: function () {", "search: function (query) {"],
        "diagram icons namespace",
    );
    require_all(
        &module("33_diag_flow.js"),
        &["var SDFlow = {", "PORTS: [\"n\", \"e\", \"s\", \"w\"],", "portPoint: function (node, port) {", "recompute: function (diagram) {"],
        "diagram flow namespace",
    );
    require_all(
        &module("34_diag_org.js"),
        &["var SDOrg = {", "separatorOf: function (line) {", "csvLine: function (line, separator) {", "build: function (text) {"],
        "diagram org namespace",
    );
}
