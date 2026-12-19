//! Rust ports for pending BotUI regressions (batch 141).
//!
//! Mapped JavaScript tests:
//!   - botui/ui/suite/tests/issue_4197_4200_slides_local_deck_offline.js
//!   - botui/ui/suite/tests/issue_4199_slides_filmstrip_navigation_offline.js
//!   - botui/ui/suite/tests/webtest-slides-insert/13_issue4196.js
//!   - botui/ui/suite/tests/issue_4195_slides_workspace_shell_offline.js
//!   - botui/ui/suite/tests/issue_4208_docs_table_preservation_offline.js
//!   - botui/ui/suite/tests/issue_4211_4214_sheet_chart_offline.js
//!   - botui/ui/suite/tests/issue_4215_pivot_field_list_preview_offline.js
//!   - botui/ui/suite/tests/issue_4216_pivot_preview_insert_offline.js

#[cfg(test)]
#[path = "ui_tests_batch_141/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_141/slides_local_deck.rs"]
mod slides_local_deck;

#[cfg(test)]
#[path = "ui_tests_batch_141/slides_filmstrip.rs"]
mod slides_filmstrip;

#[cfg(test)]
#[path = "ui_tests_batch_141/slides_filmstrip_selection.rs"]
mod slides_filmstrip_selection;

#[cfg(test)]
#[path = "ui_tests_batch_141/slides_filmstrip_load.rs"]
mod slides_filmstrip_load;

#[cfg(test)]
#[path = "ui_tests_batch_141/slides_insert.rs"]
mod slides_insert;

#[cfg(test)]
#[path = "ui_tests_batch_141/slides_workspace_shell.rs"]
mod slides_workspace_shell;

#[cfg(test)]
#[path = "ui_tests_batch_141/docs_table_preservation.rs"]
mod docs_table_preservation;

#[cfg(test)]
#[path = "ui_tests_batch_141/sheet_chart.rs"]
mod sheet_chart;

#[cfg(test)]
#[path = "ui_tests_batch_141/sheet_chart_model.rs"]
mod sheet_chart_model;

#[cfg(test)]
#[path = "ui_tests_batch_141/pivot_field_preview.rs"]
mod pivot_field_preview;

#[cfg(test)]
#[path = "ui_tests_batch_141/pivot_field_model.rs"]
mod pivot_field_model;

#[cfg(test)]
#[path = "ui_tests_batch_141/pivot_field_engine.rs"]
mod pivot_field_engine;

#[cfg(test)]
#[path = "ui_tests_batch_141/pivot_preview_insert.rs"]
mod pivot_preview_insert;

#[cfg(test)]
#[path = "ui_tests_batch_141/pivot_insert_workflow.rs"]
mod pivot_insert_workflow;

fn main() {
    println!(
        "ui-tests-batch-141 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-141"
    );
}
