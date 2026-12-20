//! Converted feature test module (was `ui-tests-batch-120` / `src/bin/ui_tests_batch_120/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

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
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "chart_harness.rs"]
pub mod chart_harness;

#[cfg(test)]
#[path = "chart_data.rs"]
pub mod chart_data;

#[cfg(test)]
#[path = "chart_math.rs"]
pub mod chart_math;

#[cfg(test)]
#[path = "chart_bind.rs"]
pub mod chart_bind;

#[cfg(test)]
#[path = "chart_svg.rs"]
pub mod chart_svg;

#[cfg(test)]
#[path = "chart_variants.rs"]
pub mod chart_variants;

#[cfg(test)]
#[path = "chart_variant_support.rs"]
pub mod chart_variant_support;

#[cfg(test)]
#[path = "chart_hierarchy.rs"]
pub mod chart_hierarchy;

#[cfg(test)]
#[path = "conditional_runner.rs"]
pub mod conditional_runner;

#[cfg(test)]
#[path = "conditional_harness.rs"]
pub mod conditional_harness;

#[cfg(test)]
#[path = "conditional_producer.rs"]
pub mod conditional_producer;

#[cfg(test)]
#[path = "conditional_render_model.rs"]
pub mod conditional_render_model;

#[cfg(test)]
#[path = "conditional_render_exports.rs"]
pub mod conditional_render_exports;

#[cfg(test)]
#[path = "conditional_render_paint.rs"]
pub mod conditional_render_paint;

#[cfg(test)]
#[path = "conditional_render_chain.rs"]
pub mod conditional_render_chain;

#[cfg(test)]
#[path = "conditional_render_bounds.rs"]
pub mod conditional_render_bounds;

#[cfg(test)]
#[path = "conditional_render_duplicates.rs"]
pub mod conditional_render_duplicates;

#[cfg(test)]
#[path = "conditional_render_validate.rs"]
pub mod conditional_render_validate;

#[cfg(test)]
#[path = "conditional_render_markers.rs"]
pub mod conditional_render_markers;

#[cfg(test)]
#[path = "conditional_render_wire.rs"]
pub mod conditional_render_wire;

#[cfg(test)]
#[path = "conditional_static.rs"]
pub mod conditional_static;

#[cfg(test)]
#[path = "connect_runner.rs"]
pub mod connect_runner;

