//! Converted feature test module (was `ui-tests-batch-107` / `src/bin/ui_tests_batch_107/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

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
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "track_changes_admin_gate.rs"]
pub mod track_changes_admin_gate;

#[cfg(test)]
#[path = "docs_collab_docid.rs"]
pub mod docs_collab_docid;

#[cfg(test)]
#[path = "docs_collab_lifecycle.rs"]
pub mod docs_collab_lifecycle;

#[cfg(test)]
#[path = "docs_blank_collab.rs"]
pub mod docs_blank_collab;

#[cfg(test)]
#[path = "interop_gaps.rs"]
pub mod interop_gaps;

#[cfg(test)]
#[path = "view_ip_hook.rs"]
pub mod view_ip_hook;

#[cfg(test)]
#[path = "link_download_policy.rs"]
pub mod link_download_policy;

#[cfg(test)]
#[path = "clippy_baseline_gate.rs"]
pub mod clippy_baseline_gate;

