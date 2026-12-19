//! Converted feature test module (was `ui-tests-batch-27` / `src/bin/ui_tests_batch_27/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Rust port of offline UI contract checks (batch 27, issues 3476-3490).
//!
//! Every helper module reimplements the pure JS/DOM/file logic in Rust
//! instead of spawning node or python. Tests read the committed source with
//! ordinary `std::fs` and run small Rust models for the shipped pure modules.

#[cfg(test)]
#[path = "mod.rs"]
pub mod batch;

