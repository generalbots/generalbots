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
#[path = "issue_3851.rs"]
pub mod issue_3851;

#[cfg(test)]
#[path = "issue_3852.rs"]
pub mod issue_3852;

#[cfg(test)]
#[path = "issue_3853.rs"]
pub mod issue_3853;

#[cfg(test)]
#[path = "issue_3854.rs"]
pub mod issue_3854;

#[cfg(test)]
#[path = "issue_3855_collab.rs"]
pub mod issue_3855_collab;

#[cfg(test)]
#[path = "issue_3855_html.rs"]
pub mod issue_3855_html;

#[cfg(test)]
#[path = "issue_3856_milestone.rs"]
pub mod issue_3856_milestone;

#[cfg(test)]
#[path = "issue_3856_targets.rs"]
pub mod issue_3856_targets;

