//! Rust ports for pending BotUI regressions (batch 89).
//!
//! Mapped JavaScript tests (scripts/botcheck/pending.txt lines 673-680):
//!   - botui/ui/suite/tests/webtest-apps/00_harness.js
//!   - botui/ui/suite/tests/webtest-apps/calculator.js
//!   - botui/ui/suite/tests/webtest-apps/lists.js
//!   - botui/ui/suite/tests/webtest-apps/notepad.js
//!   - botui/ui/suite/tests/webtest-apps/notes.js
//!   - botui/ui/suite/tests/webtest-apps/photos.js
//!   - botui/ui/suite/tests/webtest-apps/recycle.js
//!   - botui/ui/suite/tests/webtest-apps/snapshot.js

#[cfg(test)]
#[path = "ui_tests_batch_89/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_89/webtest_apps_harness.rs"]
mod webtest_apps_harness;

#[cfg(test)]
#[path = "ui_tests_batch_89/calculator.rs"]
mod calculator;

#[cfg(test)]
#[path = "ui_tests_batch_89/lists.rs"]
mod lists;

#[cfg(test)]
#[path = "ui_tests_batch_89/notepad.rs"]
mod notepad;

#[cfg(test)]
#[path = "ui_tests_batch_89/notepad_find.rs"]
mod notepad_find;

#[cfg(test)]
#[path = "ui_tests_batch_89/notepad_rewrite.rs"]
mod notepad_rewrite;

#[cfg(test)]
#[path = "ui_tests_batch_89/notes.rs"]
mod notes;

#[cfg(test)]
#[path = "ui_tests_batch_89/photos.rs"]
mod photos;

#[cfg(test)]
#[path = "ui_tests_batch_89/recycle.rs"]
mod recycle;

#[cfg(test)]
#[path = "ui_tests_batch_89/snapshot.rs"]
mod snapshot;

fn main() {
    println!(
        "ui-tests-batch-89 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-89"
    );
}
