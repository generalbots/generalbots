//! Converted feature test module (was `ui-tests-batch-133` / `src/bin/ui_tests_batch_133/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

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
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "canvas_model.rs"]
pub mod canvas_model;

#[cfg(test)]
#[path = "canvas_export.rs"]
pub mod canvas_export;

#[cfg(test)]
#[path = "calendar_45min.rs"]
pub mod calendar_45min;

#[cfg(test)]
#[path = "tasks_complete_delete.rs"]
pub mod tasks_complete_delete;

#[cfg(test)]
#[path = "db_tables_rows_sort.rs"]
pub mod db_tables_rows_sort;

#[cfg(test)]
#[path = "db_query_console.rs"]
pub mod db_query_console;

#[cfg(test)]
#[path = "canvas_draw_select_fill.rs"]
pub mod canvas_draw_select_fill;

#[cfg(test)]
#[path = "canvas_undo_pdf.rs"]
pub mod canvas_undo_pdf;

#[cfg(test)]
#[path = "canvas_wireframe_png.rs"]
pub mod canvas_wireframe_png;

#[cfg(test)]
#[path = "canvas_flowchart_svg.rs"]
pub mod canvas_flowchart_svg;

