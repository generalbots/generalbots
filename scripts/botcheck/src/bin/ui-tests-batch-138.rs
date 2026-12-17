//! Rust ports for pending BotUI mobile-office and timezone suites (batch 138).
//!
//! Mapped JavaScript tests:
//!   - botui/ui/suite/tests/webtest-ui-mobile-office/10_docs_runtime.js
//!   - botui/ui/suite/tests/webtest-ui-mobile-office/11_slides_runtime.js
//!   - botui/ui/suite/tests/webtest-ui-mobile-office/12_desktop_gating.js
//!   - botui/ui/suite/tests/webtest-ui-mobile-office/13_sheet_overflow.js
//!   - botui/ui/suite/tests/webtest-ui-mobile-office/20_static_gaps.js
//!   - botui/ui/suite/tests/webtest-ui-timezone.js
//!   - botui/ui/suite/tests/webtest-ui-timezone/00_harness.js
//!   - botui/ui/suite/tests/webtest-ui-timezone/10_measure.js

#[cfg(test)]
#[path = "ui_tests_batch_138/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_138/docs_runtime.rs"]
mod docs_runtime;

#[cfg(test)]
#[path = "ui_tests_batch_138/slides_model.rs"]
mod slides_model;

#[cfg(test)]
#[path = "ui_tests_batch_138/slides_runtime.rs"]
mod slides_runtime;

#[cfg(test)]
#[path = "ui_tests_batch_138/desktop_gating.rs"]
mod desktop_gating;

#[cfg(test)]
#[path = "ui_tests_batch_138/sheet_overflow.rs"]
mod sheet_overflow;

#[cfg(test)]
#[path = "ui_tests_batch_138/static_gaps.rs"]
mod static_gaps;

#[cfg(test)]
#[path = "ui_tests_batch_138/timezone_entry.rs"]
mod timezone_entry;

#[cfg(test)]
#[path = "ui_tests_batch_138/timezone_harness.rs"]
mod timezone_harness;

#[cfg(test)]
#[path = "ui_tests_batch_138/timezone_measure.rs"]
mod timezone_measure;

fn main() {
    println!(
        "ui-tests-batch-138 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-138"
    );
}
