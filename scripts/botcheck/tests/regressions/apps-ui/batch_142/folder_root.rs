//! Converted feature test module (was `ui-tests-batch-142` / `src/bin/ui_tests_batch_142/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Rust ports for pending BotUI regressions (batch 142).
//!
//! Mapped JavaScript tests (`scripts/botcheck/pending.txt` lines 1097-1098):
//!   - botui/ui/suite/tests/issue_4230_signup_resume_offline.js
//!   - botui/ui/suite/tests/issue_4232_bot_create_offline.js
//!
//! Those two JavaScript files are not present in this checkout, so these ports
//! assert the shipped #4230/#4232 source contracts directly and mirror the
//! exported pure JS helpers with std/regex/serde_json fixture models. No Node,
//! Python or JavaScript VM is spawned; browser DOM event wiring and the absent
//! JS harness files remain reported gaps.

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "classify_keeps_server_state_authority.rs"]
pub mod classify_keeps_server_state_authority;

#[cfg(test)]
#[path = "resend_and_poll_budget_rules.rs"]
pub mod resend_and_poll_budget_rules;

#[cfg(test)]
#[path = "bot_create_normalizes_names_and_contracts.rs"]
pub mod bot_create_normalizes_names_and_contracts;

#[cfg(test)]
#[path = "server_naming_placement_quota_and_errors.rs"]
pub mod server_naming_placement_quota_and_errors;

#[cfg(test)]
#[path = "html_fragments_routes_css_and_locales.rs"]
pub mod html_fragments_routes_css_and_locales;

