//! Rust ports for pending BotUI regressions (batch 107).
//!
//! Mapped JavaScript tests:
//!   - botui/ui/suite/tests/webtest-office-fidelity/49_track_changes_admin_gate.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/50_docs_collab_docid.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/51_docs_collab_lifecycle.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/52_docs_blank_collab.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/53_interop_gaps.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/54_view_ip_hook.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/55_link_download_policy.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/56_clippy_baseline_gate.js

#[cfg(test)]
#[path = "ui_tests_batch_107/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_107/track_changes_admin_gate.rs"]
mod track_changes_admin_gate;

#[cfg(test)]
#[path = "ui_tests_batch_107/docs_collab_docid.rs"]
mod docs_collab_docid;

#[cfg(test)]
#[path = "ui_tests_batch_107/docs_collab_lifecycle.rs"]
mod docs_collab_lifecycle;

#[cfg(test)]
#[path = "ui_tests_batch_107/docs_blank_collab.rs"]
mod docs_blank_collab;

#[cfg(test)]
#[path = "ui_tests_batch_107/interop_gaps.rs"]
mod interop_gaps;

#[cfg(test)]
#[path = "ui_tests_batch_107/view_ip_hook.rs"]
mod view_ip_hook;

#[cfg(test)]
#[path = "ui_tests_batch_107/link_download_policy.rs"]
mod link_download_policy;

#[cfg(test)]
#[path = "ui_tests_batch_107/clippy_baseline_gate.rs"]
mod clippy_baseline_gate;

fn main() {
    println!(
        "ui-tests-batch-107 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-107"
    );
}
