//! Converted feature test module (was `ui-tests-batch-111` / `src/bin/ui_tests_batch_111/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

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
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "i18n_cache_revision.rs"]
pub mod i18n_cache_revision;

#[cfg(test)]
#[path = "chat_access_failure.rs"]
pub mod chat_access_failure;

#[cfg(test)]
#[path = "chat_access_behavior.rs"]
pub mod chat_access_behavior;

#[cfg(test)]
#[path = "chat_access_nonvacuity.rs"]
pub mod chat_access_nonvacuity;

#[cfg(test)]
#[path = "local_partials_serving.rs"]
pub mod local_partials_serving;

#[cfg(test)]
#[path = "export_progress_cancel.rs"]
pub mod export_progress_cancel;

#[cfg(test)]
#[path = "export_progress_behavior.rs"]
pub mod export_progress_behavior;

#[cfg(test)]
#[path = "slides_import_persistence.rs"]
pub mod slides_import_persistence;

#[cfg(test)]
#[path = "sweep_null_dropdown.rs"]
pub mod sweep_null_dropdown;

#[cfg(test)]
#[path = "sweep_null_dropdown_behavior.rs"]
pub mod sweep_null_dropdown_behavior;

#[cfg(test)]
#[path = "tasks_reinit_idempotence.rs"]
pub mod tasks_reinit_idempotence;

