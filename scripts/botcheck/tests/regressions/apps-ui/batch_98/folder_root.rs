//! Converted feature test module (was `ui-tests-batch-98` / `src/bin/ui_tests_batch_98/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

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
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "structure_model.rs"]
pub mod structure_model;

#[cfg(test)]
#[path = "structure_dom.rs"]
pub mod structure_dom;

#[cfg(test)]
#[path = "structure_10.rs"]
pub mod structure_10;

#[cfg(test)]
#[path = "table_dom.rs"]
pub mod table_dom;

#[cfg(test)]
#[path = "table_harness.rs"]
pub mod table_harness;

#[cfg(test)]
#[path = "table_model.rs"]
pub mod table_model;

#[cfg(test)]
#[path = "table_ops.rs"]
pub mod table_ops;

#[cfg(test)]
#[path = "table_helpers.rs"]
pub mod table_helpers;

#[cfg(test)]
#[path = "table_10.rs"]
pub mod table_10;

#[cfg(test)]
#[path = "table_10_commit.rs"]
pub mod table_10_commit;

#[cfg(test)]
#[path = "table_static.rs"]
pub mod table_static;

#[cfg(test)]
#[path = "virtual_parse.rs"]
pub mod virtual_parse;

#[cfg(test)]
#[path = "virtual_harness.rs"]
pub mod virtual_harness;

#[cfg(test)]
#[path = "virtual_model.rs"]
pub mod virtual_model;

#[cfg(test)]
#[path = "virtual_search.rs"]
pub mod virtual_search;

#[cfg(test)]
#[path = "virtual_ops.rs"]
pub mod virtual_ops;

#[cfg(test)]
#[path = "virtual_editor.rs"]
pub mod virtual_editor;

#[cfg(test)]
#[path = "virtual_editor_ext.rs"]
pub mod virtual_editor_ext;

#[cfg(test)]
#[path = "virtual_10_model.rs"]
pub mod virtual_10_model;

#[cfg(test)]
#[path = "virtual_20_projection.rs"]
pub mod virtual_20_projection;

