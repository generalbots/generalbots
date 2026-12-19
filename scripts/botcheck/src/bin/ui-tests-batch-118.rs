//! Rust ports for pending BotUI regressions (batch 118).
//!
//! Mapped JavaScript tests:
//!   - botui/ui/suite/tests/webtest-sheet-a11y/00_harness.js
//!   - botui/ui/suite/tests/webtest-sheet-a11y/10_checker.js
//!   - botui/ui/suite/tests/webtest-sheet-audit.js
//!   - botui/ui/suite/tests/webtest-sheet-audit/00_harness.js
//!   - botui/ui/suite/tests/webtest-sheet-audit/10_graph.js
//!   - botui/ui/suite/tests/webtest-sheet-audit/20_eval.js
//!   - botui/ui/suite/tests/webtest-sheet-audit/30_reports.js
//!   - botui/ui/suite/tests/webtest-sheet-audit/40_ui.js

#[cfg(test)]
#[path = "ui_tests_batch_118/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_118/sheet_a11y_harness.rs"]
mod sheet_a11y_harness;

#[cfg(test)]
#[path = "ui_tests_batch_118/sheet_a11y_impl.rs"]
mod sheet_a11y_impl;

#[cfg(test)]
#[path = "ui_tests_batch_118/sheet_a11y_checker.rs"]
mod sheet_a11y_checker;

#[cfg(test)]
#[path = "ui_tests_batch_118/sheet_audit_runner.rs"]
mod sheet_audit_runner;

#[cfg(test)]
#[path = "ui_tests_batch_118/sheet_audit_harness.rs"]
mod sheet_audit_harness;

#[cfg(test)]
#[path = "ui_tests_batch_118/audit_graph_core.rs"]
mod audit_graph_core;

#[cfg(test)]
#[path = "ui_tests_batch_118/audit_graph_model.rs"]
mod audit_graph_model;

#[cfg(test)]
#[path = "ui_tests_batch_118/sheet_audit_graph.rs"]
mod sheet_audit_graph;

#[cfg(test)]
#[path = "ui_tests_batch_118/audit_eval_value.rs"]
mod audit_eval_value;

#[cfg(test)]
#[path = "ui_tests_batch_118/audit_eval_parse.rs"]
mod audit_eval_parse;

#[cfg(test)]
#[path = "ui_tests_batch_118/audit_eval_engine.rs"]
mod audit_eval_engine;

#[cfg(test)]
#[path = "ui_tests_batch_118/audit_eval_ops.rs"]
mod audit_eval_ops;

#[cfg(test)]
#[path = "ui_tests_batch_118/sheet_audit_eval.rs"]
mod sheet_audit_eval;

#[cfg(test)]
#[path = "ui_tests_batch_118/sheet_audit_reports.rs"]
mod sheet_audit_reports;

#[cfg(test)]
#[path = "ui_tests_batch_118/audit_reports_impl.rs"]
mod audit_reports_impl;

#[cfg(test)]
#[path = "ui_tests_batch_118/sheet_audit_ui.rs"]
mod sheet_audit_ui;

#[cfg(test)]
#[path = "ui_tests_batch_118/sheet_audit_ui_impl.rs"]
mod sheet_audit_ui_impl;

#[cfg(test)]
#[path = "ui_tests_batch_118/sheet_audit_ui_overlay.rs"]
mod sheet_audit_ui_overlay;

fn main() {
    println!(
        "ui-tests-batch-118 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-118"
    );
}
