//! Rust port of offline UI contract checks (batch 47, issues 3771-3781).
//!
//! Every helper module replaces the original Node VM / Python assertion
//! harness with a small pure-Rust model plus source-contract checks over the
//! committed files. No node or python process is spawned.

#[cfg(test)]
#[path = "ui_tests_batch_47/mod.rs"]
mod batch;

fn main() {
    println!("ui-tests-batch-47: run with `cargo test --bin ui-tests-batch-47`");
}
