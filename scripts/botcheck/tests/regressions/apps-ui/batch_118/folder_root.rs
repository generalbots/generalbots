//! Converted feature test module (was `ui-tests-batch-118` / `src/bin/ui_tests_batch_118/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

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
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "sheet_a11y_harness.rs"]
pub mod sheet_a11y_harness;

#[cfg(test)]
#[path = "sheet_a11y_impl.rs"]
pub mod sheet_a11y_impl;

#[cfg(test)]
#[path = "sheet_a11y_checker.rs"]
pub mod sheet_a11y_checker;

#[cfg(test)]
#[path = "sheet_audit_runner.rs"]
pub mod sheet_audit_runner;

#[cfg(test)]
#[path = "sheet_audit_harness.rs"]
pub mod sheet_audit_harness;

#[cfg(test)]
#[path = "audit_graph_core.rs"]
pub mod audit_graph_core;

#[cfg(test)]
#[path = "audit_graph_model.rs"]
pub mod audit_graph_model;

#[cfg(test)]
#[path = "sheet_audit_graph.rs"]
pub mod sheet_audit_graph;

#[cfg(test)]
#[path = "audit_eval_value.rs"]
pub mod audit_eval_value;

#[cfg(test)]
#[path = "audit_eval_parse.rs"]
pub mod audit_eval_parse;

#[cfg(test)]
#[path = "audit_eval_engine.rs"]
pub mod audit_eval_engine;

#[cfg(test)]
#[path = "audit_eval_ops.rs"]
pub mod audit_eval_ops;

#[cfg(test)]
#[path = "sheet_audit_eval.rs"]
pub mod sheet_audit_eval;

#[cfg(test)]
#[path = "sheet_audit_reports.rs"]
pub mod sheet_audit_reports;

#[cfg(test)]
#[path = "audit_reports_impl.rs"]
pub mod audit_reports_impl;

#[cfg(test)]
#[path = "sheet_audit_ui.rs"]
pub mod sheet_audit_ui;

#[cfg(test)]
#[path = "sheet_audit_ui_impl.rs"]
pub mod sheet_audit_ui_impl;

#[cfg(test)]
#[path = "sheet_audit_ui_overlay.rs"]
pub mod sheet_audit_ui_overlay;

