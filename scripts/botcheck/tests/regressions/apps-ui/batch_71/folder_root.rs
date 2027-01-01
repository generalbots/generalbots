//! Converted feature test module (was `ui-tests-batch-71` / `src/bin/ui_tests_batch_71/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Offline Rust ports of eight botui regression tests (batch 71):
//!   * issue_4023_pos_quantity_edit_offline.js
//!   * issue_4024_calculator_sign_offline.js
//!   * issue_4028_notepad_export_offline.js
//!   * issue_4030_notes_groups_offline.js
//!   * issue_4030_notes_groups_stub_dom.js
//!   * issue_4031_notes_reminders_offline.js
//!   * issue_4036_translation_stale_save_offline.js
//!   * issue_4038_timeclock_submit_offline.js
//!
//! Each module ports the exercised source contracts and behavioural fixtures
//! in Rust using std, regex and serde_json, without spawning node or python.

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "notepad_export_types.rs"]
pub mod notepad_export_types;

#[cfg(test)]
#[path = "pos_quantity_model.rs"]
pub mod pos_quantity_model;

#[cfg(test)]
#[path = "timeclock_model.rs"]
pub mod timeclock_model;

#[cfg(test)]
#[path = "invalid_quantities_keep_line_total_recovery_and.rs"]
pub mod invalid_quantities_keep_line_total_recovery_and;

#[cfg(test)]
#[path = "pos_4325_model.rs"]
pub mod pos_4325_model;

#[cfg(test)]
#[path = "invalid_quantity_entries_keep_line_total_recovery.rs"]
pub mod invalid_quantity_entries_keep_line_total_recovery;

#[cfg(test)]
#[path = "calculator_sign_toggle_matches_every_expression_case.rs"]
pub mod calculator_sign_toggle_matches_every_expression_case;

#[cfg(test)]
#[path = "notepad_export_model.rs"]
pub mod notepad_export_model;

#[cfg(test)]
#[path = "notepad_export_catalogs_and_sources_contract.rs"]
pub mod notepad_export_catalogs_and_sources_contract;

#[cfg(test)]
#[path = "notes_groups_stub.rs"]
pub mod notes_groups_stub;

#[cfg(test)]
#[path = "notes_groups_acceptance_journey.rs"]
pub mod notes_groups_acceptance_journey;

#[cfg(test)]
#[path = "stub_dom.rs"]
pub mod stub_dom;

#[cfg(test)]
#[path = "notes_reminders_model.rs"]
pub mod notes_reminders_model;

#[cfg(test)]
#[path = "reminders_sources_and_catalogs_contract.rs"]
pub mod reminders_sources_and_catalogs_contract;

#[cfg(test)]
#[path = "stale_segment_reply_preserves_newer_typing.rs"]
pub mod stale_segment_reply_preserves_newer_typing;

#[cfg(test)]
#[path = "timeclock_source_contract_is_present.rs"]
pub mod timeclock_source_contract_is_present;

