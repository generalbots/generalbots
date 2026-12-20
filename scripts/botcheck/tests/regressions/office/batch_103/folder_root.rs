//! Converted feature test module (was `ui-tests-batch-103` / `src/bin/ui_tests_batch_103/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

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
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "office_zip.rs"]
pub mod office_zip;

#[cfg(test)]
#[path = "office_export.rs"]
pub mod office_export;

#[cfg(test)]
#[path = "office_pptx.rs"]
pub mod office_pptx;

#[cfg(test)]
#[path = "office_preview.rs"]
pub mod office_preview;

#[cfg(test)]
#[path = "office_features.rs"]
pub mod office_features;

#[cfg(test)]
#[path = "office_corpus.rs"]
pub mod office_corpus;

#[cfg(test)]
#[path = "sheet_anchored_model.rs"]
pub mod sheet_anchored_model;

#[cfg(test)]
#[path = "slides_anchored_registry.rs"]
pub mod slides_anchored_registry;

#[cfg(test)]
#[path = "slides_anchored_model.rs"]
pub mod slides_anchored_model;

#[cfg(test)]
#[path = "slides_anchored_apply.rs"]
pub mod slides_anchored_apply;

#[cfg(test)]
#[path = "sheet_anchored_undo.rs"]
pub mod sheet_anchored_undo;

#[cfg(test)]
#[path = "slides_anchored_undo.rs"]
pub mod slides_anchored_undo;

#[cfg(test)]
#[path = "calendar_standalone_shared.rs"]
pub mod calendar_standalone_shared;

#[cfg(test)]
#[path = "roundtrip.rs"]
pub mod roundtrip;

#[cfg(test)]
#[path = "helpers.rs"]
pub mod helpers;

#[cfg(test)]
#[path = "fuzz.rs"]
pub mod fuzz;

#[cfg(test)]
#[path = "static_checks.rs"]
pub mod static_checks;

#[cfg(test)]
#[path = "recent_fixes.rs"]
pub mod recent_fixes;

