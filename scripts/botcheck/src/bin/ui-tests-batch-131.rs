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
#[path = "ui_tests_batch_131/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_131/outline_harness.rs"]
mod outline_harness;

#[cfg(test)]
#[path = "ui_tests_batch_131/outline.rs"]
mod outline;

#[cfg(test)]
#[path = "ui_tests_batch_131/outline_ui.rs"]
mod outline_ui;

#[cfg(test)]
#[path = "ui_tests_batch_131/outline_view.rs"]
mod outline_view;

#[cfg(test)]
#[path = "ui_tests_batch_131/find_sections.rs"]
mod find_sections;

#[cfg(test)]
#[path = "ui_tests_batch_131/notes.rs"]
mod notes;

#[cfg(test)]
#[path = "ui_tests_batch_131/a11y_props.rs"]
mod a11y_props;

#[cfg(test)]
#[path = "ui_tests_batch_131/table_entry.rs"]
mod table_entry;

#[cfg(test)]
#[path = "ui_tests_batch_131/table_harness.rs"]
mod table_harness;

#[cfg(test)]
#[path = "ui_tests_batch_131/table_model.rs"]
mod table_model;

#[cfg(test)]
#[path = "ui_tests_batch_131/table_editor.rs"]
mod table_editor;

#[cfg(test)]
#[path = "ui_tests_batch_131/table_bulk.rs"]
mod table_bulk;

#[cfg(test)]
#[path = "ui_tests_batch_131/test_floor_entry.rs"]
mod test_floor_entry;

fn main() {
    println!(
        "ui-tests-batch-131 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-131"
    );
}
