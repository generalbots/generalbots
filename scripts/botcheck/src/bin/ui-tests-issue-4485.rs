//! Offline Rust botcheck regression for issue #4485.
//!
//! Executes the shipped Plan modules inside QuickJS with a minimal DOM that
//! models direct open, desktop late script injection, close/reopen cycles and
//! two simultaneous windows. No JavaScript test file or Node runtime is used.

#[cfg(test)]
#[path = "ui_tests_issue_4485/issue_4485.rs"]
mod issue_4485;

fn main() {
    println!(
        "ui-tests-issue-4485 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-issue-4485"
    );
}
