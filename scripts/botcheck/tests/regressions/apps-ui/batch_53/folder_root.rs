//! Converted feature test module (was `ui-tests-batch-53` / `src/bin/ui_tests_batch_53/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Offline Rust ports of eight botui regression tests (batch 53):
//!   * issue_3815_mail_double_send_offline.js
//!   * issue_3816_mail_new_after_send_offline.js
//!   * issue_3817_mail_cc_bcc_restore_offline.js
//!   * issue_3818_mail_suggest_world.js (fixture)
//!   * issue_3818_mail_suggestion_hit_offline.js
//!   * issue_3819_mail_move_fixture.js (fixture)
//!   * issue_3819_mail_move_recipient_offline.js
//!   * issue_3820_mail_short_compose_offline.js
//!
//! Each module reimplements the exercised DOM/fixture assertions and shipped
//! source contracts in Rust using std, regex and serde_json, without spawning
//! node or python.

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "issue_3815.rs"]
pub mod issue_3815;

#[cfg(test)]
#[path = "issue_3816.rs"]
pub mod issue_3816;

#[cfg(test)]
#[path = "issue_3817.rs"]
pub mod issue_3817;

#[cfg(test)]
#[path = "issue_3818_world.rs"]
pub mod issue_3818_world;

#[cfg(test)]
#[path = "issue_3818.rs"]
pub mod issue_3818;

#[cfg(test)]
#[path = "issue_3819_fixture.rs"]
pub mod issue_3819_fixture;

#[cfg(test)]
#[path = "issue_3819.rs"]
pub mod issue_3819;

#[cfg(test)]
#[path = "issue_3820.rs"]
pub mod issue_3820;

