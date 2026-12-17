//! Rust ports for pending BotUI regressions (batch 121).
//!
//! Mapped JavaScript tests from `scripts/botcheck/pending.txt` lines 929-936:
//!   - botui/ui/suite/tests/webtest-sheet-connect/00_harness.js
//!   - botui/ui/suite/tests/webtest-sheet-connect/10_connect.js
//!   - botui/ui/suite/tests/webtest-sheet-connect/11_sheets_connect.js
//!   - botui/ui/suite/tests/webtest-sheet-connect/12_sheets_connect_more.js
//!   - botui/ui/suite/tests/webtest-sheet-controls.js
//!   - botui/ui/suite/tests/webtest-sheet-controls/00_harness.js
//!   - botui/ui/suite/tests/webtest-sheet-controls/10_controls.js
//!   - botui/ui/suite/tests/webtest-sheet-controls/11_controls_roles.js
//!
//! The JavaScript suites execute the shipped IIFEs in a VM sandbox. These
//! ports use static source-contract checks plus deterministic Rust models of
//! the pure helpers; DOM/vm-host assertions are mapped to source contracts.

#[cfg(test)]
#[path = "ui_tests_batch_121/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_121/connect_harness.rs"]
mod connect_harness;

#[cfg(test)]
#[path = "ui_tests_batch_121/connect_core_model.rs"]
mod connect_core_model;

#[cfg(test)]
#[path = "ui_tests_batch_121/connect_feed_model.rs"]
mod connect_feed_model;

#[cfg(test)]
#[path = "ui_tests_batch_121/connect_steps_model.rs"]
mod connect_steps_model;

#[cfg(test)]
#[path = "ui_tests_batch_121/connect_steps_group.rs"]
mod connect_steps_group;

#[cfg(test)]
#[path = "ui_tests_batch_121/connect_ui_model.rs"]
mod connect_ui_model;

#[cfg(test)]
#[path = "ui_tests_batch_121/connect_more_model.rs"]
mod connect_more_model;

#[cfg(test)]
#[path = "ui_tests_batch_121/controls_model.rs"]
mod controls_model;

#[cfg(test)]
#[path = "ui_tests_batch_121/controls_wire_model.rs"]
mod controls_wire_model;

#[cfg(test)]
#[path = "ui_tests_batch_121/controls_policy_model.rs"]
mod controls_policy_model;

#[cfg(test)]
#[path = "ui_tests_batch_121/controls_record_model.rs"]
mod controls_record_model;

#[cfg(test)]
#[path = "ui_tests_batch_121/connect.rs"]
mod connect;

#[cfg(test)]
#[path = "ui_tests_batch_121/connect_steps_tests.rs"]
mod connect_steps_tests;

#[cfg(test)]
#[path = "ui_tests_batch_121/sheets_connect.rs"]
mod sheets_connect;

#[cfg(test)]
#[path = "ui_tests_batch_121/sheets_connect_more.rs"]
mod sheets_connect_more;

#[cfg(test)]
#[path = "ui_tests_batch_121/controls_entry.rs"]
mod controls_entry;

#[cfg(test)]
#[path = "ui_tests_batch_121/controls_harness.rs"]
mod controls_harness;

#[cfg(test)]
#[path = "ui_tests_batch_121/controls.rs"]
mod controls;

#[cfg(test)]
#[path = "ui_tests_batch_121/controls_roles.rs"]
mod controls_roles;

fn main() {
    println!(
        "ui-tests-batch-121 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-121"
    );
}
