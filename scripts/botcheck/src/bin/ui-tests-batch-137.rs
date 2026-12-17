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
#[path = "ui_tests_batch_137/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_137/intake_metrics.rs"]
mod intake_metrics;

#[cfg(test)]
#[path = "ui_tests_batch_137/intake_entry.rs"]
mod intake_entry;

#[cfg(test)]
#[path = "ui_tests_batch_137/intake_harness.rs"]
mod intake_harness;

#[cfg(test)]
#[path = "ui_tests_batch_137/intake_scan.rs"]
mod intake_scan;

#[cfg(test)]
#[path = "ui_tests_batch_137/intake_assert.rs"]
mod intake_assert;

#[cfg(test)]
#[path = "ui_tests_batch_137/mobile_office_entry.rs"]
mod mobile_office_entry;

#[cfg(test)]
#[path = "ui_tests_batch_137/mobile_office_harness.rs"]
mod mobile_office_harness;

#[cfg(test)]
#[path = "ui_tests_batch_137/mobile_office_dom.rs"]
mod mobile_office_dom;

#[cfg(test)]
#[path = "ui_tests_batch_137/mobile_office_fixture.rs"]
mod mobile_office_fixture;

fn main() {
    println!(
        "ui-tests-batch-137 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-137"
    );
}
