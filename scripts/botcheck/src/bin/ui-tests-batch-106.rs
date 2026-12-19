//! Rust ports for pending BotUI regressions (batch 106).
//!
//! Mapped JavaScript tests:
//!   - botui/ui/suite/tests/webtest-office-fidelity/41_consent_preview_ui.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/42_fidelity_coverage_matrix.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/43_citation_directive.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/44_sharing_acl_gaps.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/45_sheet_scale_fixes.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/46_export_acl_gate.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/47_activity_ip_wiring.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/48_sheet_a11y_live.js

#[cfg(test)]
#[path = "ui_tests_batch_106/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_106/consent_preview_ui.rs"]
mod consent_preview_ui;

#[cfg(test)]
#[path = "ui_tests_batch_106/fidelity_coverage_matrix.rs"]
mod fidelity_coverage_matrix;

#[cfg(test)]
#[path = "ui_tests_batch_106/citation_directive.rs"]
mod citation_directive;

#[cfg(test)]
#[path = "ui_tests_batch_106/sharing_acl_gaps.rs"]
mod sharing_acl_gaps;

#[cfg(test)]
#[path = "ui_tests_batch_106/sheet_scale_fixes.rs"]
mod sheet_scale_fixes;

#[cfg(test)]
#[path = "ui_tests_batch_106/export_acl_gate.rs"]
mod export_acl_gate;

#[cfg(test)]
#[path = "ui_tests_batch_106/activity_ip_wiring.rs"]
mod activity_ip_wiring;

#[cfg(test)]
#[path = "ui_tests_batch_106/sheet_a11y_live.rs"]
mod sheet_a11y_live;

fn main() {
    println!(
        "ui-tests-batch-106 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-106"
    );
}
