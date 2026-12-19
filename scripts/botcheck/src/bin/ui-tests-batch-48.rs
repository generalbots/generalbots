//! Offline Rust ports of eight botui regression tests (batch 48):
//!   * issue_3782_palette_keyboard_offline.js
//!   * issue_3783_palette_draft_offline.js
//!   * issue_3784_palette_at_commands_offline.js
//!   * issue_3785_palette_office_open_offline.js
//!   * issue_3786_project_task_fetch_offline.js
//!   * issue_3787_palette_editor_labels_offline.js
//!   * issue_3788_pivot_sheet_binding_offline.js
//!   * issue_3789_pivot_totals_offline.js
//!
//! Each module reimplements the exercised DOM/VM/file assertions and fixtures
//! in Rust using std, regex, serde_json and toml, without spawning node or
//! python.

#[cfg(test)]
#[path = "ui_tests_batch_48/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_48/palette_score.rs"]
mod palette_score;

#[cfg(test)]
#[path = "ui_tests_batch_48/palette_rank.rs"]
mod palette_rank;

#[cfg(test)]
#[path = "ui_tests_batch_48/palette_render.rs"]
mod palette_render;

#[cfg(test)]
#[path = "ui_tests_batch_48/palette_actions.rs"]
mod palette_actions;

#[cfg(test)]
#[path = "ui_tests_batch_48/palette_fixtures.rs"]
mod palette_fixtures;

#[cfg(test)]
#[path = "ui_tests_batch_48/palette_model.rs"]
mod palette_model;

#[cfg(test)]
#[path = "ui_tests_batch_48/issue_3782.rs"]
mod issue_3782;

#[cfg(test)]
#[path = "ui_tests_batch_48/issue_3783.rs"]
mod issue_3783;

#[cfg(test)]
#[path = "ui_tests_batch_48/issue_3784.rs"]
mod issue_3784;

#[cfg(test)]
#[path = "ui_tests_batch_48/issue_3785.rs"]
mod issue_3785;

#[cfg(test)]
#[path = "ui_tests_batch_48/project_fixture.rs"]
mod project_fixture;

#[cfg(test)]
#[path = "ui_tests_batch_48/issue_3786.rs"]
mod issue_3786;

#[cfg(test)]
#[path = "ui_tests_batch_48/editor_fixture.rs"]
mod editor_fixture;

#[cfg(test)]
#[path = "ui_tests_batch_48/issue_3787.rs"]
mod issue_3787;

#[cfg(test)]
#[path = "ui_tests_batch_48/pivot_binding_fixture.rs"]
mod pivot_binding_fixture;

#[cfg(test)]
#[path = "ui_tests_batch_48/issue_3788.rs"]
mod issue_3788;

#[cfg(test)]
#[path = "ui_tests_batch_48/pivot_totals_fixture.rs"]
mod pivot_totals_fixture;

#[cfg(test)]
#[path = "ui_tests_batch_48/issue_3789.rs"]
mod issue_3789;

fn main() {
    println!(
        "ui-tests-batch-48 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-48"
    );
}
