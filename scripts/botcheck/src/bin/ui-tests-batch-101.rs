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
#[path = "ui_tests_batch_101/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_101/harness.rs"]
mod harness;

#[cfg(test)]
#[path = "ui_tests_batch_101/fields.rs"]
mod fields;

#[cfg(test)]
#[path = "ui_tests_batch_101/connect_submit.rs"]
mod connect_submit;

#[cfg(test)]
#[path = "ui_tests_batch_101/setup_guide.rs"]
mod setup_guide;

#[cfg(test)]
#[path = "ui_tests_batch_101/sharepoint_transfer.rs"]
mod sharepoint_transfer;

#[cfg(test)]
#[path = "ui_tests_batch_101/sharepoint_ui.rs"]
mod sharepoint_ui;

#[cfg(test)]
#[path = "ui_tests_batch_101/kyc_retail_appkit.rs"]
mod kyc_retail_appkit;

#[cfg(test)]
#[path = "ui_tests_batch_101/mail_queue_status.rs"]
mod mail_queue_status;

#[cfg(test)]
#[path = "ui_tests_batch_101/office_fidelity.rs"]
mod office_fidelity;

fn main() {
    println!(
        "ui-tests-batch-101 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-101"
    );
}
