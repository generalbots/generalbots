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
#[path = "ui_tests_batch_119/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_119/charting_model.rs"]
mod charting_model;

#[cfg(test)]
#[path = "ui_tests_batch_119/charting_overlay_model.rs"]
mod charting_overlay_model;

#[cfg(test)]
#[path = "ui_tests_batch_119/charting_range_model.rs"]
mod charting_range_model;

#[cfg(test)]
#[path = "ui_tests_batch_119/sheet_audit_static.rs"]
mod sheet_audit_static;

#[cfg(test)]
#[path = "ui_tests_batch_119/sheet_audit_dom.rs"]
mod sheet_audit_dom;

#[cfg(test)]
#[path = "ui_tests_batch_119/charting_depth_runner.rs"]
mod charting_depth_runner;

#[cfg(test)]
#[path = "ui_tests_batch_119/charting_depth_harness.rs"]
mod charting_depth_harness;

#[cfg(test)]
#[path = "ui_tests_batch_119/charting_depth_types_overlays.rs"]
mod charting_depth_types_overlays;

#[cfg(test)]
#[path = "ui_tests_batch_119/charting_depth_render_ranges.rs"]
mod charting_depth_render_ranges;

#[cfg(test)]
#[path = "ui_tests_batch_119/charting_depth_static_deferred.rs"]
mod charting_depth_static_deferred;

#[cfg(test)]
#[path = "ui_tests_batch_119/sheet_charts_runner.rs"]
mod sheet_charts_runner;

fn main() {
    println!(
        "ui-tests-batch-119 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-119"
    );
}
