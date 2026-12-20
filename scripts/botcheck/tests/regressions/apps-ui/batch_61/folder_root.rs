//! Converted feature test module (was `ui-tests-batch-61` / `src/bin/ui_tests_batch_61/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Offline Rust audit for the #4215/#4216 pivot dialog, preview bounds,
//! saved pivots, explicit commits, undo and stale-data handling.
//!
//! The tests inspect the shipped JS/CSS/HTML contracts and mirror the critical
//! edge cases in Rust; they never spawn node, python or a browser.

#[cfg(test)]
#[path = "pivot_audit.rs"]
pub mod pivot_audit;

