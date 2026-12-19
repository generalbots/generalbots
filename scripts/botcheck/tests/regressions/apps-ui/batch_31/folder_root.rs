//! Converted feature test module (was `ui-tests-batch-31` / `src/bin/ui_tests_batch_31/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Rust port of the offline UI tests assigned in `scripts/botcheck/pending.txt`
//! lines 241-248:
//!
//!   * botui/ui/suite/tests/issue_3532_offline.js
//!   * botui/ui/suite/tests/issue_3533_offline.js
//!   * botui/ui/suite/tests/issue_3534_offline.js
//!   * botui/ui/suite/tests/issue_3535_offline.js
//!   * botui/ui/suite/tests/issue_3536_offline.js
//!   * botui/ui/suite/tests/issue_3537_offline.js
//!   * botui/ui/suite/tests/issue_3539_offline.js
//!   * botui/ui/suite/tests/issue_3541_offline.js
//!
//! The shipped JavaScript modules are not executed in a JS engine here: every
//! file/contract assertion is read directly with `std::fs`, and each VM/DOM
//! scenario is reproduced by a small Rust model of the module under test.

#[cfg(test)]
#[path = "support.rs"]
pub mod support;
#[cfg(test)]
#[path = "issue_3532.rs"]
pub mod issue_3532;
#[cfg(test)]
#[path = "issue_3533.rs"]
pub mod issue_3533;
#[cfg(test)]
#[path = "issue_3534.rs"]
pub mod issue_3534;
#[cfg(test)]
#[path = "issue_3535.rs"]
pub mod issue_3535;
#[cfg(test)]
#[path = "issue_3536.rs"]
pub mod issue_3536;
#[cfg(test)]
#[path = "issue_3537.rs"]
pub mod issue_3537;
#[cfg(test)]
#[path = "issue_3539.rs"]
pub mod issue_3539;
#[cfg(test)]
#[path = "issue_3541.rs"]
pub mod issue_3541;

