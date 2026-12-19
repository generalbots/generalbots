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
#[path = "ui_tests_batch_37/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_37/cell_cache.rs"]
mod cell_cache;

#[cfg(test)]
#[path = "ui_tests_batch_37/sheet_geometry.rs"]
mod sheet_geometry;

#[cfg(test)]
#[path = "ui_tests_batch_37/sheet_preview.rs"]
mod sheet_preview;

#[cfg(test)]
#[path = "ui_tests_batch_37/sheet_window_cache.rs"]
mod sheet_window_cache;

#[cfg(test)]
#[path = "ui_tests_batch_37/sheet_grid_fixture.rs"]
mod sheet_grid_fixture;

#[cfg(test)]
#[path = "ui_tests_batch_37/sheet_virtual_grid.rs"]
mod sheet_virtual_grid;

#[cfg(test)]
#[path = "ui_tests_batch_37/xlsx_fixture.rs"]
mod xlsx_fixture;

#[cfg(test)]
#[path = "ui_tests_batch_37/project_import.rs"]
mod project_import;

#[cfg(test)]
#[path = "ui_tests_batch_37/dep_model.rs"]
mod dep_model;

#[cfg(test)]
#[path = "ui_tests_batch_37/dep_model_recalc.rs"]
mod dep_model_recalc;

#[cfg(test)]
#[path = "ui_tests_batch_37/issue_3686_social.rs"]
mod issue_3686_social;

#[cfg(test)]
#[path = "ui_tests_batch_37/issue_3693_analytics.rs"]
mod issue_3693_analytics;

#[cfg(test)]
#[path = "ui_tests_batch_37/issue_3694_vdi.rs"]
mod issue_3694_vdi;

#[cfg(test)]
#[path = "ui_tests_batch_37/issue_3698_project_guard.rs"]
mod issue_3698_project_guard;

#[cfg(test)]
#[path = "ui_tests_batch_37/issue_3699_project_reader.rs"]
mod issue_3699_project_reader;

#[cfg(test)]
#[path = "ui_tests_batch_37/issue_3701_sheet_xlsx.rs"]
mod issue_3701_sheet_xlsx;

#[cfg(test)]
#[path = "ui_tests_batch_37/issue_3702_sheet_cache.rs"]
mod issue_3702_sheet_cache;

#[cfg(test)]
#[path = "ui_tests_batch_37/issue_3704_sheet_recalc.rs"]
mod issue_3704_sheet_recalc;

fn main() {
    println!(
        "ui-tests-batch-37 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-37"
    );
}
