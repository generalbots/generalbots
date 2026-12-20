//! Converted feature test module (was `ui-tests-batch-122` / `src/bin/ui_tests_batch_122/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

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
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "formula_rt_roundtrip.rs"]
pub mod formula_rt_roundtrip;

#[cfg(test)]
#[path = "formula_rt_roundtrip_dates.rs"]
pub mod formula_rt_roundtrip_dates;

#[cfg(test)]
#[path = "formula_rt_errors_persistence.rs"]
pub mod formula_rt_errors_persistence;

#[cfg(test)]
#[path = "formula_rt_semantics.rs"]
pub mod formula_rt_semantics;

#[cfg(test)]
#[path = "functions_runtime.rs"]
pub mod functions_runtime;

