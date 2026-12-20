//! Converted feature test module (was `ui-tests-batch-96` / `src/bin/ui_tests_batch_96/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Rust ports for pending BotUI regressions (batch 96).
//!
//! Mapped JavaScript tests from `scripts/botcheck/pending.txt` lines 729-736:
//!   - botui/ui/suite/tests/webtest-docs-model/00_harness.js
//!   - botui/ui/suite/tests/webtest-docs-model/10_model.js
//!   - botui/ui/suite/tests/webtest-docs-model/11_invariants.js
//!   - botui/ui/suite/tests/webtest-docs-nav.js
//!   - botui/ui/suite/tests/webtest-docs-nav/00_harness.js
//!   - botui/ui/suite/tests/webtest-docs-nav/01_dom.js
//!   - botui/ui/suite/tests/webtest-docs-nav/10_nav_runtime.js
//!   - botui/ui/suite/tests/webtest-docs-nav/11_nav_deferred.js

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "docs_model_types.rs"]
pub mod docs_model_types;

#[cfg(test)]
#[path = "docs_model_json.rs"]
pub mod docs_model_json;

#[cfg(test)]
#[path = "docs_model_apply.rs"]
pub mod docs_model_apply;

#[cfg(test)]
#[path = "docs_model_ops.rs"]
pub mod docs_model_ops;

#[cfg(test)]
#[path = "docs_model_core.rs"]
pub mod docs_model_core;

#[cfg(test)]
#[path = "docs_model_runtime.rs"]
pub mod docs_model_runtime;

#[cfg(test)]
#[path = "docs_model_projections.rs"]
pub mod docs_model_projections;

#[cfg(test)]
#[path = "docs_model_invariants.rs"]
pub mod docs_model_invariants;

#[cfg(test)]
#[path = "docs_nav_core.rs"]
pub mod docs_nav_core;

#[cfg(test)]
#[path = "docs_nav_pane.rs"]
pub mod docs_nav_pane;

#[cfg(test)]
#[path = "docs_nav_bookmarks.rs"]
pub mod docs_nav_bookmarks;

#[cfg(test)]
#[path = "docs_nav_quickparts.rs"]
pub mod docs_nav_quickparts;

#[cfg(test)]
#[path = "docs_nav_harness.rs"]
pub mod docs_nav_harness;

#[cfg(test)]
#[path = "docs_nav_runtime.rs"]
pub mod docs_nav_runtime;

#[cfg(test)]
#[path = "docs_nav_deferred.rs"]
pub mod docs_nav_deferred;

