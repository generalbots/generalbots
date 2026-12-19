//! Converted feature test module (was `ui-tests-batch-101` / `src/bin/ui_tests_batch_101/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Rust ports for pending BotUI regressions (batch 101).
//!
//! Mapped JavaScript tests:
//!   - botui/ui/suite/tests/webtest-integrations-connect/00_harness.js
//!   - botui/ui/suite/tests/webtest-integrations-connect/10_fields.js
//!   - botui/ui/suite/tests/webtest-integrations-connect/20_connect_submit.js
//!   - botui/ui/suite/tests/webtest-integrations-setup-guide.js
//!   - botui/ui/suite/tests/webtest-integrations-sharepoint-transfer.js
//!   - botui/ui/suite/tests/webtest-kyc-retail-appkit.js
//!   - botui/ui/suite/tests/webtest-mail-queue-status.js
//!   - botui/ui/suite/tests/webtest-office-fidelity.js
//!
//! The browser/vm-driven JS assertions are ported as shipped-source contracts,
//! fixture JSON checks and small pure Rust models of the exercised helpers.
//! Actual QuickJS/DOM rendering and authenticated live routes remain separate
//! evidence gaps.

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "harness.rs"]
pub mod harness;

#[cfg(test)]
#[path = "fields.rs"]
pub mod fields;

#[cfg(test)]
#[path = "connect_submit.rs"]
pub mod connect_submit;

#[cfg(test)]
#[path = "setup_guide.rs"]
pub mod setup_guide;

#[cfg(test)]
#[path = "sharepoint_transfer.rs"]
pub mod sharepoint_transfer;

#[cfg(test)]
#[path = "sharepoint_ui.rs"]
pub mod sharepoint_ui;

#[cfg(test)]
#[path = "kyc_retail_appkit.rs"]
pub mod kyc_retail_appkit;

#[cfg(test)]
#[path = "mail_queue_status.rs"]
pub mod mail_queue_status;

