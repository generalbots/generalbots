//! Converted feature test module (was `ui-tests-batch-46` / `src/bin/ui_tests_batch_46/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Offline Rust ports of eight botui regression tests (batch 46):
//!   * botui/ui/suite/tests/issue_3763_mail_draft_truth_offline.js
//!   * botui/ui/suite/tests/issue_3764_sheet_late_open_offline.js
//!   * botui/ui/suite/tests/issue_3765_mail_load_more_fail_offline.js
//!   * botui/ui/suite/tests/issue_3766_drive_search_race_offline.js
//!   * botui/ui/suite/tests/issue_3767_sheet_sort_mixed_offline.js
//!   * botui/ui/suite/tests/issue_3768_project_list_busy_offline.js
//!   * botui/ui/suite/tests/issue_3769_docs_draft_title_offline.js
//!   * botui/ui/suite/tests/issue_3770_drive_upload_target_offline.js
//!
//! Each module pins the shipped source contract with regex/text checks and
//! reimplements the exercised DOM/VM/file assertions with minimal Rust models
//! using std, regex and serde_json. No node or python process is spawned.

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "source_keeps_truthful_local_draft_status_and_durable.rs"]
pub mod source_keeps_truthful_local_draft_status_and_durable;

#[cfg(test)]
#[path = "source_tokens_guard_success_failure_and_retry.rs"]
pub mod source_tokens_guard_success_failure_and_retry;

#[cfg(test)]
#[path = "has_criteria.rs"]
pub mod has_criteria;

#[cfg(test)]
#[path = "source_keeps_rows_footer_and_retry_contract.rs"]
pub mod source_keeps_rows_footer_and_retry_contract;

#[cfg(test)]
#[path = "drive_listing_key.rs"]
pub mod drive_listing_key;

#[cfg(test)]
#[path = "source_guard_orders_and_invalidation_checks.rs"]
pub mod source_guard_orders_and_invalidation_checks;

#[cfg(test)]
#[path = "source_rust_and_js_share_documented_total_order.rs"]
pub mod source_rust_and_js_share_documented_total_order;

#[cfg(test)]
#[path = "projects_roles_model.rs"]
pub mod projects_roles_model;

#[cfg(test)]
#[path = "shipped_markup_has_exactly_one_live_region_for_the.rs"]
pub mod shipped_markup_has_exactly_one_live_region_for_the;

#[cfg(test)]
#[path = "shared_draft_model.rs"]
pub mod shared_draft_model;

#[cfg(test)]
#[path = "check_doc_draft_on_load.rs"]
pub mod check_doc_draft_on_load;

#[cfg(test)]
#[path = "source_keeps_title_with_scoped_draft_and_truthful.rs"]
pub mod source_keeps_title_with_scoped_draft_and_truthful;

#[cfg(test)]
#[path = "source_binds_each_wave_to_its_starting_folder.rs"]
pub mod source_binds_each_wave_to_its_starting_folder;

