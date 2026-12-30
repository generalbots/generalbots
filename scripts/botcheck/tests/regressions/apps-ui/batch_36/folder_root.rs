//! Converted feature test module (was `ui-tests-batch-36` / `src/bin/ui_tests_batch_36/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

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
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "fraud_source_scopes_tab_and_modal_work_to_the_owning.rs"]
pub mod fraud_source_scopes_tab_and_modal_work_to_the_owning;

#[cfg(test)]
#[path = "shared_states_source_owns_roles_skeletons_and.rs"]
pub mod shared_states_source_owns_roles_skeletons_and;

#[cfg(test)]
#[path = "dom_states.rs"]
pub mod dom_states;

#[cfg(test)]
#[path = "app_fixtures.rs"]
pub mod app_fixtures;

#[cfg(test)]
#[path = "fraud_fixture.rs"]
pub mod fraud_fixture;

#[cfg(test)]
#[path = "object_block.rs"]
pub mod object_block;

#[cfg(test)]
#[path = "one_shared_definition_per_common_action.rs"]
pub mod one_shared_definition_per_common_action;

#[cfg(test)]
#[path = "scientific_keys_keep_the_complete_entry_row.rs"]
pub mod scientific_keys_keep_the_complete_entry_row;

#[cfg(test)]
#[path = "clock_contract.rs"]
pub mod clock_contract;

#[cfg(test)]
#[path = "notepad_contract.rs"]
pub mod notepad_contract;

#[cfg(test)]
#[path = "notes_pin.rs"]
pub mod notes_pin;

#[cfg(test)]
#[path = "lists_import.rs"]
pub mod lists_import;

