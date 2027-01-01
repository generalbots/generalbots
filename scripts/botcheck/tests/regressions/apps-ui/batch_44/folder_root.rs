//! Converted feature test module (was `ui-tests-batch-44` / `src/bin/ui_tests_batch_44/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Offline Rust ports of eight botui regression tests (batch 44):
//!   * issue_3745_project_gantt_schedule_offline.js
//!   * issue_3746_mail_folder_delegation_offline.js
//!   * issue_3746_mail_search_offline.js
//!   * issue_3747_explorer_mobile_offline.js
//!   * issue_3748_office_mobile_editing_offline.js
//!   * issue_3749_project_mobile_geometry.js
//!   * issue_3749_project_mobile_offline.js
//!   * issue_3750_compact_forms_offline.js
//!
//! Each module reimplements the exercised DOM/VM/CSS/file assertions and
//! fixtures in Rust using std, regex, serde_json and toml, without spawning
//! node or python.

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "calendar_schedule.rs"]
pub mod calendar_schedule;

#[cfg(test)]
#[path = "task_start_day.rs"]
pub mod task_start_day;

#[cfg(test)]
#[path = "calendar_civil_day_round_trip_weekend_and_holidays.rs"]
pub mod calendar_civil_day_round_trip_weekend_and_holidays;

#[cfg(test)]
#[path = "mail_folder.rs"]
pub mod mail_folder;

#[cfg(test)]
#[path = "mail_search_model.rs"]
pub mod mail_search_model;

#[cfg(test)]
#[path = "mail_search.rs"]
pub mod mail_search;

#[cfg(test)]
#[path = "narrow_strip_tabs_and_sidebar_rail_contract.rs"]
pub mod narrow_strip_tabs_and_sidebar_rail_contract;

#[cfg(test)]
#[path = "office_markup_exposes_single_popover_triggers_and.rs"]
pub mod office_markup_exposes_single_popover_triggers_and;

#[cfg(test)]
#[path = "offline_companion_and_shipped_mobile_hooks_remain.rs"]
pub mod offline_companion_and_shipped_mobile_hooks_remain;

#[cfg(test)]
#[path = "sync_drawer_accessibility.rs"]
pub mod sync_drawer_accessibility;

#[cfg(test)]
#[path = "narrow_css_pins_44px_targets_drawer_sheet_menu_and.rs"]
pub mod narrow_css_pins_44px_targets_drawer_sheet_menu_and;

#[cfg(test)]
#[path = "markup_exposes_touch_controls_and_unique_ids.rs"]
pub mod markup_exposes_touch_controls_and_unique_ids;

#[cfg(test)]
#[path = "compact_forms_app_layout_and_footers_keep_one_scroll.rs"]
pub mod compact_forms_app_layout_and_footers_keep_one_scroll;

#[cfg(test)]
#[path = "short_phone_contract_tightens_chrome_and_bounds.rs"]
pub mod short_phone_contract_tightens_chrome_and_bounds;

#[cfg(test)]
#[path = "empty_approvals_short_window_keeps_long_pt_br_title.rs"]
pub mod empty_approvals_short_window_keeps_long_pt_br_title;

