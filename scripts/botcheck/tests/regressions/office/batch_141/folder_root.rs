//! Converted feature test module (was `ui-tests-batch-141` / `src/bin/ui_tests_batch_141/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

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
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "slides_local_deck.rs"]
pub mod slides_local_deck;

#[cfg(test)]
#[path = "slides_filmstrip.rs"]
pub mod slides_filmstrip;

#[cfg(test)]
#[path = "slides_filmstrip_selection.rs"]
pub mod slides_filmstrip_selection;

#[cfg(test)]
#[path = "slides_filmstrip_load.rs"]
pub mod slides_filmstrip_load;

#[cfg(test)]
#[path = "slides_insert.rs"]
pub mod slides_insert;

#[cfg(test)]
#[path = "slides_workspace_shell.rs"]
pub mod slides_workspace_shell;

#[cfg(test)]
#[path = "docs_table_preservation.rs"]
pub mod docs_table_preservation;

#[cfg(test)]
#[path = "sheet_chart.rs"]
pub mod sheet_chart;

#[cfg(test)]
#[path = "sheet_chart_model.rs"]
pub mod sheet_chart_model;

#[cfg(test)]
#[path = "pivot_field_preview.rs"]
pub mod pivot_field_preview;

#[cfg(test)]
#[path = "pivot_field_model.rs"]
pub mod pivot_field_model;

#[cfg(test)]
#[path = "pivot_field_engine.rs"]
pub mod pivot_field_engine;

#[cfg(test)]
#[path = "pivot_preview_insert.rs"]
pub mod pivot_preview_insert;

#[cfg(test)]
#[path = "pivot_insert_workflow.rs"]
pub mod pivot_insert_workflow;

