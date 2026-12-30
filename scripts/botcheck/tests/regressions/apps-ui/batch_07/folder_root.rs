//! Converted feature test module (was `ui-tests-batch-07` / `src/bin/ui_tests_batch_07/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Offline Rust ports of eight botui regression tests (#3593, #3596, #3601,
//! #3602, #3604, #3607, #3608, #3609).
//!
//! Each helper module reads the shipped JavaScript source as a contract and
//! reimplements the exercised DOM/VM/file behaviour in Rust so the assertions
//! run without spawning node or python.

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "data_table_grid_contract.rs"]
pub mod data_table_grid_contract;

#[cfg(test)]
#[path = "workspace_members_source_has_single_toggle_owner_and.rs"]
pub mod workspace_members_source_has_single_toggle_owner_and;

#[cfg(test)]
#[path = "diagram_outline_source_pins_vibe_adapter_and_aria.rs"]
pub mod diagram_outline_source_pins_vibe_adapter_and_aria;

#[cfg(test)]
#[path = "search_source_pins_distinction_preview_return_and.rs"]
pub mod search_source_pins_distinction_preview_return_and;

#[cfg(test)]
#[path = "bulk_selection_source_pins_scope_preview_and_retry.rs"]
pub mod bulk_selection_source_pins_scope_preview_and_retry;

#[cfg(test)]
#[path = "undo_preview_source_pins_plan_buckets_and_recovery.rs"]
pub mod undo_preview_source_pins_plan_buckets_and_recovery;

#[cfg(test)]
#[path = "date_consistency_source_pins_shared_civil_day.rs"]
pub mod date_consistency_source_pins_shared_civil_day;

#[cfg(test)]
#[path = "live_updates_source_pins_pause_focus_anchor_and.rs"]
pub mod live_updates_source_pins_pause_focus_anchor_and;

