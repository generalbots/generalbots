//! Converted feature test module (was `ui-tests-batch-134` / `src/bin/ui_tests_batch_134/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Rust ports for pending BotUI regressions (batch 134).
//!
//! Mapped JavaScript tests:
//!   - botui/ui/suite/tests/webtest-uat-gaps/13_canvas_icon_svg.js
//!   - botui/ui/suite/tests/webtest-uat-gaps/14_db_sales_by_state.js
//!   - botui/ui/suite/tests/webtest-uat-gaps/15_pos_two_items_card.js
//!   - botui/ui/suite/tests/webtest-uat-gaps/16_canvas_fig_roundtrip.js
//!   - botui/ui/suite/tests/webtest-uat-gaps/17_canvas_share_collab.js
//!   - botui/ui/suite/tests/webtest-uat-gaps/18_canvas_org_chart_zoom.js
//!   - botui/ui/suite/tests/webtest-uat-gaps/19_canvas_screenshot_wireframe.js
//!   - botui/ui/suite/tests/webtest-uat-gaps/20_canvas_mindmap_rebalance.js

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "canvas_model.rs"]
pub mod canvas_model;

#[cfg(test)]
#[path = "canvas_render.rs"]
pub mod canvas_render;

#[cfg(test)]
#[path = "canvas_icon_svg.rs"]
pub mod canvas_icon_svg;

#[cfg(test)]
#[path = "db_sales_by_state.rs"]
pub mod db_sales_by_state;

#[cfg(test)]
#[path = "pos_two_items_card.rs"]
pub mod pos_two_items_card;

#[cfg(test)]
#[path = "canvas_fig_roundtrip.rs"]
pub mod canvas_fig_roundtrip;

#[cfg(test)]
#[path = "canvas_share_collab.rs"]
pub mod canvas_share_collab;

#[cfg(test)]
#[path = "canvas_org_chart_zoom.rs"]
pub mod canvas_org_chart_zoom;

#[cfg(test)]
#[path = "canvas_screenshot_wireframe.rs"]
pub mod canvas_screenshot_wireframe;

#[cfg(test)]
#[path = "canvas_mindmap_rebalance.rs"]
pub mod canvas_mindmap_rebalance;

