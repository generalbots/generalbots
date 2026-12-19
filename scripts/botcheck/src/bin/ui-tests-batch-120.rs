//! Rust ports for pending BotUI regressions (batch 120).
//!
//! Mapped JavaScript tests from `scripts/botcheck/pending.txt` lines 921-928:
//!   - botui/ui/suite/tests/webtest-sheet-charts/00_harness.js
//!   - botui/ui/suite/tests/webtest-sheet-charts/10_charts.js
//!   - botui/ui/suite/tests/webtest-sheet-conditional.js
//!   - botui/ui/suite/tests/webtest-sheet-conditional/00_harness.js
//!   - botui/ui/suite/tests/webtest-sheet-conditional/10_conditional.js
//!   - botui/ui/suite/tests/webtest-sheet-conditional/11_conditional_render.js
//!   - botui/ui/suite/tests/webtest-sheet-conditional/12_conditional_static.js
//!   - botui/ui/suite/tests/webtest-sheet-connect.js
//!
//! The runtime assertions from `10_charts.js` and `11_conditional_render.js`
//! are split across focused helper/test modules so every source file stays
//! below the 450-line ceiling.

#[cfg(test)]
#[path = "ui_tests_batch_120/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_120/chart_harness.rs"]
mod chart_harness;

#[cfg(test)]
#[path = "ui_tests_batch_120/chart_data.rs"]
mod chart_data;

#[cfg(test)]
#[path = "ui_tests_batch_120/chart_math.rs"]
mod chart_math;

#[cfg(test)]
#[path = "ui_tests_batch_120/chart_bind.rs"]
mod chart_bind;

#[cfg(test)]
#[path = "ui_tests_batch_120/chart_svg.rs"]
mod chart_svg;

#[cfg(test)]
#[path = "ui_tests_batch_120/chart_variants.rs"]
mod chart_variants;

#[cfg(test)]
#[path = "ui_tests_batch_120/chart_variant_support.rs"]
mod chart_variant_support;

#[cfg(test)]
#[path = "ui_tests_batch_120/chart_hierarchy.rs"]
mod chart_hierarchy;

#[cfg(test)]
#[path = "ui_tests_batch_120/conditional_runner.rs"]
mod conditional_runner;

#[cfg(test)]
#[path = "ui_tests_batch_120/conditional_harness.rs"]
mod conditional_harness;

#[cfg(test)]
#[path = "ui_tests_batch_120/conditional_producer.rs"]
mod conditional_producer;

#[cfg(test)]
#[path = "ui_tests_batch_120/conditional_render_model.rs"]
mod conditional_render_model;

#[cfg(test)]
#[path = "ui_tests_batch_120/conditional_render_exports.rs"]
mod conditional_render_exports;

#[cfg(test)]
#[path = "ui_tests_batch_120/conditional_render_paint.rs"]
mod conditional_render_paint;

#[cfg(test)]
#[path = "ui_tests_batch_120/conditional_render_chain.rs"]
mod conditional_render_chain;

#[cfg(test)]
#[path = "ui_tests_batch_120/conditional_render_bounds.rs"]
mod conditional_render_bounds;

#[cfg(test)]
#[path = "ui_tests_batch_120/conditional_render_duplicates.rs"]
mod conditional_render_duplicates;

#[cfg(test)]
#[path = "ui_tests_batch_120/conditional_render_validate.rs"]
mod conditional_render_validate;

#[cfg(test)]
#[path = "ui_tests_batch_120/conditional_render_markers.rs"]
mod conditional_render_markers;

#[cfg(test)]
#[path = "ui_tests_batch_120/conditional_render_wire.rs"]
mod conditional_render_wire;

#[cfg(test)]
#[path = "ui_tests_batch_120/conditional_static.rs"]
mod conditional_static;

#[cfg(test)]
#[path = "ui_tests_batch_120/connect_runner.rs"]
mod connect_runner;

fn main() {
    println!(
        "ui-tests-batch-120 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-120"
    );
}
