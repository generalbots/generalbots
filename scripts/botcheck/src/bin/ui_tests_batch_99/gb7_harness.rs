//! Port of `botui/ui/suite/tests/webtest-gb7/00_harness.js`.
//!
//! The harness itself has no `test()` calls; this port checks the shared
//! feature-file list, the `_a/_b/_c` split fallback and the in-memory storage
//! helper contract used by the other GB7 suites.

use super::support::{
    harness_file_exists, harness_read, read, require_text, suite_exists,
};
use std::collections::BTreeMap;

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

#[derive(Default)]
struct MemoryStorage {
    store: BTreeMap<String, String>,
}

impl MemoryStorage {
    fn get_item(&self, key: &str) -> Option<String> {
        self.store.get(key).cloned()
    }

    fn set_item(&mut self, key: &str, value: &str) {
        self.store.insert(key.to_string(), value.to_string());
    }

    fn remove_item(&mut self, key: &str) {
        self.store.remove(key);
    }
}

#[test]
fn gb7_harness_source_contracts_and_feature_list() {
    let harness = read("botui/ui/suite/tests/webtest-gb7/00_harness.js");
    for needle in [
        "function test(name, fn) {",
        "function assert(condition, msg) {",
        "function readFile(relPath) {",
        "function fileExists(relPath) {",
        "function loadScript(relPath, sandbox) {",
        "function memoryStorage() {",
        "function report() {",
        "function finish() {",
        "module.exports = {",
        "var featureFiles = [",
    ] {
        require_text(&harness, needle, "GB7 harness contract");
    }
    assert_eq!(FEATURE_FILES.len(), 22, "featureFiles length");
    assert_eq!(all_js_files().len(), 21, "allJsFiles excludes desktop.html");
    let js_files = all_js_files();
    assert_eq!(js_files.get(js_files.len() - 1).copied(), Some("js/accessibility.js"));
    for path in FEATURE_FILES {
        assert!(harness_file_exists(*path), "{path} must exist directly or split");
    }
    assert!(suite_exists("desktop.html"), "desktop.html exists");
}

#[test]
fn gb7_harness_split_read_and_storage_behaviour() {
    // chat-send.js exists only as chat-send_a.js + chat-send_b.js.
    let logical = "chat/chat-send.js";
    assert!(!suite_exists(logical), "chat-send.js is split into parts");
    assert!(harness_file_exists(logical), "split fallback finds chat-send");
    let joined = harness_read(logical);
    let expected = format!(
        "{}\n{}",
        read("botui/ui/suite/chat/chat-send_a.js"),
        read("botui/ui/suite/chat/chat-send_b.js")
    );
    assert_eq!(joined, expected, "readFile joins _a and _b with a newline");
    assert!(!harness_file_exists("chat/does-not-exist.js"), "missing logical file");

    let mut storage = MemoryStorage::default();
    assert_eq!(storage.get_item("gb_usage_stats_enabled"), None);
    storage.set_item("gb_usage_stats_enabled", "true");
    assert_eq!(
        storage.get_item("gb_usage_stats_enabled"),
        Some("true".to_string())
    );
    storage.remove_item("gb_usage_stats_enabled");
    assert_eq!(storage.get_item("gb_usage_stats_enabled"), None);
}
