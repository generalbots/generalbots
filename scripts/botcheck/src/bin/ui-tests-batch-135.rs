//! Rust ports for pending BotUI regressions (batch 135).
//!
//! Mapped JavaScript tests (scripts/botcheck/pending.txt lines 1041-1048):
//!   - botui/ui/suite/tests/webtest-uat-gaps/21_canvas_boot_mount.js
//!   - botui/ui/suite/tests/webtest-ui-aria.js
//!   - botui/ui/suite/tests/webtest-ui-aria/00_harness.js
//!   - botui/ui/suite/tests/webtest-ui-aria/10_scan.js
//!   - botui/ui/suite/tests/webtest-ui-aria/20_assert.js
//!   - botui/ui/suite/tests/webtest-ui-aria/30_wcag.js
//!   - botui/ui/suite/tests/webtest-ui-bootbudget.js
//!   - botui/ui/suite/tests/webtest-ui-bootbudget/00_harness.js
//!
//! The JavaScript suites either execute shipped modules inside a Node `vm`
//! sandbox with a DOM stub or scan the shipped tree with fs/regex. These ports
//! use std/regex only and never spawn Node/Python or a JS VM. Runtime canvas
//! assertions are mirrored by a pure-Rust boot/pointer/save fixture plus static
//! source contracts against the shipped canvas modules; real vm/DOM execution
//! remains a reported gap. The webtest-ui-bootbudget entry only wires the
//! harness to 10_measure.js/20_criteria.js (outside lines 1041-1048), so this
//! batch ports the entry wiring and the complete harness contract/helpers.

#[cfg(test)]
#[path = "ui_tests_batch_135/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_135/canvas_boot_mount.rs"]
mod canvas_boot_mount;

#[cfg(test)]
#[path = "ui_tests_batch_135/ui_aria.rs"]
mod ui_aria;

#[cfg(test)]
#[path = "ui_tests_batch_135/ui_aria_harness.rs"]
mod ui_aria_harness;

#[cfg(test)]
#[path = "ui_tests_batch_135/ui_aria_scan.rs"]
mod ui_aria_scan;

#[cfg(test)]
#[path = "ui_tests_batch_135/ui_aria_assert.rs"]
mod ui_aria_assert;

#[cfg(test)]
#[path = "ui_tests_batch_135/ui_aria_wcag.rs"]
mod ui_aria_wcag;

#[cfg(test)]
#[path = "ui_tests_batch_135/ui_bootbudget.rs"]
mod ui_bootbudget;

#[cfg(test)]
#[path = "ui_tests_batch_135/ui_bootbudget_harness.rs"]
mod ui_bootbudget_harness;

fn main() {
    println!(
        "ui-tests-batch-135 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-135"
    );
}
