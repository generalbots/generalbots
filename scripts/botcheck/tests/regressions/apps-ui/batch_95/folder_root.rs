//! Converted feature test module (was `ui-tests-batch-95` / `src/bin/ui_tests_batch_95/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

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
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "large_model.rs"]
pub mod large_model;

#[cfg(test)]
#[path = "layout_geometry.rs"]
pub mod layout_geometry;

#[cfg(test)]
#[path = "layout_rules.rs"]
pub mod layout_rules;

#[cfg(test)]
#[path = "layout_pages.rs"]
pub mod layout_pages;

#[cfg(test)]
#[path = "layout_paginate.rs"]
pub mod layout_paginate;

#[cfg(test)]
#[path = "docs_large_save.rs"]
pub mod docs_large_save;

#[cfg(test)]
#[path = "docs_large_degradation_baseline.rs"]
pub mod docs_large_degradation_baseline;

#[cfg(test)]
#[path = "docs_large_inspector.rs"]
pub mod docs_large_inspector;

#[cfg(test)]
#[path = "docs_large_deferred.rs"]
pub mod docs_large_deferred;

#[cfg(test)]
#[path = "docs_layout.rs"]
pub mod docs_layout;

#[cfg(test)]
#[path = "docs_layout_pagination.rs"]
pub mod docs_layout_pagination;

