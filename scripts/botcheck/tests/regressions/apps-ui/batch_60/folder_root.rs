//! Converted feature test module (was `ui-tests-batch-60` / `src/bin/ui_tests_batch_60/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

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
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "stream_model.rs"]
pub mod stream_model;

#[cfg(test)]
#[path = "docs_structure_dom.rs"]
pub mod docs_structure_dom;

#[cfg(test)]
#[path = "docs_structure_model.rs"]
pub mod docs_structure_model;

#[cfg(test)]
#[path = "issue_3857.rs"]
pub mod issue_3857;

#[cfg(test)]
#[path = "issue_3859.rs"]
pub mod issue_3859;

#[cfg(test)]
#[path = "issue_3860.rs"]
pub mod issue_3860;

#[cfg(test)]
#[path = "issue_3861.rs"]
pub mod issue_3861;

#[cfg(test)]
#[path = "issue_3862.rs"]
pub mod issue_3862;

#[cfg(test)]
#[path = "issue_3863.rs"]
pub mod issue_3863;

#[cfg(test)]
#[path = "issue_3864.rs"]
pub mod issue_3864;

#[cfg(test)]
#[path = "issue_3865.rs"]
pub mod issue_3865;

