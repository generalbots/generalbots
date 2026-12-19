//! Converted feature test module (was `ui-tests-batch-37` / `src/bin/ui_tests_batch_37/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Offline Rust ports of eight botui regression tests (batch 37):
//!   * issue_3686_social_receipt_offline.js
//!   * issue_3693_analytics_htmx_offline.js
//!   * issue_3694_vdi_surface_offline.js
//!   * issue_3698_project_mpp_guard_offline.js
//!   * issue_3699_project_mpp_reader_offline.js
//!   * issue_3701_sheet_xlsx_first_viewport_offline.js
//!   * issue_3702_sheet_virtual_grid_cache_offline.js
//!   * issue_3704_sheet_incremental_recalc_offline.js
//!
//! Each module reimplements the exercised DOM/VM/file assertions and fixtures
//! in Rust using std, regex and serde_json, without spawning node or python.

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "cell_cache.rs"]
pub mod cell_cache;

#[cfg(test)]
#[path = "sheet_geometry.rs"]
pub mod sheet_geometry;

#[cfg(test)]
#[path = "sheet_preview.rs"]
pub mod sheet_preview;

#[cfg(test)]
#[path = "sheet_window_cache.rs"]
pub mod sheet_window_cache;

#[cfg(test)]
#[path = "sheet_grid_fixture.rs"]
pub mod sheet_grid_fixture;

#[cfg(test)]
#[path = "sheet_virtual_grid.rs"]
pub mod sheet_virtual_grid;

#[cfg(test)]
#[path = "xlsx_fixture.rs"]
pub mod xlsx_fixture;

#[cfg(test)]
#[path = "project_import.rs"]
pub mod project_import;

#[cfg(test)]
#[path = "dep_model.rs"]
pub mod dep_model;

#[cfg(test)]
#[path = "dep_model_recalc.rs"]
pub mod dep_model_recalc;

#[cfg(test)]
#[path = "issue_3686_social.rs"]
pub mod issue_3686_social;

#[cfg(test)]
#[path = "issue_3693_analytics.rs"]
pub mod issue_3693_analytics;

#[cfg(test)]
#[path = "issue_3694_vdi.rs"]
pub mod issue_3694_vdi;

#[cfg(test)]
#[path = "issue_3698_project_guard.rs"]
pub mod issue_3698_project_guard;

#[cfg(test)]
#[path = "issue_3699_project_reader.rs"]
pub mod issue_3699_project_reader;

#[cfg(test)]
#[path = "issue_3701_sheet_xlsx.rs"]
pub mod issue_3701_sheet_xlsx;

#[cfg(test)]
#[path = "issue_3702_sheet_cache.rs"]
pub mod issue_3702_sheet_cache;

#[cfg(test)]
#[path = "issue_3704_sheet_recalc.rs"]
pub mod issue_3704_sheet_recalc;

