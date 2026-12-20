//! Converted feature test module (was `ui-tests-batch-137` / `src/bin/ui_tests_batch_137/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Rust ports for pending BotUI regressions (batch 137).
//!
//! Mapped JavaScript tests (scripts/botcheck/pending.txt lines 1057-1064):
//!   - botui/ui/suite/tests/webtest-ui-intake.js
//!   - botui/ui/suite/tests/webtest-ui-intake/00_harness.js
//!   - botui/ui/suite/tests/webtest-ui-intake/10_scan.js
//!   - botui/ui/suite/tests/webtest-ui-intake/20_assert.js
//!   - botui/ui/suite/tests/webtest-ui-mobile-office.js
//!   - botui/ui/suite/tests/webtest-ui-mobile-office/00_harness.js
//!   - botui/ui/suite/tests/webtest-ui-mobile-office/01_dom.js
//!   - botui/ui/suite/tests/webtest-ui-mobile-office/02_fixture.js
//!
//! These ports use std/regex/serde_json only. The original files either scan
//! shipped sources with fs/regex or execute shipped JS modules inside a Node
//! `vm` sandbox; this port never spawns Node/Python and never runs a JS VM.
//! Runtime VM execution remains a reported gap; pure-Rust fixture models and
//! source-contract assertions cover the harness, fake DOM and fixture.

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "intake_metrics.rs"]
pub mod intake_metrics;

#[cfg(test)]
#[path = "intake_entry.rs"]
pub mod intake_entry;

#[cfg(test)]
#[path = "intake_harness.rs"]
pub mod intake_harness;

#[cfg(test)]
#[path = "intake_scan.rs"]
pub mod intake_scan;

#[cfg(test)]
#[path = "intake_assert.rs"]
pub mod intake_assert;

#[cfg(test)]
#[path = "mobile_office_entry.rs"]
pub mod mobile_office_entry;

#[cfg(test)]
#[path = "mobile_office_harness.rs"]
pub mod mobile_office_harness;

#[cfg(test)]
#[path = "mobile_office_dom.rs"]
pub mod mobile_office_dom;

#[cfg(test)]
#[path = "mobile_office_fixture.rs"]
pub mod mobile_office_fixture;

