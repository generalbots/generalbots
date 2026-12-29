//! Converted feature test module (was `ui-tests-batch-30` / `src/bin/ui_tests_batch_30/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Rust ports of the UI offline suites assigned as batch 30.
//!
//! The assertions and fixtures from the JavaScript tests are reimplemented in
//! Rust with small DOM/model harnesses; the shipped frontend files are read as
//! inputs so the contract remains tied to the repository sources.

#[cfg(test)]
#[path = "common.rs"]
pub mod common;
#[cfg(test)]
#[path = "issue_3519.rs"]
pub mod issue_3519;
#[cfg(test)]
#[path = "issue_3520.rs"]
pub mod issue_3520;
#[cfg(test)]
#[path = "issue_3521.rs"]
pub mod issue_3521;
#[cfg(test)]
#[path = "issue_3525.rs"]
pub mod issue_3525;
#[cfg(test)]
#[path = "issue_3528.rs"]
pub mod issue_3528;
#[cfg(test)]
#[path = "issue_3529.rs"]
pub mod issue_3529;
#[cfg(test)]
#[path = "retail_sample_boot.rs"]
pub mod retail_sample_boot;
#[cfg(test)]
#[path = "timeclock_sample_boot.rs"]
pub mod timeclock_sample_boot;
#[cfg(test)]
#[path = "products_sample_boot.rs"]
pub mod products_sample_boot;
#[cfg(test)]
#[path = "issue_3530.rs"]
pub mod issue_3530;
#[cfg(test)]
#[path = "issue_3531.rs"]
pub mod issue_3531;
#[cfg(test)]
#[path = "issue_4440.rs"]
pub mod issue_4440;
#[cfg(test)]
#[path = "pos_handoff_model.rs"]
pub mod pos_handoff_model;

