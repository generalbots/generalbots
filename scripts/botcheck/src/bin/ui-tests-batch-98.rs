//! Rust ports for pending BotUI regressions (batch 98).
//!
//! Mapped JavaScript tests from `scripts/botcheck/pending.txt` lines 745-752:
//!   - botui/ui/suite/tests/webtest-docs-structure/10_structure.js
//!   - botui/ui/suite/tests/webtest-docs-table.js
//!   - botui/ui/suite/tests/webtest-docs-table/00_harness.js
//!   - botui/ui/suite/tests/webtest-docs-table/10_table.js
//!   - botui/ui/suite/tests/webtest-docs-virtualize.js
//!   - botui/ui/suite/tests/webtest-docs-virtualize/00_virtual_harness.js
//!   - botui/ui/suite/tests/webtest-docs-virtualize/10_model.js
//!   - botui/ui/suite/tests/webtest-docs-virtualize/20_projection.js

#[cfg(test)]
#[path = "ui_tests_batch_98/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_98/structure_model.rs"]
mod structure_model;

#[cfg(test)]
#[path = "ui_tests_batch_98/structure_dom.rs"]
mod structure_dom;

#[cfg(test)]
#[path = "ui_tests_batch_98/structure_10.rs"]
mod structure_10;

#[cfg(test)]
#[path = "ui_tests_batch_98/table_entry.rs"]
mod table_entry;

#[cfg(test)]
#[path = "ui_tests_batch_98/table_harness.rs"]
mod table_harness;

#[cfg(test)]
#[path = "ui_tests_batch_98/table_dom.rs"]
mod table_dom;

#[cfg(test)]
#[path = "ui_tests_batch_98/table_model.rs"]
mod table_model;

#[cfg(test)]
#[path = "ui_tests_batch_98/table_ops.rs"]
mod table_ops;

#[cfg(test)]
#[path = "ui_tests_batch_98/table_helpers.rs"]
mod table_helpers;

#[cfg(test)]
#[path = "ui_tests_batch_98/table_10.rs"]
mod table_10;

#[cfg(test)]
#[path = "ui_tests_batch_98/table_10_commit.rs"]
mod table_10_commit;

#[cfg(test)]
#[path = "ui_tests_batch_98/table_static.rs"]
mod table_static;

#[cfg(test)]
#[path = "ui_tests_batch_98/virtual_entry.rs"]
mod virtual_entry;

#[cfg(test)]
#[path = "ui_tests_batch_98/virtual_harness.rs"]
mod virtual_harness;

#[cfg(test)]
#[path = "ui_tests_batch_98/virtual_parse.rs"]
mod virtual_parse;

#[cfg(test)]
#[path = "ui_tests_batch_98/virtual_model.rs"]
mod virtual_model;

#[cfg(test)]
#[path = "ui_tests_batch_98/virtual_search.rs"]
mod virtual_search;

#[cfg(test)]
#[path = "ui_tests_batch_98/virtual_ops.rs"]
mod virtual_ops;

#[cfg(test)]
#[path = "ui_tests_batch_98/virtual_editor.rs"]
mod virtual_editor;

#[cfg(test)]
#[path = "ui_tests_batch_98/virtual_editor_ext.rs"]
mod virtual_editor_ext;

#[cfg(test)]
#[path = "ui_tests_batch_98/virtual_10_model.rs"]
mod virtual_10_model;

#[cfg(test)]
#[path = "ui_tests_batch_98/virtual_20_projection.rs"]
mod virtual_20_projection;

fn main() {
    println!(
        "ui-tests-batch-98 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-98"
    );
}
