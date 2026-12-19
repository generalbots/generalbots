//! Product-feature list retained from `botui/ui/suite/tests/webtest-gb7/00_harness.js`.
//!
//! The retired harness had no `test()` calls. This port keeps the feature-file
//! list and checks that every logical product file resolves (including the
//! `_a/_b/_c` split fallback).

use super::support::{harness_file_exists, suite_exists};

pub const FEATURE_FILES: &[&str] = &[
    "chat/chat-sanitize.js",
    "chat/chat-artifacts.js",
    "chat/chat-render.js",
    "chat/chat-send.js",
    "chat/chat-session.js",
    "chat/modules/30_citations.js",
    "chat/modules/50_memory.js",
    "chat/modules/60_computer_use.js",
    "chat/modules/61_terminal_use.js",
    "chat/modules/62_sandbox.js",
    "drive/modules/05_files.js",
    "drive/modules/08_modals.js",
    "drive/modules/11_external.js",
    "drive/modules/12_offline_sync.js",
    "drive/modules/98_actions.js",
    "js/auto-update.js",
    "js/auto-update-settings.js",
    "js/data-export.js",
    "js/usage-stats.js",
    "js/privacy-controls.js",
    "js/accessibility.js",
    "desktop.html",
];

pub fn all_js_files() -> Vec<&'static str> {
    FEATURE_FILES
        .iter()
        .copied()
        .filter(|path| path.ends_with(".js"))
        .collect()
}

#[test]
fn gb7_harness_source_contracts_and_feature_list() {
    assert_eq!(FEATURE_FILES.len(), 22, "featureFiles length");
    assert_eq!(all_js_files().len(), 21, "allJsFiles excludes desktop.html");
    let js_files = all_js_files();
    assert_eq!(js_files.get(js_files.len() - 1).copied(), Some("js/accessibility.js"));
    for path in FEATURE_FILES {
        assert!(harness_file_exists(*path), "{path} must exist directly or split");
    }
    assert!(suite_exists("desktop.html"), "desktop.html exists");
}
