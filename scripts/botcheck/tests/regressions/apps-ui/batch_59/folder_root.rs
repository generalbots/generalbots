//! Converted feature test module (was `ui-tests-batch-59` / `src/bin/ui_tests_batch_59/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Offline Rust ports of eight botui regression tests (batch 59):
//!   * issue_3851_sheet_chat_cell_save_offline.js
//!   * issue_3852_chat_emphasis_offline.js
//!   * issue_3853_chat_ptbr_action_list_offline.js
//!   * issue_3854_chat_hard_break_offline.js
//!   * issue_3855_docs_translate_collab_html_offline.js
//!   * issue_3855_docs_translate_collab_offline.js
//!   * issue_3856_next_milestone_offline.js
//!   * issue_3856_status_panel_targets_offline.js
//!
//! Each module ports the exercised source contracts and behavioural fixtures
//! in Rust using std, regex and serde_json, without spawning node or python.

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "chat_model.rs"]
pub mod chat_model;

#[cfg(test)]
#[path = "docs_model.rs"]
pub mod docs_model;

#[cfg(test)]
#[path = "sheet_model.rs"]
pub mod sheet_model;

#[cfg(test)]
#[path = "css_model.rs"]
pub mod css_model;

#[cfg(test)]
#[path = "source_exposes_awaitable_cell_commit_and_honest.rs"]
pub mod source_exposes_awaitable_cell_commit_and_honest;

#[cfg(test)]
#[path = "source_removes_only_explicit_reasoning_before_inline.rs"]
pub mod source_removes_only_explicit_reasoning_before_inline;

#[cfg(test)]
#[path = "source_removes_sector_word_deletion_and_shares.rs"]
pub mod source_removes_sector_word_deletion_and_shares;

#[cfg(test)]
#[path = "source_preserves_inline_hard_breaks_and_drops_block.rs"]
pub mod source_preserves_inline_hard_breaks_and_drops_block;

#[cfg(test)]
#[path = "collab_contract.rs"]
pub mod collab_contract;

#[cfg(test)]
#[path = "source_replays_one_formatted_body_instead_of_plain.rs"]
pub mod source_replays_one_formatted_body_instead_of_plain;

#[cfg(test)]
#[path = "milestone.rs"]
pub mod milestone;

#[cfg(test)]
#[path = "milestone_targets.rs"]
pub mod milestone_targets;

