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
#[path = "ui_tests_batch_96/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_96/docs_model_types.rs"]
mod docs_model_types;

#[cfg(test)]
#[path = "ui_tests_batch_96/docs_model_json.rs"]
mod docs_model_json;

#[cfg(test)]
#[path = "ui_tests_batch_96/docs_model_apply.rs"]
mod docs_model_apply;

#[cfg(test)]
#[path = "ui_tests_batch_96/docs_model_ops.rs"]
mod docs_model_ops;

#[cfg(test)]
#[path = "ui_tests_batch_96/docs_model_core.rs"]
mod docs_model_core;

#[cfg(test)]
#[path = "ui_tests_batch_96/docs_model_harness.rs"]
mod docs_model_harness;

#[cfg(test)]
#[path = "ui_tests_batch_96/docs_model_runtime.rs"]
mod docs_model_runtime;

#[cfg(test)]
#[path = "ui_tests_batch_96/docs_model_projections.rs"]
mod docs_model_projections;

#[cfg(test)]
#[path = "ui_tests_batch_96/docs_model_invariants.rs"]
mod docs_model_invariants;

#[cfg(test)]
#[path = "ui_tests_batch_96/docs_nav_core.rs"]
mod docs_nav_core;

#[cfg(test)]
#[path = "ui_tests_batch_96/docs_nav_pane.rs"]
mod docs_nav_pane;

#[cfg(test)]
#[path = "ui_tests_batch_96/docs_nav_bookmarks.rs"]
mod docs_nav_bookmarks;

#[cfg(test)]
#[path = "ui_tests_batch_96/docs_nav_quickparts.rs"]
mod docs_nav_quickparts;

#[cfg(test)]
#[path = "ui_tests_batch_96/docs_nav_entry.rs"]
mod docs_nav_entry;

#[cfg(test)]
#[path = "ui_tests_batch_96/docs_nav_harness.rs"]
mod docs_nav_harness;

#[cfg(test)]
#[path = "ui_tests_batch_96/docs_nav_dom.rs"]
mod docs_nav_dom;

#[cfg(test)]
#[path = "ui_tests_batch_96/docs_nav_runtime.rs"]
mod docs_nav_runtime;

#[cfg(test)]
#[path = "ui_tests_batch_96/docs_nav_deferred.rs"]
mod docs_nav_deferred;

fn main() {
    println!(
        "ui-tests-batch-96 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-96"
    );
}
