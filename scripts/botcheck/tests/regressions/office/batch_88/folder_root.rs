//! Converted feature test module (was `ui-tests-batch-88` / `src/bin/ui_tests_batch_88/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Rust ports for pending BotUI suites (batch 88).
//!
//! Mapped JavaScript files (scripts/botcheck/pending.txt lines 665-672):
//!   - botui/ui/suite/tests/office_largefile_gate/30_pptx.js
//!   - botui/ui/suite/tests/preview-window-fixture.js
//!   - botui/ui/suite/tests/settings-panel-stub-dom.js
//!   - botui/ui/suite/tests/shared_ui_harness.js
//!   - botui/ui/suite/tests/sheet_dep_model_3704.js
//!   - botui/ui/suite/tests/suite_ux_contract_test.js
//!   - botui/ui/suite/tests/support/slides_open_fixture.js
//!   - botui/ui/suite/tests/webtest-agent-runtime-parity.js

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "pptx_largefile.rs"]
pub mod pptx_largefile;

#[cfg(test)]
#[path = "preview_window_fixture.rs"]
pub mod preview_window_fixture;

#[cfg(test)]
#[path = "settings_panel_stub_dom.rs"]
pub mod settings_panel_stub_dom;

#[cfg(test)]
#[path = "shared_ui_harness.rs"]
pub mod shared_ui_harness;

#[cfg(test)]
#[path = "sheet_dep_model.rs"]
pub mod sheet_dep_model;

#[cfg(test)]
#[path = "sheet_dep_graph.rs"]
pub mod sheet_dep_graph;

#[cfg(test)]
#[path = "suite_ux_contract.rs"]
pub mod suite_ux_contract;

#[cfg(test)]
#[path = "suite_ux_review_draft.rs"]
pub mod suite_ux_review_draft;

#[cfg(test)]
#[path = "slides_open_fixture.rs"]
pub mod slides_open_fixture;

#[cfg(test)]
#[path = "agent_runtime_parity.rs"]
pub mod agent_runtime_parity;

