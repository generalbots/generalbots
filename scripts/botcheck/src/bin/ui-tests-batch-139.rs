//! Rust ports for pending BotUI regressions (batch 139).
//!
//! Mapped JavaScript tests:
//!   - botui/ui/suite/tests/webtest-ui-timezone.js
//!   - botui/ui/suite/tests/webtest-ui-timezone/00_harness.js
//!   - botui/ui/suite/tests/webtest-ui-timezone/10_measure.js
//!   - botui/ui/suite/tests/webtest-ui-timezone/20_runtime.js
//!   - botui/ui/suite/tests/webtest-ui-timezone/30_criteria.js
//!   - botui/ui/suite/tests/webtest-video/00_common.js
//!   - botui/ui/suite/tests/webtest-video/10_cases_core.js
//!   - botui/ui/suite/tests/webtest-video/20_cases_ui.js

#[cfg(test)]
#[path = "ui_tests_batch_139/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_139/ui_timezone_entry.rs"]
mod ui_timezone_entry;

#[cfg(test)]
#[path = "ui_tests_batch_139/ui_timezone_harness.rs"]
mod ui_timezone_harness;

#[cfg(test)]
#[path = "ui_tests_batch_139/ui_timezone_measure.rs"]
mod ui_timezone_measure;

#[cfg(test)]
#[path = "ui_tests_batch_139/ui_timezone_runtime.rs"]
mod ui_timezone_runtime;

#[cfg(test)]
#[path = "ui_tests_batch_139/ui_timezone_criteria.rs"]
mod ui_timezone_criteria;

#[cfg(test)]
#[path = "ui_tests_batch_139/video_common.rs"]
mod video_common;

#[cfg(test)]
#[path = "ui_tests_batch_139/video_cases_core.rs"]
mod video_cases_core;

#[cfg(test)]
#[path = "ui_tests_batch_139/video_cases_ui.rs"]
mod video_cases_ui;

fn main() {
    println!(
        "ui-tests-batch-139 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-139"
    );
}
