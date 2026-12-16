//! Rust port of offline UI contract checks (batch 27, issues 3476-3490).
//!
//! Every helper module reimplements the pure JS/DOM/file logic in Rust
//! instead of spawning node or python. Tests read the committed source with
//! ordinary `std::fs` and run small Rust models for the shipped pure modules.

#[cfg(test)]
#[path = "ui_tests_batch_27/mod.rs"]
mod batch;

fn main() {
    println!("ui-tests-batch-27: run with `cargo test --test` or `--bin ui-tests-batch-27 -- --tests`");
}
