//! Shipped chart module loading surface.

use super::support::{require_text, suite};

const MODULES: &[&str] = &[
    "slides/modules/75_charts_state.js",
    "slides/modules/76_charts_style.js",
    "slides/modules/80_charts_linking.js",
];

pub fn module(name: &str) -> String {
    suite(name)
}

#[test]
fn chart_shipped_modules_are_strict_and_export_surfaces() {
    assert_eq!(MODULES.len(), 3, "chart surface loads three shipped modules");
    for file in MODULES {
        let source = module(file);
        require_text(&source, "\"use strict\";", "strict shipped module");
        assert!(!source.is_empty(), "shipped chart module is non-empty: {file}");
    }
    let state = module(MODULES[0]);
    require_text(&state, "window.GBSlidesCharts = window.GBSlidesCharts || {}", "state namespace");
    let style = module(MODULES[1]);
    require_text(&style, "var S = (C.style = C.style || {});", "style surface");
    let link = module(MODULES[2]);
    require_text(&link, "var L = (C.link = C.link || {});", "link surface");
}
