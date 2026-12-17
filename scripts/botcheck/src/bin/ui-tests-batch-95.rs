//! Rust ports for pending BotUI regressions (batch 95).
//!
//! Mapped JavaScript tests:
//!   - botui/ui/suite/tests/webtest-docs-large/11_save.js
//!   - botui/ui/suite/tests/webtest-docs-large/12_degradation_baseline.js
//!   - botui/ui/suite/tests/webtest-docs-large/13_inspector.js
//!   - botui/ui/suite/tests/webtest-docs-large/14_deferred.js
//!   - botui/ui/suite/tests/webtest-docs-layout.js
//!   - botui/ui/suite/tests/webtest-docs-layout/00_harness.js
//!   - botui/ui/suite/tests/webtest-docs-layout/10_layout.js
//!   - botui/ui/suite/tests/webtest-docs-model.js

#[cfg(test)]
#[path = "ui_tests_batch_95/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_95/large_model.rs"]
mod large_model;

#[cfg(test)]
#[path = "ui_tests_batch_95/layout_geometry.rs"]
mod layout_geometry;

#[cfg(test)]
#[path = "ui_tests_batch_95/layout_rules.rs"]
mod layout_rules;

#[cfg(test)]
#[path = "ui_tests_batch_95/layout_pages.rs"]
mod layout_pages;

#[cfg(test)]
#[path = "ui_tests_batch_95/layout_paginate.rs"]
mod layout_paginate;

#[cfg(test)]
#[path = "ui_tests_batch_95/docs_large_save.rs"]
mod docs_large_save;

#[cfg(test)]
#[path = "ui_tests_batch_95/docs_large_degradation_baseline.rs"]
mod docs_large_degradation_baseline;

#[cfg(test)]
#[path = "ui_tests_batch_95/docs_large_inspector.rs"]
mod docs_large_inspector;

#[cfg(test)]
#[path = "ui_tests_batch_95/docs_large_deferred.rs"]
mod docs_large_deferred;

#[cfg(test)]
#[path = "ui_tests_batch_95/docs_layout.rs"]
mod docs_layout;

#[cfg(test)]
#[path = "ui_tests_batch_95/docs_layout_pagination.rs"]
mod docs_layout_pagination;

#[cfg(test)]
#[path = "ui_tests_batch_95/docs_layout_harness.rs"]
mod docs_layout_harness;

#[cfg(test)]
#[path = "ui_tests_batch_95/docs_model.rs"]
mod docs_model;

fn main() {
    println!(
        "ui-tests-batch-95 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-95"
    );
}
