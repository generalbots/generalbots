//! Rust ports for pending BotUI UAT gap regressions (batch 133).
//!
//! Mapped JavaScript tests (scripts/botcheck/pending.txt lines 1025-1032):
//!   - botui/ui/suite/tests/webtest-uat-gaps/04_calendar_45min.js
//!   - botui/ui/suite/tests/webtest-uat-gaps/05_tasks_complete_delete.js
//!   - botui/ui/suite/tests/webtest-uat-gaps/06_db_tables_rows_sort.js
//!   - botui/ui/suite/tests/webtest-uat-gaps/07_db_query_console.js
//!   - botui/ui/suite/tests/webtest-uat-gaps/09_canvas_draw_select_fill.js
//!   - botui/ui/suite/tests/webtest-uat-gaps/10_canvas_undo_pdf.js
//!   - botui/ui/suite/tests/webtest-uat-gaps/11_canvas_wireframe_png.js
//!   - botui/ui/suite/tests/webtest-uat-gaps/12_canvas_flowchart_svg.js
//!
//! The JavaScript suites execute shipped modules inside a Node `vm` sandbox
//! with a DOM stub. These ports use std/regex/serde_json only and never spawn
//! Node/Python or a JS VM. Runtime assertions are mirrored by pure-Rust
//! fixture models plus static source contracts against the shipped modules;
//! real vm/DOM execution remains a reported gap. The canvas helper in the JS
//! suite only loads modules 01-04 even though selection helpers live in
//! 09_group_snap.js / 09a_selection_model.js; the source contracts cover both
//! the loaded modules and those helpers.

#[cfg(test)]
#[path = "ui_tests_batch_133/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_133/canvas_model.rs"]
mod canvas_model;

#[cfg(test)]
#[path = "ui_tests_batch_133/canvas_export.rs"]
mod canvas_export;

#[cfg(test)]
#[path = "ui_tests_batch_133/calendar_45min.rs"]
mod calendar_45min;

#[cfg(test)]
#[path = "ui_tests_batch_133/tasks_complete_delete.rs"]
mod tasks_complete_delete;

#[cfg(test)]
#[path = "ui_tests_batch_133/db_tables_rows_sort.rs"]
mod db_tables_rows_sort;

#[cfg(test)]
#[path = "ui_tests_batch_133/db_query_console.rs"]
mod db_query_console;

#[cfg(test)]
#[path = "ui_tests_batch_133/canvas_draw_select_fill.rs"]
mod canvas_draw_select_fill;

#[cfg(test)]
#[path = "ui_tests_batch_133/canvas_undo_pdf.rs"]
mod canvas_undo_pdf;

#[cfg(test)]
#[path = "ui_tests_batch_133/canvas_wireframe_png.rs"]
mod canvas_wireframe_png;

#[cfg(test)]
#[path = "ui_tests_batch_133/canvas_flowchart_svg.rs"]
mod canvas_flowchart_svg;

fn main() {
    println!(
        "ui-tests-batch-133 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-133"
    );
}
