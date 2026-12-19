//! Converted feature test module (was `ui-tests-batch-39` / `src/bin/ui_tests_batch_39/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Offline Rust ports of the #3709/#3710 Docs regression tests (batch 39):
//!   * issue_3709_docs_virtual.js
//!   * issue_3709_docs_virtual/00_harness.js (fixtures/helpers)
//!   * issue_3709_docs_virtual/10_revision.js
//!   * issue_3709_docs_virtual/20_anchors.js
//!   * issue_3709_docs_virtual/30_outline.js
//!   * issue_3709_docs_virtual/40_heights.js
//!   * issue_3710_docs_autosave_conditional_offline.js
//!   * issue_3710_docs_conflict_model.js (deterministic server fixture/helper)
//!
//! The runtime assertions are reimplemented against a Rust port of the Docs
//! virtual model/editor and the conflict guard using std, regex and serde_json.
//! Source-shaped checks mirror the STATIC assertions in the original scripts.

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "html_parse.rs"]
pub mod html_parse;

#[cfg(test)]
#[path = "model.rs"]
pub mod model;

#[cfg(test)]
#[path = "anchors.rs"]
pub mod anchors;

#[cfg(test)]
#[path = "outline.rs"]
pub mod outline;

#[cfg(test)]
#[path = "heights.rs"]
pub mod heights;

#[cfg(test)]
#[path = "editor.rs"]
pub mod editor;

#[cfg(test)]
#[path = "editor_ops.rs"]
pub mod editor_ops;

#[cfg(test)]
#[path = "conflict_model.rs"]
pub mod conflict_model;

#[cfg(test)]
#[path = "conflict_guard.rs"]
pub mod conflict_guard;

#[cfg(test)]
#[path = "issue_3709_revision.rs"]
pub mod issue_3709_revision;

#[cfg(test)]
#[path = "issue_3709_anchors.rs"]
pub mod issue_3709_anchors;

#[cfg(test)]
#[path = "issue_3709_outline.rs"]
pub mod issue_3709_outline;

#[cfg(test)]
#[path = "issue_3709_heights.rs"]
pub mod issue_3709_heights;

#[cfg(test)]
#[path = "issue_3710_autosave.rs"]
pub mod issue_3710_autosave;

#[cfg(test)]
#[path = "issue_3710_conflict_model.rs"]
pub mod issue_3710_conflict_model;

