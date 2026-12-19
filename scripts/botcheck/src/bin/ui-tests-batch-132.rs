//! Rust ports for pending BotUI regressions (batch 132).
//!
//! Mapped JavaScript tests (`scripts/botcheck/pending.txt` lines 1017-1024):
//!   - botui/ui/suite/tests/webtest-test-floor/00_harness.js
//!   - botui/ui/suite/tests/webtest-test-floor/10_measure.js
//!   - botui/ui/suite/tests/webtest-test-floor/20_criteria.js
//!   - botui/ui/suite/tests/webtest-uat-gaps/00_canvas_stub.js
//!   - botui/ui/suite/tests/webtest-uat-gaps/00_env.js
//!   - botui/ui/suite/tests/webtest-uat-gaps/01_notes_reopen.js
//!   - botui/ui/suite/tests/webtest-uat-gaps/02_goals_30km.js
//!   - botui/ui/suite/tests/webtest-uat-gaps/03_goals_12books.js
//!
//! The JavaScript suites run shipped IIFEs inside a Node `vm` sandbox. These
//! ports use std/regex/serde_json only and never spawn Node/Python or a JS VM:
//! static audit assertions scan the checkout directly, while runtime assertions
//! are mirrored by pure-Rust fixture models of the shipped behavior. Baseline
//! counts observed in the test-floor suite are updated to this checkout and the
//! JS vm-host execution gap is reported in the batch notes.

#[cfg(test)]
#[path = "ui_tests_batch_132/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_132/test_floor_harness.rs"]
mod test_floor_harness;

#[cfg(test)]
#[path = "ui_tests_batch_132/test_floor_measure.rs"]
mod test_floor_measure;

#[cfg(test)]
#[path = "ui_tests_batch_132/test_floor_criteria.rs"]
mod test_floor_criteria;

#[cfg(test)]
#[path = "ui_tests_batch_132/uat_gaps_env.rs"]
mod uat_gaps_env;

#[cfg(test)]
#[path = "ui_tests_batch_132/uat_gaps_canvas_stub.rs"]
mod uat_gaps_canvas_stub;

#[cfg(test)]
#[path = "ui_tests_batch_132/uat_gaps_notes_reopen.rs"]
mod uat_gaps_notes_reopen;

#[cfg(test)]
#[path = "ui_tests_batch_132/goals_uat_model.rs"]
mod goals_uat_model;

#[cfg(test)]
#[path = "ui_tests_batch_132/uat_gaps_goals_30km.rs"]
mod uat_gaps_goals_30km;

#[cfg(test)]
#[path = "ui_tests_batch_132/uat_gaps_goals_12books.rs"]
mod uat_gaps_goals_12books;

fn main() {
    println!(
        "ui-tests-batch-132 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-132"
    );
}
