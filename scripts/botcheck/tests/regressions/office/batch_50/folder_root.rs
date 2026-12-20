//! Converted feature test module (was `ui-tests-batch-50` / `src/bin/ui_tests_batch_50/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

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
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "docs_doc.rs"]
pub mod docs_doc;

#[cfg(test)]
#[path = "docs_model.rs"]
pub mod docs_model;

#[cfg(test)]
#[path = "issue_3798_sheet_find_readonly.rs"]
pub mod issue_3798_sheet_find_readonly;

#[cfg(test)]
#[path = "docs_authoring_model.rs"]
pub mod docs_authoring_model;

#[cfg(test)]
#[path = "issue_3799_docs_insert_dialogs.rs"]
pub mod issue_3799_docs_insert_dialogs;

#[cfg(test)]
#[path = "task_dialog_model.rs"]
pub mod task_dialog_model;

#[cfg(test)]
#[path = "issue_3799_office_task_dialog.rs"]
pub mod issue_3799_office_task_dialog;

#[cfg(test)]
#[path = "issue_3799_sheet_note_dialog.rs"]
pub mod issue_3799_sheet_note_dialog;

#[cfg(test)]
#[path = "issue_3799_sheet_rename_dialog.rs"]
pub mod issue_3799_sheet_rename_dialog;

#[cfg(test)]
#[path = "issue_3799_slides_delete_confirm.rs"]
pub mod issue_3799_slides_delete_confirm;

#[cfg(test)]
#[path = "issue_3800_docs_find_queue.rs"]
pub mod issue_3800_docs_find_queue;

#[cfg(test)]
#[path = "issue_3800_docs_search_readonly.rs"]
pub mod issue_3800_docs_search_readonly;

