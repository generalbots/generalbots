//! Rust port of `botui/tests/` pending lines 65-72 (batch 09).
//!
//! Mapped JS tests:
//!   * issue_3858_code_copy.test.js
//!   * issue_3985_learn_enroll_isolation.test.js
//!   * issue_4132_invite_draft.test.js
//!   * keyboard_composition.test.js
//!   * launcher_catalog_cleanup.test.js
//!   * launcher_prefs_scope.test.js
//!   * launcher_removed_apps.test.js
//!   * learn_enroll_refresh.test.js
//!
//! Each JS VM/DOM fixture is reimplemented in Rust with std + regex +
//! serde_json; no node or python process is spawned.

#[cfg(test)]
#[path = "ui_tests_batch_09/mod.rs"]
mod ui_tests_batch_09;

fn main() {
    println!("ui-tests-batch-09: run with `cargo test --bin ui-tests-batch-09`");
}
