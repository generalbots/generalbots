//! Converted feature test module (was `ui-tests-batch-139` / `src/bin/ui_tests_batch_139/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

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
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "ui_timezone_entry.rs"]
pub mod ui_timezone_entry;

#[cfg(test)]
#[path = "ui_timezone_harness.rs"]
pub mod ui_timezone_harness;

#[cfg(test)]
#[path = "ui_timezone_measure.rs"]
pub mod ui_timezone_measure;

#[cfg(test)]
#[path = "ui_timezone_runtime.rs"]
pub mod ui_timezone_runtime;

#[cfg(test)]
#[path = "ui_timezone_criteria.rs"]
pub mod ui_timezone_criteria;

#[cfg(test)]
#[path = "video_common.rs"]
pub mod video_common;

#[cfg(test)]
#[path = "video_cases_core.rs"]
pub mod video_cases_core;

#[cfg(test)]
#[path = "video_cases_ui.rs"]
pub mod video_cases_ui;

