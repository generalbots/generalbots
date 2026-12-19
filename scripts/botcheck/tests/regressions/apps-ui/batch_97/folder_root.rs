//! Converted feature test module (was `ui-tests-batch-97` / `src/bin/ui_tests_batch_97/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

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
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "nav_doc_list_open.rs"]
pub mod nav_doc_list_open;

#[cfg(test)]
#[path = "docs_offline_model.rs"]
pub mod docs_offline_model;

#[cfg(test)]
#[path = "docs_offline.rs"]
pub mod docs_offline;

#[cfg(test)]
#[path = "docs_review_harness.rs"]
pub mod docs_review_harness;

#[cfg(test)]
#[path = "review_types.rs"]
pub mod review_types;

#[cfg(test)]
#[path = "review_core.rs"]
pub mod review_core;

#[cfg(test)]
#[path = "review_edits.rs"]
pub mod review_edits;

#[cfg(test)]
#[path = "review_diff.rs"]
pub mod review_diff;

#[cfg(test)]
#[path = "docs_review_state.rs"]
pub mod docs_review_state;

#[cfg(test)]
#[path = "docs_review_deferred.rs"]
pub mod docs_review_deferred;

#[cfg(test)]
#[path = "docs_structure_harness.rs"]
pub mod docs_structure_harness;

