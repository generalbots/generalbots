//! Converted feature test module (was `ui-tests-batch-63` / `src/bin/ui_tests_batch_63/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Offline Rust ports of eight botui regression tests (batch 63):
//!   * issue_3884_slides_fullscreen_dialogs_offline.js
//!   * issue_3886_clock_timer_validation_offline.js
//!   * issue_3887_mail_smart_reply_context_offline.js
//!   * issue_3888_mail_autoreply_save_offline.js
//!   * issue_3889_mail_autoreply_validation_offline.js
//!   * issue_3891_mail_rule_condition_offline.js
//!   * issue_3892_mail_rules_empty_error_offline.js
//!   * issue_3893_sheet_replace_all_owner_offline.js
//!
//! Each module ports the static guards and VM/DOM behavior into Rust state
//! machines using only std, regex and serde_json. No Node or Python is run.

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "autoresponder.rs"]
pub mod autoresponder;

#[cfg(test)]
#[path = "slides_fullscreen_static_contract.rs"]
pub mod slides_fullscreen_static_contract;

#[cfg(test)]
#[path = "clock_timer_static_contract.rs"]
pub mod clock_timer_static_contract;

#[cfg(test)]
#[path = "mail_smart_reply.rs"]
pub mod mail_smart_reply;

#[cfg(test)]
#[path = "smart_reply_static_contract.rs"]
pub mod smart_reply_static_contract;

#[cfg(test)]
#[path = "autoresponder_save_static_contract.rs"]
pub mod autoresponder_save_static_contract;

#[cfg(test)]
#[path = "autoresponder_validation_static_contract.rs"]
pub mod autoresponder_validation_static_contract;

#[cfg(test)]
#[path = "rule_form_static_contract.rs"]
pub mod rule_form_static_contract;

#[cfg(test)]
#[path = "mail_rules_empty_and_error_runtime_states.rs"]
pub mod mail_rules_empty_and_error_runtime_states;

#[cfg(test)]
#[path = "replace_all_owner_static_contract.rs"]
pub mod replace_all_owner_static_contract;

