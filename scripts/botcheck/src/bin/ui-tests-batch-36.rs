//! Offline Rust ports of eight botui regression tests (batch 36):
//!   * issue_3673_multi_window_isolation.js
//!   * issue_3674_shared_states_offline.js
//!   * issue_3675_shared_command_names_offline.js
//!   * issue_3679_offline.js
//!   * issue_3684_clock_workband_offline.js
//!   * issue_3684_notepad_bar_wrap_offline.js
//!   * issue_3684_notes_pin_offline.js
//!   * issue_3686_lists_import_offline.js
//!
//! Each module reimplements the exercised DOM/VM/file assertions and fixtures
//! in Rust using std, regex and serde_json, without spawning node or python.

#[cfg(test)]
#[path = "ui_tests_batch_36/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_36/issue_3673.rs"]
mod issue_3673;

#[cfg(test)]
#[path = "ui_tests_batch_36/issue_3674.rs"]
mod issue_3674;

#[cfg(test)]
#[path = "ui_tests_batch_36/dom_states.rs"]
mod dom_states;

#[cfg(test)]
#[path = "ui_tests_batch_36/app_fixtures.rs"]
mod app_fixtures;

#[cfg(test)]
#[path = "ui_tests_batch_36/fraud_fixture.rs"]
mod fraud_fixture;

#[cfg(test)]
#[path = "ui_tests_batch_36/issue_3675_registry.rs"]
mod issue_3675_registry;

#[cfg(test)]
#[path = "ui_tests_batch_36/issue_3675.rs"]
mod issue_3675;

#[cfg(test)]
#[path = "ui_tests_batch_36/issue_3679.rs"]
mod issue_3679;

#[cfg(test)]
#[path = "ui_tests_batch_36/issue_3684_clock.rs"]
mod issue_3684_clock;

#[cfg(test)]
#[path = "ui_tests_batch_36/issue_3684_notepad.rs"]
mod issue_3684_notepad;

#[cfg(test)]
#[path = "ui_tests_batch_36/issue_3684_notes_pin.rs"]
mod issue_3684_notes_pin;

#[cfg(test)]
#[path = "ui_tests_batch_36/issue_3686_lists_import.rs"]
mod issue_3686_lists_import;

fn main() {
    println!(
        "ui-tests-batch-36 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-36"
    );
}
