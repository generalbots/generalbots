//! Converted feature test module (was `ui-tests-batch-47` / `src/bin/ui_tests_batch_47/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Rust port of offline UI contract checks (batch 47, issues 3771-3781).
//!
//! Every helper module replaces the original Node VM / Python assertion
//! harness with a small pure-Rust model plus source-contract checks over the
//! committed files. No node or python process is spawned.

#[cfg(test)]
#[path = "mod.rs"]
pub mod batch;

