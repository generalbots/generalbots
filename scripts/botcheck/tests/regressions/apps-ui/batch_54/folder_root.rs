//! Converted feature test module (was `ui-tests-batch-54` / `src/bin/ui_tests_batch_54/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Offline Rust ports of eight botui regression tests (batch 54):
//!   * issue_3821_mail_swipe_cancel_offline.js
//!   * issue_3822_slides_mobile_insert_fields_offline.js
//!   * issue_3822_slides_mobile_insert_offline.js
//!   * issue_3823_sheet_mobile_font_offline.js
//!   * issue_3824_docs_mobile_find_offline.js
//!   * issue_3825_sheet_command_entries_offline.js
//!   * issue_3826_mail_attachment_conversation_offline.js
//!   * issue_3827_mail_forward_body_offline.js
//!
//! Each module reimplements the exercised CSS/DOM/VM assertions and fixtures
//! in Rust with std, regex and serde_json; no node or python process is spawned.
//! Live browser geometry (docs find at 390x844/390x390/360x300 and sheet
//! overflow click-through at 320/390/760px) remains UAT-only and is reported
//! as a gap rather than approximated.

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "swipe_model.rs"]
pub mod swipe_model;

#[cfg(test)]
#[path = "attachment_model.rs"]
pub mod attachment_model;

#[cfg(test)]
#[path = "forward_model.rs"]
pub mod forward_model;

#[cfg(test)]
#[path = "swipe_source_delegates_and_captures_identity.rs"]
pub mod swipe_source_delegates_and_captures_identity;

#[cfg(test)]
#[path = "css_layout_contract_is_shipped.rs"]
pub mod css_layout_contract_is_shipped;

#[cfg(test)]
#[path = "css_rules_match_the_one_scroll_owner_contract.rs"]
pub mod css_rules_match_the_one_scroll_owner_contract;

#[cfg(test)]
#[path = "markup_and_css_ship_mobile_typography_contract.rs"]
pub mod markup_and_css_ship_mobile_typography_contract;

#[cfg(test)]
#[path = "find_dialog_css_is_one_bounded_scroll_owner.rs"]
pub mod find_dialog_css_is_one_bounded_scroll_owner;

#[cfg(test)]
#[path = "shipped_sheet_markup_css_and_registry_contract.rs"]
pub mod shipped_sheet_markup_css_and_registry_contract;

#[cfg(test)]
#[path = "source_contract_pins_session_and_conversation.rs"]
pub mod source_contract_pins_session_and_conversation;

#[cfg(test)]
#[path = "source_contract_pins_forward_quote_and_failures.rs"]
pub mod source_contract_pins_forward_quote_and_failures;

