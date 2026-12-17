//! Rust ports for pending BotUI regressions (batch 97).
//!
//! Mapped JavaScript tests from `scripts/botcheck/pending.txt` lines 737-744:
//!   - botui/ui/suite/tests/webtest-docs-nav/12_doc_list_open.js
//!   - botui/ui/suite/tests/webtest-docs-offline.js
//!   - botui/ui/suite/tests/webtest-docs-review.js
//!   - botui/ui/suite/tests/webtest-docs-review/00_harness.js
//!   - botui/ui/suite/tests/webtest-docs-review/10_review.js
//!   - botui/ui/suite/tests/webtest-docs-review/11_review_deferred.js
//!   - botui/ui/suite/tests/webtest-docs-structure.js
//!   - botui/ui/suite/tests/webtest-docs-structure/00_harness.js

#[cfg(test)]
#[path = "ui_tests_batch_97/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_97/nav_doc_list_open.rs"]
mod nav_doc_list_open;

#[cfg(test)]
#[path = "ui_tests_batch_97/docs_offline_model.rs"]
mod docs_offline_model;

#[cfg(test)]
#[path = "ui_tests_batch_97/docs_offline.rs"]
mod docs_offline;

#[cfg(test)]
#[path = "ui_tests_batch_97/docs_review_entry.rs"]
mod docs_review_entry;

#[cfg(test)]
#[path = "ui_tests_batch_97/docs_review_harness.rs"]
mod docs_review_harness;

#[cfg(test)]
#[path = "ui_tests_batch_97/review_types.rs"]
mod review_types;

#[cfg(test)]
#[path = "ui_tests_batch_97/review_core.rs"]
mod review_core;

#[cfg(test)]
#[path = "ui_tests_batch_97/review_edits.rs"]
mod review_edits;

#[cfg(test)]
#[path = "ui_tests_batch_97/review_diff.rs"]
mod review_diff;

#[cfg(test)]
#[path = "ui_tests_batch_97/docs_review_state.rs"]
mod docs_review_state;

#[cfg(test)]
#[path = "ui_tests_batch_97/docs_review_deferred.rs"]
mod docs_review_deferred;

#[cfg(test)]
#[path = "ui_tests_batch_97/docs_structure_entry.rs"]
mod docs_structure_entry;

#[cfg(test)]
#[path = "ui_tests_batch_97/docs_structure_harness.rs"]
mod docs_structure_harness;

fn main() {
    println!(
        "ui-tests-batch-97 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-97"
    );
}
