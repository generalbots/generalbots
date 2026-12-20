//! Converted feature test module (was `ui-tests-batch-87` / `src/bin/ui_tests_batch_87/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Rust ports for pending BotUI regressions (batch 87).
//!
//! Mapped JavaScript tests/fixtures:
//!   - botui/ui/suite/tests/lib/sheet_sidebar_app.js
//!   - botui/ui/suite/tests/lib/slides_ai_fixture.js
//!   - botui/ui/suite/tests/mail-draft-stub-dom.js
//!   - botui/ui/suite/tests/office_largefile_gate.js
//!   - botui/ui/suite/tests/office_largefile_gate/00_fixtures.js
//!   - botui/ui/suite/tests/office_largefile_gate/00_gate.js
//!   - botui/ui/suite/tests/office_largefile_gate/10_xlsx.js
//!   - botui/ui/suite/tests/office_largefile_gate/20_docx.js

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "sheet_sidebar_app.rs"]
pub mod sheet_sidebar_app;

#[cfg(test)]
#[path = "slides_ai_fixture.rs"]
pub mod slides_ai_fixture;

#[cfg(test)]
#[path = "mail_draft_stub_dom.rs"]
pub mod mail_draft_stub_dom;

#[cfg(test)]
#[path = "office_largefile_gate.rs"]
pub mod office_largefile_gate;

#[cfg(test)]
#[path = "office_largefile_gate_fixtures.rs"]
pub mod office_largefile_gate_fixtures;

#[cfg(test)]
#[path = "office_largefile_gate_00_gate.rs"]
pub mod office_largefile_gate_00_gate;

#[cfg(test)]
#[path = "office_largefile_gate_10_xlsx.rs"]
pub mod office_largefile_gate_10_xlsx;

#[cfg(test)]
#[path = "office_largefile_gate_20_docx.rs"]
pub mod office_largefile_gate_20_docx;

