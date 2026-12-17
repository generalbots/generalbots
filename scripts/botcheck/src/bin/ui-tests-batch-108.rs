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
#[path = "ui_tests_batch_108/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_108/link_inventory.rs"]
mod link_inventory;

#[cfg(test)]
#[path = "ui_tests_batch_108/agent_undo_gap.rs"]
mod agent_undo_gap;

#[cfg(test)]
#[path = "ui_tests_batch_108/confirm_cancel_gate.rs"]
mod confirm_cancel_gate;

#[cfg(test)]
#[path = "ui_tests_batch_108/transfer_audit_gap.rs"]
mod transfer_audit_gap;

#[cfg(test)]
#[path = "ui_tests_batch_108/db_failure_debt.rs"]
mod db_failure_debt;

#[cfg(test)]
#[path = "ui_tests_batch_108/undo_model.rs"]
mod undo_model;

#[cfg(test)]
#[path = "ui_tests_batch_108/undo_store.rs"]
mod undo_store;

#[cfg(test)]
#[path = "ui_tests_batch_108/transfer_guard.rs"]
mod transfer_guard;

#[cfg(test)]
#[path = "ui_tests_batch_108/suite_asset_refs.rs"]
mod suite_asset_refs;

#[cfg(test)]
#[path = "ui_tests_batch_108/settings_fetch_budget.rs"]
mod settings_fetch_budget;

fn main() {
    println!(
        "ui-tests-batch-108 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-108"
    );
}
