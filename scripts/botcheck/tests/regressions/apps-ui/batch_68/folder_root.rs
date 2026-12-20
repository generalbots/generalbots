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
#[path = "issue_3976.rs"]
pub mod issue_3976;

#[cfg(test)]
#[path = "issue_3977.rs"]
pub mod issue_3977;

#[cfg(test)]
#[path = "issue_3978.rs"]
pub mod issue_3978;

#[cfg(test)]
#[path = "issue_3980.rs"]
pub mod issue_3980;

#[cfg(test)]
#[path = "issue_3981.rs"]
pub mod issue_3981;

#[cfg(test)]
#[path = "issue_3987.rs"]
pub mod issue_3987;

#[cfg(test)]
#[path = "issue_3990.rs"]
pub mod issue_3990;

#[cfg(test)]
#[path = "issue_3991.rs"]
pub mod issue_3991;

