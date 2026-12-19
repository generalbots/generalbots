//! Offline Rust ports of eight botui regression tests (batch 54):
//!   * issue_3821_mail_swipe_cancel_offline.js
//!   * issue_3822_slides_mobile_insert_fields_offline.js
//!   * issue_3822_slides_mobile_insert_offline.js
//!   * issue_3823_sheet_mobile_font_offline.js
//!   * issue_3824_docs_mobile_find_offline.js
//!   * issue_3825_sheet_command_entries_offline.js
//!   * issue_3826_mail_attachment_conversation_offline.js
//!   * issue_3827_mail_forward_body_offline.js
//!
//! Each module reimplements the exercised CSS/DOM/VM assertions and fixtures
//! in Rust with std, regex and serde_json; no node or python process is spawned.
//! Live browser geometry (docs find at 390x844/390x390/360x300 and sheet
//! overflow click-through at 320/390/760px) remains UAT-only and is reported
//! as a gap rather than approximated.

#[cfg(test)]
#[path = "ui_tests_batch_54/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_54/swipe_model.rs"]
mod swipe_model;

#[cfg(test)]
#[path = "ui_tests_batch_54/attachment_model.rs"]
mod attachment_model;

#[cfg(test)]
#[path = "ui_tests_batch_54/forward_model.rs"]
mod forward_model;

#[cfg(test)]
#[path = "ui_tests_batch_54/issue_3821.rs"]
mod issue_3821;

#[cfg(test)]
#[path = "ui_tests_batch_54/issue_3822_fields.rs"]
mod issue_3822_fields;

#[cfg(test)]
#[path = "ui_tests_batch_54/issue_3822_layout.rs"]
mod issue_3822_layout;

#[cfg(test)]
#[path = "ui_tests_batch_54/issue_3823.rs"]
mod issue_3823;

#[cfg(test)]
#[path = "ui_tests_batch_54/issue_3824.rs"]
mod issue_3824;

#[cfg(test)]
#[path = "ui_tests_batch_54/issue_3825.rs"]
mod issue_3825;

#[cfg(test)]
#[path = "ui_tests_batch_54/issue_3826.rs"]
mod issue_3826;

#[cfg(test)]
#[path = "ui_tests_batch_54/issue_3827.rs"]
mod issue_3827;

fn main() {
    println!(
        "ui-tests-batch-54 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-54"
    );
}
