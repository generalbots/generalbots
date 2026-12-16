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
#[path = "ui_tests_batch_68/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_68/billing_dates.rs"]
mod billing_dates;

#[cfg(test)]
#[path = "ui_tests_batch_68/issue_3976.rs"]
mod issue_3976;

#[cfg(test)]
#[path = "ui_tests_batch_68/issue_3977.rs"]
mod issue_3977;

#[cfg(test)]
#[path = "ui_tests_batch_68/issue_3978.rs"]
mod issue_3978;

#[cfg(test)]
#[path = "ui_tests_batch_68/issue_3980.rs"]
mod issue_3980;

#[cfg(test)]
#[path = "ui_tests_batch_68/issue_3981.rs"]
mod issue_3981;

#[cfg(test)]
#[path = "ui_tests_batch_68/issue_3987.rs"]
mod issue_3987;

#[cfg(test)]
#[path = "ui_tests_batch_68/issue_3990.rs"]
mod issue_3990;

#[cfg(test)]
#[path = "ui_tests_batch_68/issue_3991.rs"]
mod issue_3991;

fn main() {
    println!(
        "ui-tests-batch-68 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-68"
    );
}
