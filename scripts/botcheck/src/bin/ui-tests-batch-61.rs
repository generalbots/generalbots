//! Offline Rust audit for the #4215/#4216 pivot dialog, preview bounds,
//! saved pivots, explicit commits, undo and stale-data handling.
//!
//! The tests inspect the shipped JS/CSS/HTML contracts and mirror the critical
//! edge cases in Rust; they never spawn node, python or a browser.

#[cfg(test)]
#[path = "ui_tests_batch_61/pivot_audit.rs"]
mod pivot_audit;

fn main() {
    println!(
        "ui-tests-batch-61 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-61"
    );
}
