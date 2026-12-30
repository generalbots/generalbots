//! Converted feature test module (was `ui-tests-batch-53` / `src/bin/ui_tests_batch_53/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Offline Rust ports of eight botui regression tests (batch 53):
//!   * issue_3815_mail_double_send_offline.js
//!   * issue_3816_mail_new_after_send_offline.js
//!   * issue_3817_mail_cc_bcc_restore_offline.js
//!   * issue_3818_mail_suggest_world.js (fixture)
//!   * issue_3818_mail_suggestion_hit_offline.js
//!   * issue_3819_mail_move_fixture.js (fixture)
//!   * issue_3819_mail_move_recipient_offline.js
//!   * issue_3820_mail_short_compose_offline.js
//!
//! Each module reimplements the exercised DOM/fixture assertions and shipped
//! source contracts in Rust using std, regex and serde_json, without spawning
//! node or python.

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "source_guards_one_send_per_compose_instance.rs"]
pub mod source_guards_one_send_per_compose_instance;

#[cfg(test)]
#[path = "source_resets_model_before_close_and_clears.rs"]
pub mod source_resets_model_before_close_and_clears;

#[cfg(test)]
#[path = "source_reveals_the_cc_bcc_row_whenever_a_field_holds.rs"]
pub mod source_reveals_the_cc_bcc_row_whenever_a_field_holds;

#[cfg(test)]
#[path = "mail_suggest_world.rs"]
pub mod mail_suggest_world;

#[cfg(test)]
#[path = "shipped_css_and_module_keep_suggestions_in_the.rs"]
pub mod shipped_css_and_module_keep_suggestions_in_the;

#[cfg(test)]
#[path = "dialog_stacking_fixture.rs"]
pub mod dialog_stacking_fixture;

#[cfg(test)]
#[path = "source_contract_has_dialog_owner_stacking_44px_and.rs"]
pub mod source_contract_has_dialog_owner_stacking_44px_and;

#[cfg(test)]
#[path = "short_viewport_css_keeps_one_scroll_owner_from_the.rs"]
pub mod short_viewport_css_keeps_one_scroll_owner_from_the;

