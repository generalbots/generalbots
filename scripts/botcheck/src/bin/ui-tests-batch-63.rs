//! Offline Rust ports of eight botui regression tests (batch 63):
//!   * issue_3884_slides_fullscreen_dialogs_offline.js
//!   * issue_3886_clock_timer_validation_offline.js
//!   * issue_3887_mail_smart_reply_context_offline.js
//!   * issue_3888_mail_autoreply_save_offline.js
//!   * issue_3889_mail_autoreply_validation_offline.js
//!   * issue_3891_mail_rule_condition_offline.js
//!   * issue_3892_mail_rules_empty_error_offline.js
//!   * issue_3893_sheet_replace_all_owner_offline.js
//!
//! Each module ports the static guards and VM/DOM behavior into Rust state
//! machines using only std, regex and serde_json. No Node or Python is run.

#[cfg(test)]
#[path = "ui_tests_batch_63/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_63/autoresponder.rs"]
mod autoresponder;

#[cfg(test)]
#[path = "ui_tests_batch_63/issue_3884.rs"]
mod issue_3884;

#[cfg(test)]
#[path = "ui_tests_batch_63/issue_3886.rs"]
mod issue_3886;

#[cfg(test)]
#[path = "ui_tests_batch_63/mail_smart_reply.rs"]
mod mail_smart_reply;

#[cfg(test)]
#[path = "ui_tests_batch_63/issue_3887.rs"]
mod issue_3887;

#[cfg(test)]
#[path = "ui_tests_batch_63/issue_3888.rs"]
mod issue_3888;

#[cfg(test)]
#[path = "ui_tests_batch_63/issue_3889.rs"]
mod issue_3889;

#[cfg(test)]
#[path = "ui_tests_batch_63/issue_3891.rs"]
mod issue_3891;

#[cfg(test)]
#[path = "ui_tests_batch_63/issue_3892.rs"]
mod issue_3892;

#[cfg(test)]
#[path = "ui_tests_batch_63/issue_3893.rs"]
mod issue_3893;

fn main() {
    println!(
        "ui-tests-batch-63 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-63"
    );
}
