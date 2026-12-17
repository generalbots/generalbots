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
#[path = "ui_tests_batch_105/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_105/access_audit.rs"]
mod access_audit;

#[cfg(test)]
#[path = "ui_tests_batch_105/perf_marks.rs"]
mod perf_marks;

#[cfg(test)]
#[path = "ui_tests_batch_105/sharing_gaps.rs"]
mod sharing_gaps;

#[cfg(test)]
#[path = "ui_tests_batch_105/link_expiry.rs"]
mod link_expiry;

#[cfg(test)]
#[path = "ui_tests_batch_105/sheet_toolbar_theme.rs"]
mod sheet_toolbar_theme;

#[cfg(test)]
#[path = "ui_tests_batch_105/chunker_prose.rs"]
mod chunker_prose;

#[cfg(test)]
#[path = "ui_tests_batch_105/admin_verb_rbac.rs"]
mod admin_verb_rbac;

#[cfg(test)]
#[path = "ui_tests_batch_105/agent_parity_gaps.rs"]
mod agent_parity_gaps;

fn main() {
    println!(
        "ui-tests-batch-105 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-105"
    );
}
