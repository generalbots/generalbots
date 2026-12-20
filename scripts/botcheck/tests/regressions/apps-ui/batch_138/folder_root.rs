//! Converted feature test module (was `ui-tests-batch-138` / `src/bin/ui_tests_batch_138/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Rust ports for pending BotUI mobile-office and timezone suites (batch 138).
//!
//! Mapped JavaScript tests:
//!   - botui/ui/suite/tests/webtest-ui-mobile-office/10_docs_runtime.js
//!   - botui/ui/suite/tests/webtest-ui-mobile-office/11_slides_runtime.js
//!   - botui/ui/suite/tests/webtest-ui-mobile-office/12_desktop_gating.js
//!   - botui/ui/suite/tests/webtest-ui-mobile-office/13_sheet_overflow.js
//!   - botui/ui/suite/tests/webtest-ui-mobile-office/20_static_gaps.js
//!   - botui/ui/suite/tests/webtest-ui-timezone.js
//!   - botui/ui/suite/tests/webtest-ui-timezone/00_harness.js
//!   - botui/ui/suite/tests/webtest-ui-timezone/10_measure.js

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "docs_runtime.rs"]
pub mod docs_runtime;

#[cfg(test)]
#[path = "slides_model.rs"]
pub mod slides_model;

#[cfg(test)]
#[path = "slides_runtime.rs"]
pub mod slides_runtime;

#[cfg(test)]
#[path = "desktop_gating.rs"]
pub mod desktop_gating;

#[cfg(test)]
#[path = "sheet_overflow.rs"]
pub mod sheet_overflow;

#[cfg(test)]
#[path = "static_gaps.rs"]
pub mod static_gaps;

#[cfg(test)]
#[path = "timezone_entry.rs"]
pub mod timezone_entry;

#[cfg(test)]
#[path = "timezone_harness.rs"]
pub mod timezone_harness;

#[cfg(test)]
#[path = "timezone_measure.rs"]
pub mod timezone_measure;

