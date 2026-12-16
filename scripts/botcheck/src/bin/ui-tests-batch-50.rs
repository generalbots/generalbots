//! Offline Rust ports of eight botui regression tests (batch 50):
//!   * issue_3798_sheet_find_readonly_offline.js
//!   * issue_3799_docs_insert_dialogs_offline.js
//!   * issue_3799_office_task_dialog_offline.js
//!   * issue_3799_sheet_note_dialog_offline.js
//!   * issue_3799_sheet_rename_dialog_offline.js
//!   * issue_3799_slides_delete_confirm_offline.js
//!   * issue_3800_docs_find_queue_offline.js
//!   * issue_3800_docs_search_readonly_offline.js
//!
//! Each module reimplements the exercised DOM/VM/file assertions and fixtures
//! in Rust using std, regex and serde_json, without spawning node or python.

#[cfg(test)]
#[path = "ui_tests_batch_50/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_50/docs_doc.rs"]
mod docs_doc;

#[cfg(test)]
#[path = "ui_tests_batch_50/docs_model.rs"]
mod docs_model;

#[cfg(test)]
#[path = "ui_tests_batch_50/issue_3798_sheet_find_readonly.rs"]
mod issue_3798_sheet_find_readonly;

#[cfg(test)]
#[path = "ui_tests_batch_50/docs_authoring_model.rs"]
mod docs_authoring_model;

#[cfg(test)]
#[path = "ui_tests_batch_50/issue_3799_docs_insert_dialogs.rs"]
mod issue_3799_docs_insert_dialogs;

#[cfg(test)]
#[path = "ui_tests_batch_50/task_dialog_model.rs"]
mod task_dialog_model;

#[cfg(test)]
#[path = "ui_tests_batch_50/issue_3799_office_task_dialog.rs"]
mod issue_3799_office_task_dialog;

#[cfg(test)]
#[path = "ui_tests_batch_50/issue_3799_sheet_note_dialog.rs"]
mod issue_3799_sheet_note_dialog;

#[cfg(test)]
#[path = "ui_tests_batch_50/issue_3799_sheet_rename_dialog.rs"]
mod issue_3799_sheet_rename_dialog;

#[cfg(test)]
#[path = "ui_tests_batch_50/issue_3799_slides_delete_confirm.rs"]
mod issue_3799_slides_delete_confirm;

#[cfg(test)]
#[path = "ui_tests_batch_50/issue_3800_docs_find_queue.rs"]
mod issue_3800_docs_find_queue;

#[cfg(test)]
#[path = "ui_tests_batch_50/issue_3800_docs_search_readonly.rs"]
mod issue_3800_docs_search_readonly;

fn main() {
    println!(
        "ui-tests-batch-50 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-50"
    );
}
