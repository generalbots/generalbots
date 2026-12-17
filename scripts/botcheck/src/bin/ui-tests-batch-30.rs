//! Rust ports of the UI offline suites assigned as batch 30.
//!
//! The assertions and fixtures from the JavaScript tests are reimplemented in
//! Rust with small DOM/model harnesses; the shipped frontend files are read as
//! inputs so the contract remains tied to the repository sources.

#[cfg(test)]
#[path = "ui_tests_batch_30/common.rs"]
mod common;
#[cfg(test)]
#[path = "ui_tests_batch_30/issue_3519.rs"]
mod issue_3519;
#[cfg(test)]
#[path = "ui_tests_batch_30/issue_3520.rs"]
mod issue_3520;
#[cfg(test)]
#[path = "ui_tests_batch_30/issue_3521.rs"]
mod issue_3521;
#[cfg(test)]
#[path = "ui_tests_batch_30/issue_3525.rs"]
mod issue_3525;
#[cfg(test)]
#[path = "ui_tests_batch_30/issue_3528.rs"]
mod issue_3528;
#[cfg(test)]
#[path = "ui_tests_batch_30/issue_3529.rs"]
mod issue_3529;
#[cfg(test)]
#[path = "ui_tests_batch_30/issue_3530.rs"]
mod issue_3530;
#[cfg(test)]
#[path = "ui_tests_batch_30/issue_3531.rs"]
mod issue_3531;
#[cfg(test)]
#[path = "ui_tests_batch_30/issue_4440.rs"]
mod issue_4440;
#[cfg(test)]
#[path = "ui_tests_batch_30/pos_handoff_model.rs"]
mod pos_handoff_model;

fn main() {
    println!("ui-tests-batch-30: run with `cargo test`");
}
