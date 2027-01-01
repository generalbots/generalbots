//! Converted feature test module (was `ui-tests-batch-79` / `src/bin/ui_tests_batch_79/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Rust port of eight offline botui UI regressions (batch 79).
//!
//! Mapped JavaScript tests:
//!   - botui/ui/suite/tests/issue_4128_docs_collab_retry_lifetime_offline.js
//!   - botui/ui/suite/tests/issue_4129_docs_shared_sidebar_offline.js
//!   - botui/ui/suite/tests/issue_4130_sheet_share_saved_workbook_offline.js
//!   - botui/ui/suite/tests/issue_4131_share_double_activation_offline.js
//!   - botui/ui/suite/tests/issue_4133_slides_files_scope_offline.js
//!   - botui/ui/suite/tests/issue_4134_notes_add_after_share_offline.js
//!   - botui/ui/suite/tests/issue_4135_notes_new_note_on_top_offline.js
//!   - botui/ui/suite/tests/issue_4136_notes_action_labels_offline.js
//!
//! Static guards read the shipped files with std::fs and regex. The DOM/VM
//! fixtures are reproduced with Rust state machines using std, regex and
//! serde_json only; no Node or Python process is spawned.

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "notes_add_model.rs"]
pub mod notes_add_model;

#[cfg(test)]
#[path = "notes_layout_model.rs"]
pub mod notes_layout_model;

#[cfg(test)]
#[path = "docs_collab_retry_lifetime.rs"]
pub mod docs_collab_retry_lifetime;

#[cfg(test)]
#[path = "docs_shared_sidebar.rs"]
pub mod docs_shared_sidebar;

#[cfg(test)]
#[path = "sheet_share_saved_workbook.rs"]
pub mod sheet_share_saved_workbook;

#[cfg(test)]
#[path = "share_double_activation.rs"]
pub mod share_double_activation;

#[cfg(test)]
#[path = "slides_files_scope.rs"]
pub mod slides_files_scope;

#[cfg(test)]
#[path = "notes_add_after_share.rs"]
pub mod notes_add_after_share;

#[cfg(test)]
#[path = "notes_new_note_on_top.rs"]
pub mod notes_new_note_on_top;

#[cfg(test)]
#[path = "notes_action_labels.rs"]
pub mod notes_action_labels;

