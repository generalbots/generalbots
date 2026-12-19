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
#[path = "ui_tests_batch_53/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_53/issue_3815.rs"]
mod issue_3815;

#[cfg(test)]
#[path = "ui_tests_batch_53/issue_3816.rs"]
mod issue_3816;

#[cfg(test)]
#[path = "ui_tests_batch_53/issue_3817.rs"]
mod issue_3817;

#[cfg(test)]
#[path = "ui_tests_batch_53/issue_3818_world.rs"]
mod issue_3818_world;

#[cfg(test)]
#[path = "ui_tests_batch_53/issue_3818.rs"]
mod issue_3818;

#[cfg(test)]
#[path = "ui_tests_batch_53/issue_3819_fixture.rs"]
mod issue_3819_fixture;

#[cfg(test)]
#[path = "ui_tests_batch_53/issue_3819.rs"]
mod issue_3819;

#[cfg(test)]
#[path = "ui_tests_batch_53/issue_3820.rs"]
mod issue_3820;

fn main() {
    println!(
        "ui-tests-batch-53 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-53"
    );
}
