//! Converted feature test module (was `ui-tests-batch-125` / `src/bin/ui_tests_batch_125/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Rust ports for pending BotUI regressions (batch 125).
//!
//! Mapped JavaScript tests (scripts/botcheck/pending.txt lines 961-968):
//!   - botui/ui/suite/tests/webtest-sheet-ocr/40_bug_proofs.js
//!   - botui/ui/suite/tests/webtest-sheet-reporting.js
//!   - botui/ui/suite/tests/webtest-sheet-reporting/00_harness.js
//!   - botui/ui/suite/tests/webtest-sheet-reporting/10_reporting.js
//!   - botui/ui/suite/tests/webtest-sheet-reporting/11_reporting_more.js
//!   - botui/ui/suite/tests/webtest-sheet-structured.js
//!   - botui/ui/suite/tests/webtest-sheet-structured/00_harness.js
//!   - botui/ui/suite/tests/webtest-sheet-structured/10_structured.js
//!
//! The JavaScript suites execute shipped modules inside a Node `vm` sandbox.
//! These ports use std/regex/serde_json only and never spawn Node/Python or a
//! JS VM. Runtime assertions are mirrored by pure-Rust fixture models plus
//! static source contracts against the shipped modules; vm/DOM execution
//! remains a reported gap.

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "ocr_bug_proofs.rs"]
pub mod ocr_bug_proofs;

#[cfg(test)]
#[path = "reporting_harness.rs"]
pub mod reporting_harness;

#[cfg(test)]
#[path = "reporting_model.rs"]
pub mod reporting_model;

#[cfg(test)]
#[path = "reporting_core.rs"]
pub mod reporting_core;

#[cfg(test)]
#[path = "reporting_validate.rs"]
pub mod reporting_validate;

#[cfg(test)]
#[path = "reporting_print.rs"]
pub mod reporting_print;

#[cfg(test)]
#[path = "reporting_preview.rs"]
pub mod reporting_preview;

#[cfg(test)]
#[path = "reporting_dashboard.rs"]
pub mod reporting_dashboard;

#[cfg(test)]
#[path = "reporting_schedule.rs"]
pub mod reporting_schedule;

#[cfg(test)]
#[path = "reporting_boot_static.rs"]
pub mod reporting_boot_static;

#[cfg(test)]
#[path = "structured_harness.rs"]
pub mod structured_harness;

#[cfg(test)]
#[path = "structured_core.rs"]
pub mod structured_core;

#[cfg(test)]
#[path = "structured_slicer_spark.rs"]
pub mod structured_slicer_spark;

#[cfg(test)]
#[path = "structured_goalseek_scenarios.rs"]
pub mod structured_goalseek_scenarios;

