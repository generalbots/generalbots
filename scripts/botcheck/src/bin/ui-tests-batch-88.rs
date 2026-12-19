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
#[path = "ui_tests_batch_88/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_88/pptx_largefile.rs"]
mod pptx_largefile;

#[cfg(test)]
#[path = "ui_tests_batch_88/preview_window_fixture.rs"]
mod preview_window_fixture;

#[cfg(test)]
#[path = "ui_tests_batch_88/settings_panel_stub_dom.rs"]
mod settings_panel_stub_dom;

#[cfg(test)]
#[path = "ui_tests_batch_88/shared_ui_harness.rs"]
mod shared_ui_harness;

#[cfg(test)]
#[path = "ui_tests_batch_88/sheet_dep_model.rs"]
mod sheet_dep_model;

#[cfg(test)]
#[path = "ui_tests_batch_88/sheet_dep_graph.rs"]
mod sheet_dep_graph;

#[cfg(test)]
#[path = "ui_tests_batch_88/suite_ux_contract.rs"]
mod suite_ux_contract;

#[cfg(test)]
#[path = "ui_tests_batch_88/suite_ux_review_draft.rs"]
mod suite_ux_review_draft;

#[cfg(test)]
#[path = "ui_tests_batch_88/slides_open_fixture.rs"]
mod slides_open_fixture;

#[cfg(test)]
#[path = "ui_tests_batch_88/agent_runtime_parity.rs"]
mod agent_runtime_parity;

fn main() {
    println!(
        "ui-tests-batch-88 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-88"
    );
}
