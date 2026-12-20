//! Converted feature test module (was `ui-tests-batch-07` / `src/bin/ui_tests_batch_07/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Offline Rust ports of eight botui regression tests (#3593, #3596, #3601,
//! #3602, #3604, #3607, #3608, #3609).
//!
//! Each helper module reads the shipped JavaScript source as a contract and
//! reimplements the exercised DOM/VM/file behaviour in Rust so the assertions
//! run without spawning node or python.

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "issue_3593.rs"]
pub mod issue_3593;

#[cfg(test)]
#[path = "issue_3596.rs"]
pub mod issue_3596;

#[cfg(test)]
#[path = "issue_3601.rs"]
pub mod issue_3601;

#[cfg(test)]
#[path = "issue_3602.rs"]
pub mod issue_3602;

#[cfg(test)]
#[path = "issue_3604.rs"]
pub mod issue_3604;

#[cfg(test)]
#[path = "issue_3607.rs"]
pub mod issue_3607;

#[cfg(test)]
#[path = "issue_3608.rs"]
pub mod issue_3608;

#[cfg(test)]
#[path = "issue_3609.rs"]
pub mod issue_3609;

