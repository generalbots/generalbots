//! Converted feature test module (was `ui-tests-batch-43` / `src/bin/ui_tests_batch_43/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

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
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "snap_geometry.rs"]
pub mod snap_geometry;

#[cfg(test)]
#[path = "window_model.rs"]
pub mod window_model;

#[cfg(test)]
#[path = "window_clamp.rs"]
pub mod window_clamp;

#[cfg(test)]
#[path = "compact_types.rs"]
pub mod compact_types;

#[cfg(test)]
#[path = "compact_run.rs"]
pub mod compact_run;

#[cfg(test)]
#[path = "sheet_sort_types.rs"]
pub mod sheet_sort_types;

#[cfg(test)]
#[path = "sheet_sort_range.rs"]
pub mod sheet_sort_range;

#[cfg(test)]
#[path = "sheet_sort_cells.rs"]
pub mod sheet_sort_cells;

#[cfg(test)]
#[path = "project_model.rs"]
pub mod project_model;

#[cfg(test)]
#[path = "mobile_sheet_layout_uses_single_scroll_owner_and.rs"]
pub mod mobile_sheet_layout_uses_single_scroll_owner_and;

#[cfg(test)]
#[path = "phone_starts_single_app_with_switcher_and_widening.rs"]
pub mod phone_starts_single_app_with_switcher_and_widening;

#[cfg(test)]
#[path = "snap_chain.rs"]
pub mod snap_chain;

#[cfg(test)]
#[path = "snap_layout.rs"]
pub mod snap_layout;

#[cfg(test)]
#[path = "active_cell_and_partial_selection_default_to_filter.rs"]
pub mod active_cell_and_partial_selection_default_to_filter;

#[cfg(test)]
#[path = "portrait_slide_is_one_portrait_page.rs"]
pub mod portrait_slide_is_one_portrait_page;

#[cfg(test)]
#[path = "analysis.rs"]
pub mod analysis;

#[cfg(test)]
#[path = "duration.rs"]
pub mod duration;

