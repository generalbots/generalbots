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
#[path = "ui_tests_batch_87/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_87/sheet_sidebar_app.rs"]
mod sheet_sidebar_app;

#[cfg(test)]
#[path = "ui_tests_batch_87/slides_ai_fixture.rs"]
mod slides_ai_fixture;

#[cfg(test)]
#[path = "ui_tests_batch_87/mail_draft_stub_dom.rs"]
mod mail_draft_stub_dom;

#[cfg(test)]
#[path = "ui_tests_batch_87/office_largefile_gate.rs"]
mod office_largefile_gate;

#[cfg(test)]
#[path = "ui_tests_batch_87/office_largefile_gate_fixtures.rs"]
mod office_largefile_gate_fixtures;

#[cfg(test)]
#[path = "ui_tests_batch_87/office_largefile_gate_00_gate.rs"]
mod office_largefile_gate_00_gate;

#[cfg(test)]
#[path = "ui_tests_batch_87/office_largefile_gate_10_xlsx.rs"]
mod office_largefile_gate_10_xlsx;

#[cfg(test)]
#[path = "ui_tests_batch_87/office_largefile_gate_20_docx.rs"]
mod office_largefile_gate_20_docx;

fn main() {
    println!(
        "ui-tests-batch-87 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-87"
    );
}
