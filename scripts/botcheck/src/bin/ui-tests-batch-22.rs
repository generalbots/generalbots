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
#[path = "ui_tests_batch_22/helpers.rs"]
mod helpers;

#[cfg(test)]
#[path = "ui_tests_batch_22/models.rs"]
mod models;

#[cfg(test)]
#[path = "ui_tests_batch_22/issue_3343.rs"]
mod issue_3343;

#[cfg(test)]
#[path = "ui_tests_batch_22/issue_3344.rs"]
mod issue_3344;

#[cfg(test)]
#[path = "ui_tests_batch_22/issue_3357.rs"]
mod issue_3357;

#[cfg(test)]
#[path = "ui_tests_batch_22/issue_3361.rs"]
mod issue_3361;

#[cfg(test)]
#[path = "ui_tests_batch_22/issue_3361_banking.rs"]
mod issue_3361_banking;

#[cfg(test)]
#[path = "ui_tests_batch_22/issue_3361_retail.rs"]
mod issue_3361_retail;

#[cfg(test)]
#[path = "ui_tests_batch_22/issue_3361_clock_o365.rs"]
mod issue_3361_clock_o365;

#[cfg(test)]
#[path = "ui_tests_batch_22/issue_3361_confirmed_rows.rs"]
mod issue_3361_confirmed_rows;

#[cfg(test)]
#[path = "ui_tests_batch_22/issue_3361_handoff_kyc.rs"]
mod issue_3361_handoff_kyc;

fn main() {}
