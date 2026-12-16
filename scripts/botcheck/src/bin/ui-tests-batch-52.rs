//! Offline Rust ports of eight botui regression tests (batch 52):
//!   * issue_3807_sheet_print_scale_offline.js
//!   * issue_3808_sheet_scenarios_save_offline.js
//!   * issue_3808_sheet_structured_geometry_offline.js
//!   * issue_3809_sheet_preview_no_write_offline.js
//!   * issue_3810_slides_insert_media_offline.js
//!   * issue_3810_slides_media_source_switch_offline.js
//!   * issue_3811_docs_table_cell_paragraphs_offline.js
//!   * issue_3813_mail_mobile_toolbar_offline.js
//!
//! Each module reimplements the exercised DOM/VM/CSS/source assertions and
//! fixtures in Rust using std, regex and serde_json, without spawning node or
//! python.

#[cfg(test)]
#[path = "ui_tests_batch_52/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_52/sheet_print_model.rs"]
mod sheet_print_model;

#[cfg(test)]
#[path = "ui_tests_batch_52/issue_3807.rs"]
mod issue_3807;

#[cfg(test)]
#[path = "ui_tests_batch_52/sheet_scenarios_model.rs"]
mod sheet_scenarios_model;

#[cfg(test)]
#[path = "ui_tests_batch_52/issue_3808_scenarios.rs"]
mod issue_3808_scenarios;

#[cfg(test)]
#[path = "ui_tests_batch_52/issue_3808_geometry.rs"]
mod issue_3808_geometry;

#[cfg(test)]
#[path = "ui_tests_batch_52/sheet_structured_model.rs"]
mod sheet_structured_model;

#[cfg(test)]
#[path = "ui_tests_batch_52/sheet_structured_dialogs.rs"]
mod sheet_structured_dialogs;

#[cfg(test)]
#[path = "ui_tests_batch_52/issue_3809.rs"]
mod issue_3809;

#[cfg(test)]
#[path = "ui_tests_batch_52/slides_catalog.rs"]
mod slides_catalog;

#[cfg(test)]
#[path = "ui_tests_batch_52/slides_model.rs"]
mod slides_model;

#[cfg(test)]
#[path = "ui_tests_batch_52/slides_resolve.rs"]
mod slides_resolve;

#[cfg(test)]
#[path = "ui_tests_batch_52/slides_place.rs"]
mod slides_place;

#[cfg(test)]
#[path = "ui_tests_batch_52/issue_3810_insert_media.rs"]
mod issue_3810_insert_media;

#[cfg(test)]
#[path = "ui_tests_batch_52/issue_3810_media_source_switch.rs"]
mod issue_3810_media_source_switch;

#[cfg(test)]
#[path = "ui_tests_batch_52/docs_html.rs"]
mod docs_html;

#[cfg(test)]
#[path = "ui_tests_batch_52/docs_model.rs"]
mod docs_model;

#[cfg(test)]
#[path = "ui_tests_batch_52/issue_3811.rs"]
mod issue_3811;

#[cfg(test)]
#[path = "ui_tests_batch_52/issue_3813.rs"]
mod issue_3813;

fn main() {
    println!(
        "ui-tests-batch-52 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-52"
    );
}
