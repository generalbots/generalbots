//! Shipped sheet connect module loading surface.

use super::support::{read, require_text};

pub const MODULE_PREFIX: &str = "botui/ui/suite/sheet/js/modules-sheet-advanced/";

pub const MODULES: &[&str] = &[
    "66_connect_core.js",
    "66a_connect_feed.js",
    "66b_connect_steps.js",
    "66c_connect_ui.js",
    "67_connect_connectors.js",
    "68_connect_query.js",
    "69_connect_params.js",
    "70_connect_refresh.js",
    "71_connect_lineage.js",
    "72_connect_boot.js",
];

pub fn module_source(name: &str) -> String {
    read(&format!("{MODULE_PREFIX}{name}"))
}

#[test]
fn connect_harness_loads_ten_shipped_modules() {
    assert_eq!(MODULES.len(), 10);
    let namespaces = [
        ("66_connect_core.js", "window.SheetConnectCore ="),
        ("66a_connect_feed.js", "window.SheetConnectFeed ="),
        ("66b_connect_steps.js", "window.SheetConnectSteps ="),
        ("66c_connect_ui.js", "window.SheetConnectUi ="),
        ("67_connect_connectors.js", "window.SheetConnectConnectors ="),
        ("68_connect_query.js", "window.SheetConnectQuery ="),
        ("69_connect_params.js", "window.SheetConnectParams ="),
        ("70_connect_refresh.js", "window.SheetConnectRefresh ="),
        ("71_connect_lineage.js", "window.SheetConnectLineage ="),
        ("72_connect_boot.js", "window.SheetConnect ="),
    ];
    assert_eq!(namespaces.len(), MODULES.len());
    for (index, &name) in MODULES.iter().enumerate() {
        let source = module_source(name);
        require_text(&source, "\"use strict\";", name);
        require_text(&source, "#2492", name);
        let (expected_file, export) = namespaces[index];
        assert_eq!(expected_file, name);
        require_text(&source, export, name);
    }
}
