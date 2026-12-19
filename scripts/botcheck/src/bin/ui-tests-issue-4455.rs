//! Offline Rust botcheck regression for issue #4455.
//!
//! Executes the shipped Vibe run modules (01_state.js, 02_render.js,
//! 03_polling.js, 04_transport.js) inside QuickJS with a minimal DOM and
//! synthetic telemetry events. No JavaScript test file or Node runtime is used.

#[cfg(test)]
#[path = "ui_tests_issue_4455/dom_harness.rs"]
mod dom_harness;

#[cfg(test)]
#[path = "ui_tests_issue_4455/scenarios_polling.rs"]
mod scenarios_polling;

#[cfg(test)]
#[path = "ui_tests_issue_4455/scenarios_sync.rs"]
mod scenarios_sync;

#[cfg(test)]
#[path = "ui_tests_issue_4455/issue_4455.rs"]
mod issue_4455;

fn main() {
    println!(
        "ui-tests-issue-4455 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-issue-4455"
    );
}
