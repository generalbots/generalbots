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
#[path = "ui_tests_batch_100/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_100/gb7_issues.rs"]
mod gb7_issues;

#[cfg(test)]
#[path = "ui_tests_batch_100/gb7_sanitize_xss.rs"]
mod gb7_sanitize_xss;

#[cfg(test)]
#[path = "ui_tests_batch_100/gb7_multichat_failclosed.rs"]
mod gb7_multichat_failclosed;

#[cfg(test)]
#[path = "ui_tests_batch_100/gb7_sanitizer_corpus.rs"]
mod gb7_sanitizer_corpus;

#[cfg(test)]
#[path = "ui_tests_batch_100/goals_autotask_card.rs"]
mod goals_autotask_card;

#[cfg(test)]
#[path = "ui_tests_batch_100/goals_autotask_stub.rs"]
mod goals_autotask_stub;

#[cfg(test)]
#[path = "ui_tests_batch_100/integrations_automation_status.rs"]
mod integrations_automation_status;

#[cfg(test)]
#[path = "ui_tests_batch_100/integrations_connect.rs"]
mod integrations_connect;

fn main() {
    println!(
        "ui-tests-batch-100 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-100"
    );
}
