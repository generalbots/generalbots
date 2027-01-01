//! Converted feature test module (was `ui-tests-batch-33` / `src/bin/ui_tests_batch_33/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Rust port of botcheck pending UI tests batch 33.
//!
//! Mapped JS files:
//!   * botui/ui/suite/tests/issue_3551_offline.js  -> tiles_are_accessible_controls_that_open_history.rs
//!   * botui/ui/suite/tests/issue_3552_offline.js  -> style_matrix_resolves_every_selected_app_sheet.rs
//!   * botui/ui/suite/tests/issue_3553_offline.js  -> guard_passes_on_campaign_tree_and_catches_inserted.rs
//!   * botui/ui/suite/tests/issue_3554_offline.js  -> lists_never_substitute_sample_contacts_when_server.rs
//!   * botui/ui/suite/tests/issue_3555_offline.js  -> window_manager_catalog.rs
//!   * botui/ui/suite/tests/issue_3598_offline.js  -> shared_money_contract_keeps_amount_locale_and.rs
//!   * botui/ui/suite/tests/issue_3612_offline.js  -> review_queue_keeps_three_audiences_materially.rs
//!   * botui/ui/suite/tests/issue_3614_offline.js  -> campaign_impact_card.rs + campaign_editor_flows.rs
//!
//! The JavaScript VM/DOM fixtures are reimplemented as small Rust models with
//! the same inputs and assertions; source checks still pin the shipped modules.
//! Gaps: no JavaScript engine is executed, so runtime-only regressions inside
//! the shipped JS that are not mirrored by a model assertion require the
//! legacy node runner or a future QuickJS backend.

#[cfg(test)]
#[path = "common.rs"]
pub mod common;
#[cfg(test)]
#[path = "tiles_are_accessible_controls_that_open_history.rs"]
pub mod tiles_are_accessible_controls_that_open_history;
#[cfg(test)]
#[path = "style_matrix_resolves_every_selected_app_sheet.rs"]
pub mod style_matrix_resolves_every_selected_app_sheet;
#[cfg(test)]
#[path = "guard_passes_on_campaign_tree_and_catches_inserted.rs"]
pub mod guard_passes_on_campaign_tree_and_catches_inserted;
#[cfg(test)]
#[path = "lists_never_substitute_sample_contacts_when_server.rs"]
pub mod lists_never_substitute_sample_contacts_when_server;
#[cfg(test)]
#[path = "retail_metrics_stay_unavailable_until_load_then.rs"]
pub mod retail_metrics_stay_unavailable_until_load_then;
#[cfg(test)]
#[path = "banking_formats_missing_money_as_unavailable_and.rs"]
pub mod banking_formats_missing_money_as_unavailable_and;
#[cfg(test)]
#[path = "window_manager_catalog.rs"]
pub mod window_manager_catalog;
#[cfg(test)]
#[path = "shared_money_contract_keeps_amount_locale_and.rs"]
pub mod shared_money_contract_keeps_amount_locale_and;
#[cfg(test)]
#[path = "review_queue_keeps_three_audiences_materially.rs"]
pub mod review_queue_keeps_three_audiences_materially;
#[cfg(test)]
#[path = "campaign_impact_card.rs"]
pub mod campaign_impact_card;
#[cfg(test)]
#[path = "campaign_editor_flows.rs"]
pub mod campaign_editor_flows;

