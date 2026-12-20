//! Converted feature test module (was `ui-tests-batch-128` / `src/bin/ui_tests_batch_128/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Rust ports for pending BotUI regressions (batch 128).
//!
//! Mapped JavaScript tests (scripts/botcheck/pending.txt lines 985-992):
//!   - botui/ui/suite/tests/webtest-slides-diagram/10_diagram.js
//!   - botui/ui/suite/tests/webtest-slides-insert.js
//!   - botui/ui/suite/tests/webtest-slides-insert/00_harness.js
//!   - botui/ui/suite/tests/webtest-slides-insert/10_insert.js
//!   - botui/ui/suite/tests/webtest-slides-insert/11_insert_async.js
//!   - botui/ui/suite/tests/webtest-slides-insert/12_insert_drop.js
//!   - botui/ui/suite/tests/webtest-slides-large.js
//!   - botui/ui/suite/tests/webtest-slides-large/00_harness.js
//!
//! The JavaScript suites execute shipped modules inside a Node `vm` sandbox.
//! These ports use std/regex/serde_json only and never spawn Node/Python or a
//! JS VM. Runtime assertions are mirrored by pure-Rust fixture models plus
//! static source contracts against the shipped modules; vm/DOM execution
//! remains a reported gap.

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "diagram_model.rs"]
pub mod diagram_model;

#[cfg(test)]
#[path = "diagram_flow.rs"]
pub mod diagram_flow;

#[cfg(test)]
#[path = "diagram_org.rs"]
pub mod diagram_org;

#[cfg(test)]
#[path = "diagram_icons.rs"]
pub mod diagram_icons;

#[cfg(test)]
#[path = "diagram_tests.rs"]
pub mod diagram_tests;

#[cfg(test)]
#[path = "diagram_ops.rs"]
pub mod diagram_ops;

#[cfg(test)]
#[path = "diagram_static.rs"]
pub mod diagram_static;

#[cfg(test)]
#[path = "insert_model.rs"]
pub mod insert_model;

#[cfg(test)]
#[path = "insert_place.rs"]
pub mod insert_place;

#[cfg(test)]
#[path = "insert_entry.rs"]
pub mod insert_entry;

#[cfg(test)]
#[path = "insert_harness.rs"]
pub mod insert_harness;

#[cfg(test)]
#[path = "insert_core.rs"]
pub mod insert_core;

#[cfg(test)]
#[path = "insert_static.rs"]
pub mod insert_static;

#[cfg(test)]
#[path = "insert_async.rs"]
pub mod insert_async;

#[cfg(test)]
#[path = "insert_drop.rs"]
pub mod insert_drop;

#[cfg(test)]
#[path = "large_entry.rs"]
pub mod large_entry;

#[cfg(test)]
#[path = "large_harness.rs"]
pub mod large_harness;

