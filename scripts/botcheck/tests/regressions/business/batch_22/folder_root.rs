//! Converted feature test module (was `ui-tests-batch-22` / `src/bin/ui_tests_batch_22/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Rust port of botcheck pending batch 22 (lines 169-176):
//!   * issue_3343_offline.js
//!   * issue_3344_offline.js
//!   * issue_3357_offline.js
//!   * issue_3361_banking_retail_offline.js
//!   * issue_3361_clock_o365_offline.js
//!   * issue_3361_confirmed_rows_offline.js
//!   * issue_3361_handoff_kyc_offline.js
//!   * issue_3361_offline.js
//!
//! The DOM/VM/file assertions are reimplemented in Rust (mini DOM/state models
//! plus source contracts); nothing spawns node or python.

#[cfg(test)]
#[path = "helpers.rs"]
pub mod helpers;

#[cfg(test)]
#[path = "models.rs"]
pub mod models;

#[cfg(test)]
#[path = "issue_3343.rs"]
pub mod issue_3343;

#[cfg(test)]
#[path = "issue_3344.rs"]
pub mod issue_3344;

#[cfg(test)]
#[path = "issue_3357.rs"]
pub mod issue_3357;

#[cfg(test)]
#[path = "issue_3361.rs"]
pub mod issue_3361;

#[cfg(test)]
#[path = "issue_3361_banking.rs"]
pub mod issue_3361_banking;

#[cfg(test)]
#[path = "issue_3361_retail.rs"]
pub mod issue_3361_retail;

#[cfg(test)]
#[path = "issue_3361_clock_o365.rs"]
pub mod issue_3361_clock_o365;

#[cfg(test)]
#[path = "issue_3361_confirmed_rows.rs"]
pub mod issue_3361_confirmed_rows;

#[cfg(test)]
#[path = "issue_3361_handoff_kyc.rs"]
pub mod issue_3361_handoff_kyc;

