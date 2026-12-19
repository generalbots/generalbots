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
#[path = "ui_tests_batch_42/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_42/docs_dom.rs"]
mod docs_dom;

#[cfg(test)]
#[path = "ui_tests_batch_42/docs_match.rs"]
mod docs_match;

#[cfg(test)]
#[path = "ui_tests_batch_42/docs_model.rs"]
mod docs_model;

#[cfg(test)]
#[path = "ui_tests_batch_42/docs_preview.rs"]
mod docs_preview;

#[cfg(test)]
#[path = "ui_tests_batch_42/issue_3731.rs"]
mod issue_3731;

#[cfg(test)]
#[path = "ui_tests_batch_42/issue_3732.rs"]
mod issue_3732;

#[cfg(test)]
#[path = "ui_tests_batch_42/issue_3733.rs"]
mod issue_3733;

#[cfg(test)]
#[path = "ui_tests_batch_42/issue_3734.rs"]
mod issue_3734;

#[cfg(test)]
#[path = "ui_tests_batch_42/issue_3736.rs"]
mod issue_3736;

#[cfg(test)]
#[path = "ui_tests_batch_42/issue_3736_matrix.rs"]
mod issue_3736_matrix;

#[cfg(test)]
#[path = "ui_tests_batch_42/issue_3738_offline.rs"]
mod issue_3738_offline;

#[cfg(test)]
#[path = "ui_tests_batch_42/issue_3738_node.rs"]
mod issue_3738_node;

#[cfg(test)]
#[path = "ui_tests_batch_42/issue_3739.rs"]
mod issue_3739;

fn main() {
    println!(
        "ui-tests-batch-42 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-42"
    );
}
