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
#[path = "ui_tests_batch_125/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_125/ocr_bug_proofs.rs"]
mod ocr_bug_proofs;

#[cfg(test)]
#[path = "ui_tests_batch_125/reporting_entry.rs"]
mod reporting_entry;

#[cfg(test)]
#[path = "ui_tests_batch_125/reporting_harness.rs"]
mod reporting_harness;

#[cfg(test)]
#[path = "ui_tests_batch_125/reporting_model.rs"]
mod reporting_model;

#[cfg(test)]
#[path = "ui_tests_batch_125/reporting_core.rs"]
mod reporting_core;

#[cfg(test)]
#[path = "ui_tests_batch_125/reporting_validate.rs"]
mod reporting_validate;

#[cfg(test)]
#[path = "ui_tests_batch_125/reporting_print.rs"]
mod reporting_print;

#[cfg(test)]
#[path = "ui_tests_batch_125/reporting_preview.rs"]
mod reporting_preview;

#[cfg(test)]
#[path = "ui_tests_batch_125/reporting_dashboard.rs"]
mod reporting_dashboard;

#[cfg(test)]
#[path = "ui_tests_batch_125/reporting_schedule.rs"]
mod reporting_schedule;

#[cfg(test)]
#[path = "ui_tests_batch_125/reporting_boot_static.rs"]
mod reporting_boot_static;

#[cfg(test)]
#[path = "ui_tests_batch_125/structured_entry.rs"]
mod structured_entry;

#[cfg(test)]
#[path = "ui_tests_batch_125/structured_harness.rs"]
mod structured_harness;

#[cfg(test)]
#[path = "ui_tests_batch_125/structured_core.rs"]
mod structured_core;

#[cfg(test)]
#[path = "ui_tests_batch_125/structured_slicer_spark.rs"]
mod structured_slicer_spark;

#[cfg(test)]
#[path = "ui_tests_batch_125/structured_goalseek_scenarios.rs"]
mod structured_goalseek_scenarios;

fn main() {
    println!(
        "ui-tests-batch-125 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-125"
    );
}
