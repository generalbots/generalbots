//! Converted feature test module (was `ui-tests-batch-68` / `src/bin/ui_tests_batch_68/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Offline Rust ports of eight botui regression tests (batch 68):
//!   * issue_3976_approvals_view_race_offline.js
//!   * issue_3977_attendant_stale_transcript_offline.js
//!   * issue_3978_attendant_reply_draft_offline.js
//!   * issue_3980_sla_sweep_offline.js
//!   * issue_3981_terminal_find_wrap_offline.js
//!   * issue_3987_chat_draft_switch_offline.js
//!   * issue_3990_billing_date_defaults_offline.js
//!   * issue_3991_settings_find_labels_offline.js
//!
//! Each module reimplements the exercised DOM/VM/file assertions and fixtures
//! in Rust using std, regex and serde_json, without spawning node or python.

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "billing_dates.rs"]
pub mod billing_dates;

#[cfg(test)]
#[path = "first_completion_selects_its_case_and_stale_answer.rs"]
pub mod first_completion_selects_its_case_and_stale_answer;

#[cfg(test)]
#[path = "static_transcript_and_locale_contracts.rs"]
pub mod static_transcript_and_locale_contracts;

#[cfg(test)]
#[path = "second_sentence_survives_confirmation.rs"]
pub mod second_sentence_survives_confirmation;

#[cfg(test)]
#[path = "sweep_sends_no_client_timestamp.rs"]
pub mod sweep_sends_no_client_timestamp;

#[cfg(test)]
#[path = "terminal_find_wrap_matches_the_shipped_contract.rs"]
pub mod terminal_find_wrap_matches_the_shipped_contract;

#[cfg(test)]
#[path = "debounce_left_by_departing_thread_never_erases.rs"]
pub mod debounce_left_by_departing_thread_never_erases;

#[cfg(test)]
#[path = "civil_month_end_and_zone_fixtures.rs"]
pub mod civil_month_end_and_zone_fixtures;

#[cfg(test)]
#[path = "layout_preferences_results_name_each_own_toggle.rs"]
pub mod layout_preferences_results_name_each_own_toggle;

