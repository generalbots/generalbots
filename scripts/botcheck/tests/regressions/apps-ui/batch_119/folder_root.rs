//! Converted feature test module (was `ui-tests-batch-119` / `src/bin/ui_tests_batch_119/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Rust ports for pending BotUI regressions (batch 119).
//!
//! Mapped JavaScript tests:
//!   - botui/ui/suite/tests/webtest-sheet-audit/50_static.js
//!   - botui/ui/suite/tests/webtest-sheet-audit/dom.js
//!   - botui/ui/suite/tests/webtest-sheet-charting-depth.js
//!   - botui/ui/suite/tests/webtest-sheet-charting-depth/00_harness.js
//!   - botui/ui/suite/tests/webtest-sheet-charting-depth/10_types_overlays.js
//!   - botui/ui/suite/tests/webtest-sheet-charting-depth/20_render_ranges.js
//!   - botui/ui/suite/tests/webtest-sheet-charting-depth/30_static_deferred.js
//!   - botui/ui/suite/tests/webtest-sheet-charts.js

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "charting_model.rs"]
pub mod charting_model;

#[cfg(test)]
#[path = "charting_overlay_model.rs"]
pub mod charting_overlay_model;

#[cfg(test)]
#[path = "charting_range_model.rs"]
pub mod charting_range_model;

#[cfg(test)]
#[path = "sheet_audit_static.rs"]
pub mod sheet_audit_static;

#[cfg(test)]
#[path = "sheet_audit_dom.rs"]
pub mod sheet_audit_dom;

#[cfg(test)]
#[path = "charting_depth_runner.rs"]
pub mod charting_depth_runner;

#[cfg(test)]
#[path = "charting_depth_harness.rs"]
pub mod charting_depth_harness;

#[cfg(test)]
#[path = "charting_depth_types_overlays.rs"]
pub mod charting_depth_types_overlays;

#[cfg(test)]
#[path = "charting_depth_render_ranges.rs"]
pub mod charting_depth_render_ranges;

#[cfg(test)]
#[path = "charting_depth_static_deferred.rs"]
pub mod charting_depth_static_deferred;

#[cfg(test)]
#[path = "sheet_charts_runner.rs"]
pub mod sheet_charts_runner;

