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
#[path = "ui_tests_batch_39/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_39/html_parse.rs"]
mod html_parse;

#[cfg(test)]
#[path = "ui_tests_batch_39/model.rs"]
mod model;

#[cfg(test)]
#[path = "ui_tests_batch_39/anchors.rs"]
mod anchors;

#[cfg(test)]
#[path = "ui_tests_batch_39/outline.rs"]
mod outline;

#[cfg(test)]
#[path = "ui_tests_batch_39/heights.rs"]
mod heights;

#[cfg(test)]
#[path = "ui_tests_batch_39/editor.rs"]
mod editor;

#[cfg(test)]
#[path = "ui_tests_batch_39/editor_ops.rs"]
mod editor_ops;

#[cfg(test)]
#[path = "ui_tests_batch_39/conflict_model.rs"]
mod conflict_model;

#[cfg(test)]
#[path = "ui_tests_batch_39/conflict_guard.rs"]
mod conflict_guard;

#[cfg(test)]
#[path = "ui_tests_batch_39/issue_3709_revision.rs"]
mod issue_3709_revision;

#[cfg(test)]
#[path = "ui_tests_batch_39/issue_3709_anchors.rs"]
mod issue_3709_anchors;

#[cfg(test)]
#[path = "ui_tests_batch_39/issue_3709_outline.rs"]
mod issue_3709_outline;

#[cfg(test)]
#[path = "ui_tests_batch_39/issue_3709_heights.rs"]
mod issue_3709_heights;

#[cfg(test)]
#[path = "ui_tests_batch_39/issue_3710_autosave.rs"]
mod issue_3710_autosave;

#[cfg(test)]
#[path = "ui_tests_batch_39/issue_3710_conflict_model.rs"]
mod issue_3710_conflict_model;

fn main() {
    println!(
        "ui-tests-batch-39 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-39"
    );
}
