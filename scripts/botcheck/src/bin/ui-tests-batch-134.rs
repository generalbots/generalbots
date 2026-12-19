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
#[path = "ui_tests_batch_134/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_134/canvas_model.rs"]
mod canvas_model;

#[cfg(test)]
#[path = "ui_tests_batch_134/canvas_render.rs"]
mod canvas_render;

#[cfg(test)]
#[path = "ui_tests_batch_134/canvas_icon_svg.rs"]
mod canvas_icon_svg;

#[cfg(test)]
#[path = "ui_tests_batch_134/db_sales_by_state.rs"]
mod db_sales_by_state;

#[cfg(test)]
#[path = "ui_tests_batch_134/pos_two_items_card.rs"]
mod pos_two_items_card;

#[cfg(test)]
#[path = "ui_tests_batch_134/canvas_fig_roundtrip.rs"]
mod canvas_fig_roundtrip;

#[cfg(test)]
#[path = "ui_tests_batch_134/canvas_share_collab.rs"]
mod canvas_share_collab;

#[cfg(test)]
#[path = "ui_tests_batch_134/canvas_org_chart_zoom.rs"]
mod canvas_org_chart_zoom;

#[cfg(test)]
#[path = "ui_tests_batch_134/canvas_screenshot_wireframe.rs"]
mod canvas_screenshot_wireframe;

#[cfg(test)]
#[path = "ui_tests_batch_134/canvas_mindmap_rebalance.rs"]
mod canvas_mindmap_rebalance;

fn main() {
    println!(
        "ui-tests-batch-134 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-134"
    );
}
