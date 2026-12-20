//! Converted feature test module (was `ui-tests-batch-100` / `src/bin/ui_tests_batch_100/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Rust ports for pending BotUI regressions (batch 100).
//!
//! Mapped JavaScript tests:
//!   - botui/ui/suite/tests/webtest-gb7/50_issues.js
//!   - botui/ui/suite/tests/webtest-gb7/55_sanitize_xss.js
//!   - botui/ui/suite/tests/webtest-gb7/57_multichat_failclosed.js
//!   - botui/ui/suite/tests/webtest-gb7/60_sanitizer_corpus.js
//!   - botui/ui/suite/tests/webtest-goals-autotask-card.js
//!   - botui/ui/suite/tests/webtest-goals-autotask-stub.js
//!   - botui/ui/suite/tests/webtest-integrations-automation-status.js
//!   - botui/ui/suite/tests/webtest-integrations-connect.js

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "gb7_issues.rs"]
pub mod gb7_issues;

#[cfg(test)]
#[path = "gb7_sanitize_xss.rs"]
pub mod gb7_sanitize_xss;

#[cfg(test)]
#[path = "gb7_multichat_failclosed.rs"]
pub mod gb7_multichat_failclosed;

#[cfg(test)]
#[path = "gb7_sanitizer_corpus.rs"]
pub mod gb7_sanitizer_corpus;

#[cfg(test)]
#[path = "goals_autotask_card.rs"]
pub mod goals_autotask_card;

#[cfg(test)]
#[path = "integrations_automation_status.rs"]
pub mod integrations_automation_status;

#[cfg(test)]
#[path = "integrations_connect.rs"]
pub mod integrations_connect;

