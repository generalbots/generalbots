//! Rust ports for pending BotUI regressions (batch 103).
//!
//! Mapped JavaScript tests:
//!   - botui/ui/suite/tests/webtest-office-fidelity/103_sheet_anchored_undo.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/104_slides_anchored_undo.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/105_calendar_standalone_shared.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/10_roundtrip.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/11_helpers.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/12_fuzz.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/20_static.js
//!   - botui/ui/suite/tests/webtest-office-fidelity/25_recent_fixes.js

#[cfg(test)]
#[path = "ui_tests_batch_103/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_103/office_zip.rs"]
mod office_zip;

#[cfg(test)]
#[path = "ui_tests_batch_103/office_export.rs"]
mod office_export;

#[cfg(test)]
#[path = "ui_tests_batch_103/office_pptx.rs"]
mod office_pptx;

#[cfg(test)]
#[path = "ui_tests_batch_103/office_preview.rs"]
mod office_preview;

#[cfg(test)]
#[path = "ui_tests_batch_103/office_features.rs"]
mod office_features;

#[cfg(test)]
#[path = "ui_tests_batch_103/office_corpus.rs"]
mod office_corpus;

#[cfg(test)]
#[path = "ui_tests_batch_103/sheet_anchored_model.rs"]
mod sheet_anchored_model;

#[cfg(test)]
#[path = "ui_tests_batch_103/slides_anchored_registry.rs"]
mod slides_anchored_registry;

#[cfg(test)]
#[path = "ui_tests_batch_103/slides_anchored_model.rs"]
mod slides_anchored_model;

#[cfg(test)]
#[path = "ui_tests_batch_103/slides_anchored_apply.rs"]
mod slides_anchored_apply;

#[cfg(test)]
#[path = "ui_tests_batch_103/sheet_anchored_undo.rs"]
mod sheet_anchored_undo;

#[cfg(test)]
#[path = "ui_tests_batch_103/slides_anchored_undo.rs"]
mod slides_anchored_undo;

#[cfg(test)]
#[path = "ui_tests_batch_103/calendar_standalone_shared.rs"]
mod calendar_standalone_shared;

#[cfg(test)]
#[path = "ui_tests_batch_103/roundtrip.rs"]
mod roundtrip;

#[cfg(test)]
#[path = "ui_tests_batch_103/helpers.rs"]
mod helpers;

#[cfg(test)]
#[path = "ui_tests_batch_103/fuzz.rs"]
mod fuzz;

#[cfg(test)]
#[path = "ui_tests_batch_103/static_checks.rs"]
mod static_checks;

#[cfg(test)]
#[path = "ui_tests_batch_103/recent_fixes.rs"]
mod recent_fixes;

fn main() {
    println!(
        "ui-tests-batch-103 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-103"
    );
}
