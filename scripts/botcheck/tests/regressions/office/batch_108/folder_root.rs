//! Converted feature test module (was `ui-tests-batch-108` / `src/bin/ui_tests_batch_108/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Rust ports for pending BotUI regressions (batch 108).
//!
//! Mapped JavaScript tests:
//!   - botui/ui/suite/tests/webtest-office-fidelity/57_link_inventory.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/58_agent_undo_gap.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/59_confirm_cancel_gate.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/60_transfer_audit_gap.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/61_db_failure_debt.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/62_undo_transfer_guard.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/63_suite_asset_refs.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/64_settings_fetch_budget.js

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "link_inventory.rs"]
pub mod link_inventory;

#[cfg(test)]
#[path = "agent_undo_gap.rs"]
pub mod agent_undo_gap;

#[cfg(test)]
#[path = "confirm_cancel_gate.rs"]
pub mod confirm_cancel_gate;

#[cfg(test)]
#[path = "transfer_audit_gap.rs"]
pub mod transfer_audit_gap;

#[cfg(test)]
#[path = "db_failure_debt.rs"]
pub mod db_failure_debt;

#[cfg(test)]
#[path = "undo_model.rs"]
pub mod undo_model;

#[cfg(test)]
#[path = "undo_store.rs"]
pub mod undo_store;

#[cfg(test)]
#[path = "transfer_guard.rs"]
pub mod transfer_guard;

#[cfg(test)]
#[path = "suite_asset_refs.rs"]
pub mod suite_asset_refs;

#[cfg(test)]
#[path = "settings_fetch_budget.rs"]
pub mod settings_fetch_budget;

