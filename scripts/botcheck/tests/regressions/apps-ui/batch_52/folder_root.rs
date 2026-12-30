//! Converted feature test module (was `ui-tests-batch-52` / `src/bin/ui_tests_batch_52/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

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
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "sheet_print_model.rs"]
pub mod sheet_print_model;

#[cfg(test)]
#[path = "prints_form_catalog_actions_and_defaults.rs"]
pub mod prints_form_catalog_actions_and_defaults;

#[cfg(test)]
#[path = "sheet_scenarios_model.rs"]
pub mod sheet_scenarios_model;

#[cfg(test)]
#[path = "scenarios_save_validation_round_trip_and_storage.rs"]
pub mod scenarios_save_validation_round_trip_and_storage;

#[cfg(test)]
#[path = "structured_dialog_geometry_fills_sheet_body_above.rs"]
pub mod structured_dialog_geometry_fills_sheet_body_above;

#[cfg(test)]
#[path = "sheet_structured_model.rs"]
pub mod sheet_structured_model;

#[cfg(test)]
#[path = "sheet_structured_dialogs.rs"]
pub mod sheet_structured_dialogs;

#[cfg(test)]
#[path = "structured_preview_is_local_until_acknowledged_apply.rs"]
pub mod structured_preview_is_local_until_acknowledged_apply;

#[cfg(test)]
#[path = "slides_catalog.rs"]
pub mod slides_catalog;

#[cfg(test)]
#[path = "slides_model.rs"]
pub mod slides_model;

#[cfg(test)]
#[path = "slides_resolve.rs"]
pub mod slides_resolve;

#[cfg(test)]
#[path = "slides_place.rs"]
pub mod slides_place;

#[cfg(test)]
#[path = "insert_media.rs"]
pub mod insert_media;

#[cfg(test)]
#[path = "media_source_switch.rs"]
pub mod media_source_switch;

#[cfg(test)]
#[path = "docs_html.rs"]
pub mod docs_html;

#[cfg(test)]
#[path = "docs_model.rs"]
pub mod docs_model;

#[cfg(test)]
#[path = "docs_table_cell_paragraphs_survive_render_virtualize.rs"]
pub mod docs_table_cell_paragraphs_survive_render_virtualize;

#[cfg(test)]
#[path = "mail_mobile_toolbar_keeps_attach_formatting_and_send.rs"]
pub mod mail_mobile_toolbar_keeps_attach_formatting_and_send;

