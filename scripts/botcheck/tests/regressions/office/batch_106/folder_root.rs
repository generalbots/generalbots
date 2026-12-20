//! Converted feature test module (was `ui-tests-batch-106` / `src/bin/ui_tests_batch_106/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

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
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "consent_preview_ui.rs"]
pub mod consent_preview_ui;

#[cfg(test)]
#[path = "fidelity_coverage_matrix.rs"]
pub mod fidelity_coverage_matrix;

#[cfg(test)]
#[path = "citation_directive.rs"]
pub mod citation_directive;

#[cfg(test)]
#[path = "sharing_acl_gaps.rs"]
pub mod sharing_acl_gaps;

#[cfg(test)]
#[path = "sheet_scale_fixes.rs"]
pub mod sheet_scale_fixes;

#[cfg(test)]
#[path = "export_acl_gate.rs"]
pub mod export_acl_gate;

#[cfg(test)]
#[path = "activity_ip_wiring.rs"]
pub mod activity_ip_wiring;

#[cfg(test)]
#[path = "sheet_a11y_live.rs"]
pub mod sheet_a11y_live;

