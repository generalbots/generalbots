//! Converted feature test module (was `ui-tests-batch-42` / `src/bin/ui_tests_batch_42/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Rust port of botcheck pending batch 42 (lines 329-336):
//!   * issue_3731_offline.js
//!   * issue_3732_docs_draft_offline.js
//!   * issue_3733_offline.js
//!   * issue_3734_slides_reopen_offline.js
//!   * issue_3736_compatibility_matrix_offline.js
//!   * issue_3738_undo_isolation_offline.js
//!   * issue_3738_undo_replace_isolation_node.js
//!   * issue_3739_replace_all_runs_node.js
//!
//! DOM/VM/file assertions are reimplemented in Rust with std, regex,
//! serde_json and minimal fixtures; nothing spawns node or python.

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "docs_dom.rs"]
pub mod docs_dom;

#[cfg(test)]
#[path = "docs_match.rs"]
pub mod docs_match;

#[cfg(test)]
#[path = "docs_model.rs"]
pub mod docs_model;

#[cfg(test)]
#[path = "docs_preview.rs"]
pub mod docs_preview;

#[cfg(test)]
#[path = "issue_3731.rs"]
pub mod issue_3731;

#[cfg(test)]
#[path = "issue_3732.rs"]
pub mod issue_3732;

#[cfg(test)]
#[path = "issue_3733.rs"]
pub mod issue_3733;

#[cfg(test)]
#[path = "issue_3734.rs"]
pub mod issue_3734;

#[cfg(test)]
#[path = "issue_3736.rs"]
pub mod issue_3736;

#[cfg(test)]
#[path = "issue_3736_matrix.rs"]
pub mod issue_3736_matrix;

#[cfg(test)]
#[path = "issue_3738_offline.rs"]
pub mod issue_3738_offline;

#[cfg(test)]
#[path = "issue_3738_node.rs"]
pub mod issue_3738_node;

#[cfg(test)]
#[path = "issue_3739.rs"]
pub mod issue_3739;

