//! Offline Rust ports of eight botui regression tests (#3593, #3596, #3601,
//! #3602, #3604, #3607, #3608, #3609).
//!
//! Each helper module reads the shipped JavaScript source as a contract and
//! reimplements the exercised DOM/VM/file behaviour in Rust so the assertions
//! run without spawning node or python.

#[cfg(test)]
#[path = "ui_tests_batch_07/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_07/issue_3593.rs"]
mod issue_3593;

#[cfg(test)]
#[path = "ui_tests_batch_07/issue_3596.rs"]
mod issue_3596;

#[cfg(test)]
#[path = "ui_tests_batch_07/issue_3601.rs"]
mod issue_3601;

#[cfg(test)]
#[path = "ui_tests_batch_07/issue_3602.rs"]
mod issue_3602;

#[cfg(test)]
#[path = "ui_tests_batch_07/issue_3604.rs"]
mod issue_3604;

#[cfg(test)]
#[path = "ui_tests_batch_07/issue_3607.rs"]
mod issue_3607;

#[cfg(test)]
#[path = "ui_tests_batch_07/issue_3608.rs"]
mod issue_3608;

#[cfg(test)]
#[path = "ui_tests_batch_07/issue_3609.rs"]
mod issue_3609;

fn main() {
    println!("ui-tests-batch-07 is compiled as #[cfg(test)] tests; run cargo test --bin ui-tests-batch-07");
}
