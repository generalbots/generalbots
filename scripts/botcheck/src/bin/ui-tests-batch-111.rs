//! Rust ports for pending BotUI regressions (batch 111).
//!
//! Mapped JavaScript tests:
//!   - botui/ui/suite/tests/webtest-office-fidelity/81_i18n_cache_revision.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/82_chat_access_failure.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/82b_chat_access_failure_nonvacuity.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/83_local_partials_serving.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/84_export_progress_cancel.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/85_slides_import_persistence.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/86_sweep_null_dropdown_resolve.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/87_tasks_reinit_idempotence.js

#[cfg(test)]
#[path = "ui_tests_batch_111/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_111/i18n_cache_revision.rs"]
mod i18n_cache_revision;

#[cfg(test)]
#[path = "ui_tests_batch_111/chat_access_failure.rs"]
mod chat_access_failure;

#[cfg(test)]
#[path = "ui_tests_batch_111/chat_access_behavior.rs"]
mod chat_access_behavior;

#[cfg(test)]
#[path = "ui_tests_batch_111/chat_access_nonvacuity.rs"]
mod chat_access_nonvacuity;

#[cfg(test)]
#[path = "ui_tests_batch_111/local_partials_serving.rs"]
mod local_partials_serving;

#[cfg(test)]
#[path = "ui_tests_batch_111/export_progress_cancel.rs"]
mod export_progress_cancel;

#[cfg(test)]
#[path = "ui_tests_batch_111/export_progress_behavior.rs"]
mod export_progress_behavior;

#[cfg(test)]
#[path = "ui_tests_batch_111/slides_import_persistence.rs"]
mod slides_import_persistence;

#[cfg(test)]
#[path = "ui_tests_batch_111/sweep_null_dropdown.rs"]
mod sweep_null_dropdown;

#[cfg(test)]
#[path = "ui_tests_batch_111/sweep_null_dropdown_behavior.rs"]
mod sweep_null_dropdown_behavior;

#[cfg(test)]
#[path = "ui_tests_batch_111/tasks_reinit_idempotence.rs"]
mod tasks_reinit_idempotence;

fn main() {
    println!(
        "ui-tests-batch-111 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-111"
    );
}
