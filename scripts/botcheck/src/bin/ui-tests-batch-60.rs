//! Offline Rust ports of eight botui regression tests (batch 60):
//!   * issue_3857_chat_edit_draft_offline.js
//!   * issue_3859_stream_copy_focus_offline.js
//!   * issue_3860_entity_chat_alt_c_offline.js
//!   * issue_3861_docs_ai_actions_offline.js
//!   * issue_3862_slides_ai_keyboard_offline.js
//!   * issue_3863_sheet_ai_dismiss_offline.js
//!   * issue_3864_mail_thread_target_offline.js
//!   * issue_3865_docs_enter_collab_offline.js
//!
//! Each module reimplements the exercised DOM/VM/file assertions and fixtures
//! in Rust using std, regex and serde_json, without spawning node or python.

#[cfg(test)]
#[path = "ui_tests_batch_60/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_60/stream_model.rs"]
mod stream_model;

#[cfg(test)]
#[path = "ui_tests_batch_60/docs_structure_dom.rs"]
mod docs_structure_dom;

#[cfg(test)]
#[path = "ui_tests_batch_60/docs_structure_model.rs"]
mod docs_structure_model;

#[cfg(test)]
#[path = "ui_tests_batch_60/issue_3857.rs"]
mod issue_3857;

#[cfg(test)]
#[path = "ui_tests_batch_60/issue_3859.rs"]
mod issue_3859;

#[cfg(test)]
#[path = "ui_tests_batch_60/issue_3860.rs"]
mod issue_3860;

#[cfg(test)]
#[path = "ui_tests_batch_60/issue_3861.rs"]
mod issue_3861;

#[cfg(test)]
#[path = "ui_tests_batch_60/issue_3862.rs"]
mod issue_3862;

#[cfg(test)]
#[path = "ui_tests_batch_60/issue_3863.rs"]
mod issue_3863;

#[cfg(test)]
#[path = "ui_tests_batch_60/issue_3864.rs"]
mod issue_3864;

#[cfg(test)]
#[path = "ui_tests_batch_60/issue_3865.rs"]
mod issue_3865;

fn main() {
    println!(
        "ui-tests-batch-60 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-60"
    );
}
