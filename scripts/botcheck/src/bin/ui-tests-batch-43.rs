//! Offline Rust ports of eight botui regression tests (batch 43):
//!   * issue_3740_xrm_mobile_offline.js
//!   * issue_3741_compact_split_offline.js
//!   * issue_3742_snap_chain_offline.js
//!   * issue_3742_snap_layout_test.js
//!   * issue_3743_sheet_sort_scope_offline.js
//!   * issue_3744_slides_print_page_size.js
//!   * issue_3745_project_analysis_contract_offline.js
//!   * issue_3745_project_duration_ui_offline.js
//!
//! Assertions and minimal fixtures are ported to std, regex and serde_json
//! without spawning node or python.

#[cfg(test)]
#[path = "ui_tests_batch_43/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_43/snap_geometry.rs"]
mod snap_geometry;

#[cfg(test)]
#[path = "ui_tests_batch_43/window_model.rs"]
mod window_model;

#[cfg(test)]
#[path = "ui_tests_batch_43/window_clamp.rs"]
mod window_clamp;

#[cfg(test)]
#[path = "ui_tests_batch_43/compact_types.rs"]
mod compact_types;

#[cfg(test)]
#[path = "ui_tests_batch_43/compact_run.rs"]
mod compact_run;

#[cfg(test)]
#[path = "ui_tests_batch_43/sheet_sort_types.rs"]
mod sheet_sort_types;

#[cfg(test)]
#[path = "ui_tests_batch_43/sheet_sort_range.rs"]
mod sheet_sort_range;

#[cfg(test)]
#[path = "ui_tests_batch_43/sheet_sort_cells.rs"]
mod sheet_sort_cells;

#[cfg(test)]
#[path = "ui_tests_batch_43/project_model.rs"]
mod project_model;

#[cfg(test)]
#[path = "ui_tests_batch_43/issue_3740.rs"]
mod issue_3740;

#[cfg(test)]
#[path = "ui_tests_batch_43/issue_3741.rs"]
mod issue_3741;

#[cfg(test)]
#[path = "ui_tests_batch_43/issue_3742_snap_chain.rs"]
mod issue_3742_snap_chain;

#[cfg(test)]
#[path = "ui_tests_batch_43/issue_3742_snap_layout.rs"]
mod issue_3742_snap_layout;

#[cfg(test)]
#[path = "ui_tests_batch_43/issue_3743.rs"]
mod issue_3743;

#[cfg(test)]
#[path = "ui_tests_batch_43/issue_3744.rs"]
mod issue_3744;

#[cfg(test)]
#[path = "ui_tests_batch_43/issue_3745_analysis.rs"]
mod issue_3745_analysis;

#[cfg(test)]
#[path = "ui_tests_batch_43/issue_3745_duration.rs"]
mod issue_3745_duration;

fn main() {
    println!(
        "ui-tests-batch-43 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-43"
    );
}
