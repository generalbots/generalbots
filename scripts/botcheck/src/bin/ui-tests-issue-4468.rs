//! Offline Rust botcheck regression for issue #4468.
//!
//! Runs the shipped Vibe run modules in QuickJS with a minimal DOM and checks
//! project-scoped overlay/status/run reconciliation plus static overlay/toolbar
//! guarantees. No JavaScript test file or Node runtime is used.

#[cfg(test)]
#[path = "ui_tests_issue_4468/dom_harness.rs"]
mod dom_harness;

#[cfg(test)]
#[path = "ui_tests_issue_4468/scenarios.rs"]
mod scenarios;

#[cfg(test)]
#[path = "ui_tests_issue_4468/issue_4468.rs"]
mod issue_4468;

fn main() {
    println!(
        "ui-tests-issue-4468 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-issue-4468"
    );
}
