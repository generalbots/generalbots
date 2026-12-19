//! Offline Rust botcheck regression for issue #4340.
//!
//! Reads the shipped Vibe pipeline and UI sources and exercises the stage
//! state model in Rust. It never starts Node, a browser or the server.

#[cfg(test)]
#[path = "ui_tests_issue_4340/issue_4340.rs"]
mod issue_4340;

fn main() {
    println!(
        "ui-tests-issue-4340 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-issue-4340"
    );
}
