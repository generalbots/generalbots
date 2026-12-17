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
#[path = "ui_tests_batch_128/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_128/diagram_model.rs"]
mod diagram_model;

#[cfg(test)]
#[path = "ui_tests_batch_128/diagram_flow.rs"]
mod diagram_flow;

#[cfg(test)]
#[path = "ui_tests_batch_128/diagram_org.rs"]
mod diagram_org;

#[cfg(test)]
#[path = "ui_tests_batch_128/diagram_icons.rs"]
mod diagram_icons;

#[cfg(test)]
#[path = "ui_tests_batch_128/diagram_tests.rs"]
mod diagram_tests;

#[cfg(test)]
#[path = "ui_tests_batch_128/diagram_ops.rs"]
mod diagram_ops;

#[cfg(test)]
#[path = "ui_tests_batch_128/diagram_static.rs"]
mod diagram_static;

#[cfg(test)]
#[path = "ui_tests_batch_128/insert_model.rs"]
mod insert_model;

#[cfg(test)]
#[path = "ui_tests_batch_128/insert_place.rs"]
mod insert_place;

#[cfg(test)]
#[path = "ui_tests_batch_128/insert_entry.rs"]
mod insert_entry;

#[cfg(test)]
#[path = "ui_tests_batch_128/insert_harness.rs"]
mod insert_harness;

#[cfg(test)]
#[path = "ui_tests_batch_128/insert_core.rs"]
mod insert_core;

#[cfg(test)]
#[path = "ui_tests_batch_128/insert_static.rs"]
mod insert_static;

#[cfg(test)]
#[path = "ui_tests_batch_128/insert_async.rs"]
mod insert_async;

#[cfg(test)]
#[path = "ui_tests_batch_128/insert_drop.rs"]
mod insert_drop;

#[cfg(test)]
#[path = "ui_tests_batch_128/large_entry.rs"]
mod large_entry;

#[cfg(test)]
#[path = "ui_tests_batch_128/large_harness.rs"]
mod large_harness;

fn main() {
    println!(
        "ui-tests-batch-128 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-128"
    );
}
