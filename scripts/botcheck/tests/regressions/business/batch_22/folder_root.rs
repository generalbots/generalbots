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
#[path = "offline_contract.rs"]
pub mod offline_contract;

#[cfg(test)]
#[path = "prompt_publish_and_readonly_contract.rs"]
pub mod prompt_publish_and_readonly_contract;

#[cfg(test)]
#[path = "phone_layouts_and_touch_targets.rs"]
pub mod phone_layouts_and_touch_targets;

#[cfg(test)]
#[path = "vault_mask_contract.rs"]
pub mod vault_mask_contract;

#[cfg(test)]
#[path = "row5_rejected_match_03_keeps_selection_and_repaints.rs"]
pub mod row5_rejected_match_03_keeps_selection_and_repaints;

#[cfg(test)]
#[path = "row7_retail_pricing_after_branch_switch.rs"]
pub mod row7_retail_pricing_after_branch_switch;

#[cfg(test)]
#[path = "clock_o365.rs"]
pub mod clock_o365;

#[cfg(test)]
#[path = "confirmed_rows.rs"]
pub mod confirmed_rows;

#[cfg(test)]
#[path = "handoff_kyc.rs"]
pub mod handoff_kyc;

