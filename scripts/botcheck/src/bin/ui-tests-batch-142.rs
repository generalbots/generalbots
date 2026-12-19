//! Rust ports for pending BotUI regressions (batch 142).
//!
//! Mapped JavaScript tests (`scripts/botcheck/pending.txt` lines 1097-1098):
//!   - botui/ui/suite/tests/issue_4230_signup_resume_offline.js
//!   - botui/ui/suite/tests/issue_4232_bot_create_offline.js
//!
//! Those two JavaScript files are not present in this checkout, so these ports
//! assert the shipped #4230/#4232 source contracts directly and mirror the
//! exported pure JS helpers with std/regex/serde_json fixture models. No Node,
//! Python or JavaScript VM is spawned; browser DOM event wiring and the absent
//! JS harness files remain reported gaps.

#[cfg(test)]
#[path = "ui_tests_batch_142/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_142/issue_4230.rs"]
mod issue_4230;

#[cfg(test)]
#[path = "ui_tests_batch_142/issue_4230_server.rs"]
mod issue_4230_server;

#[cfg(test)]
#[path = "ui_tests_batch_142/issue_4232.rs"]
mod issue_4232;

#[cfg(test)]
#[path = "ui_tests_batch_142/issue_4232_server.rs"]
mod issue_4232_server;

#[cfg(test)]
#[path = "ui_tests_batch_142/issue_4232_fragments.rs"]
mod issue_4232_fragments;

fn main() {
    println!(
        "ui-tests-batch-142 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-142"
    );
}
