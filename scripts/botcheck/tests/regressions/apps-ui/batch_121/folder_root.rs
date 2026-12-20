//! Converted feature test module (was `ui-tests-batch-121` / `src/bin/ui_tests_batch_121/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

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
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "connect_harness.rs"]
pub mod connect_harness;

#[cfg(test)]
#[path = "connect_core_model.rs"]
pub mod connect_core_model;

#[cfg(test)]
#[path = "connect_feed_model.rs"]
pub mod connect_feed_model;

#[cfg(test)]
#[path = "connect_steps_model.rs"]
pub mod connect_steps_model;

#[cfg(test)]
#[path = "connect_steps_group.rs"]
pub mod connect_steps_group;

#[cfg(test)]
#[path = "connect_ui_model.rs"]
pub mod connect_ui_model;

#[cfg(test)]
#[path = "connect_more_model.rs"]
pub mod connect_more_model;

#[cfg(test)]
#[path = "controls_model.rs"]
pub mod controls_model;

#[cfg(test)]
#[path = "controls_wire_model.rs"]
pub mod controls_wire_model;

#[cfg(test)]
#[path = "controls_policy_model.rs"]
pub mod controls_policy_model;

#[cfg(test)]
#[path = "controls_record_model.rs"]
pub mod controls_record_model;

#[cfg(test)]
#[path = "connect.rs"]
pub mod connect;

#[cfg(test)]
#[path = "connect_steps_tests.rs"]
pub mod connect_steps_tests;

#[cfg(test)]
#[path = "sheets_connect.rs"]
pub mod sheets_connect;

#[cfg(test)]
#[path = "sheets_connect_more.rs"]
pub mod sheets_connect_more;

#[cfg(test)]
#[path = "controls_harness.rs"]
pub mod controls_harness;

#[cfg(test)]
#[path = "controls.rs"]
pub mod controls;

#[cfg(test)]
#[path = "controls_roles.rs"]
pub mod controls_roles;

