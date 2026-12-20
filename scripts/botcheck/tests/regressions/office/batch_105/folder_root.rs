//! Converted feature test module (was `ui-tests-batch-105` / `src/bin/ui_tests_batch_105/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Rust ports for pending BotUI regressions (batch 105).
//!
//! Mapped JavaScript tests:
//!   - botui/ui/suite/tests/webtest-office-fidelity/33_access_audit.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/34_perf_marks.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/35_sharing_gaps.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/36_link_expiry.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/37_sheet_toolbar_theme.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/38_chunker_prose.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/39_admin_verb_rbac.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/40_agent_parity_gaps.js
//!
//! These suites are source-contract checks in JavaScript, so the ports keep
//! the same file/span/order assertions in Rust with std/regex only.
//! `knownBug` suites are ported as source assertions that document the
//! currently shipped gaps; they do not spawn a browser or Node runtime.

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "access_audit.rs"]
pub mod access_audit;

#[cfg(test)]
#[path = "perf_marks.rs"]
pub mod perf_marks;

#[cfg(test)]
#[path = "sharing_gaps.rs"]
pub mod sharing_gaps;

#[cfg(test)]
#[path = "link_expiry.rs"]
pub mod link_expiry;

#[cfg(test)]
#[path = "sheet_toolbar_theme.rs"]
pub mod sheet_toolbar_theme;

#[cfg(test)]
#[path = "chunker_prose.rs"]
pub mod chunker_prose;

#[cfg(test)]
#[path = "admin_verb_rbac.rs"]
pub mod admin_verb_rbac;

#[cfg(test)]
#[path = "agent_parity_gaps.rs"]
pub mod agent_parity_gaps;

