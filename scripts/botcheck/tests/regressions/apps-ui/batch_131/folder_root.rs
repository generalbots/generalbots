//! Converted feature test module (was `ui-tests-batch-131` / `src/bin/ui_tests_batch_131/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Rust ports for pending BotUI regressions (batch 131).
//!
//! Mapped JavaScript tests (scripts/botcheck/pending.txt lines 1009-1016):
//!   - botui/ui/suite/tests/webtest-slides-outline/00_harness.js
//!   - botui/ui/suite/tests/webtest-slides-outline/10_outline.js
//!   - botui/ui/suite/tests/webtest-slides-outline/11_find_sections.js
//!   - botui/ui/suite/tests/webtest-slides-outline/12_notes_a11y.js
//!   - botui/ui/suite/tests/webtest-slides-table.js
//!   - botui/ui/suite/tests/webtest-slides-table/00_harness.js
//!   - botui/ui/suite/tests/webtest-slides-table/10_table.js
//!   - botui/ui/suite/tests/webtest-test-floor.js
//!
//! The JavaScript suites execute shipped modules inside a Node `vm` sandbox.
//! These ports use std/regex/serde_json only and never spawn Node/Python or a
//! JS VM. Runtime assertions are mirrored by pure-Rust fixture models plus
//! static source contracts against the shipped modules; vm/DOM execution
//! remains a reported gap. The test-floor entry's substantive suites live in
//! pending.txt lines 1017-1019 (outside this batch's lines).

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "outline_harness.rs"]
pub mod outline_harness;

#[cfg(test)]
#[path = "outline.rs"]
pub mod outline;

#[cfg(test)]
#[path = "outline_ui.rs"]
pub mod outline_ui;

#[cfg(test)]
#[path = "outline_view.rs"]
pub mod outline_view;

#[cfg(test)]
#[path = "find_sections.rs"]
pub mod find_sections;

#[cfg(test)]
#[path = "notes.rs"]
pub mod notes;

#[cfg(test)]
#[path = "a11y_props.rs"]
pub mod a11y_props;

#[cfg(test)]
#[path = "table_entry.rs"]
pub mod table_entry;

#[cfg(test)]
#[path = "table_harness.rs"]
pub mod table_harness;

#[cfg(test)]
#[path = "table_model.rs"]
pub mod table_model;

#[cfg(test)]
#[path = "table_editor.rs"]
pub mod table_editor;

#[cfg(test)]
#[path = "table_bulk.rs"]
pub mod table_bulk;

#[cfg(test)]
#[path = "test_floor_entry.rs"]
pub mod test_floor_entry;

