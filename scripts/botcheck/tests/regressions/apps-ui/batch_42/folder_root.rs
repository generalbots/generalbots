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
#[path = "sheet_open_source_guards_keep_previous_binding_and.rs"]
pub mod sheet_open_source_guards_keep_previous_binding_and;

#[cfg(test)]
#[path = "docs_draft_source_contracts.rs"]
pub mod docs_draft_source_contracts;

#[cfg(test)]
#[path = "mail_compose_source_blocks_send_on_unreadable.rs"]
pub mod mail_compose_source_blocks_send_on_unreadable;

#[cfg(test)]
#[path = "slides_reopen_source_contracts.rs"]
pub mod slides_reopen_source_contracts;

#[cfg(test)]
#[path = "importer_gates_and_dispatch_arms_are_present.rs"]
pub mod importer_gates_and_dispatch_arms_are_present;

#[cfg(test)]
#[path = "policy_allowlists_match_the_snapshot.rs"]
pub mod policy_allowlists_match_the_snapshot;

#[cfg(test)]
#[path = "shipped_nav_and_find_modules_expose_the_identity_api.rs"]
pub mod shipped_nav_and_find_modules_expose_the_identity_api;

#[cfg(test)]
#[path = "shipped_modules_expose_identity_and_undo_api.rs"]
pub mod shipped_modules_expose_identity_and_undo_api;

#[cfg(test)]
#[path = "fixture_previews_exactly_two_distinct_ranges.rs"]
pub mod fixture_previews_exactly_two_distinct_ranges;

