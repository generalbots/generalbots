//! Rust ports for pending BotUI regressions (batch 122).
//!
//! Mapped JavaScript tests (scripts/botcheck/pending.txt lines 937-944):
//!   - botui/ui/suite/tests/webtest-sheet-formula-rt.js
//!   - botui/ui/suite/tests/webtest-sheet-formula-rt/00_harness.js
//!   - botui/ui/suite/tests/webtest-sheet-formula-rt/10_roundtrip.js
//!   - botui/ui/suite/tests/webtest-sheet-formula-rt/20_errors_persistence.js
//!   - botui/ui/suite/tests/webtest-sheet-formula-rt/30_formula_semantics.js
//!   - botui/ui/suite/tests/webtest-sheet-functions.js
//!   - botui/ui/suite/tests/webtest-sheet-functions/00_harness.js
//!   - botui/ui/suite/tests/webtest-sheet-functions/10_functions.js
//!
//! These ports use std/regex/serde_json only. The original files execute the
//! shipped JS modules inside a Node `vm` sandbox; this port must not spawn
//! Node or execute a JS VM, so runtime assertions are pinned to the shipped
//! source contracts and mirrored by pure-Rust fixture models where practical.
//! Runtime execution remains a reported gap.

#[cfg(test)]
#[path = "ui_tests_batch_122/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_122/formula_rt_entry.rs"]
mod formula_rt_entry;

#[cfg(test)]
#[path = "ui_tests_batch_122/formula_rt_harness.rs"]
mod formula_rt_harness;

#[cfg(test)]
#[path = "ui_tests_batch_122/formula_rt_roundtrip.rs"]
mod formula_rt_roundtrip;

#[cfg(test)]
#[path = "ui_tests_batch_122/formula_rt_roundtrip_dates.rs"]
mod formula_rt_roundtrip_dates;

#[cfg(test)]
#[path = "ui_tests_batch_122/formula_rt_errors_persistence.rs"]
mod formula_rt_errors_persistence;

#[cfg(test)]
#[path = "ui_tests_batch_122/formula_rt_semantics.rs"]
mod formula_rt_semantics;

#[cfg(test)]
#[path = "ui_tests_batch_122/functions_entry.rs"]
mod functions_entry;

#[cfg(test)]
#[path = "ui_tests_batch_122/functions_harness.rs"]
mod functions_harness;

#[cfg(test)]
#[path = "ui_tests_batch_122/functions_runtime.rs"]
mod functions_runtime;

fn main() {
    println!(
        "ui-tests-batch-122 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-122"
    );
}
