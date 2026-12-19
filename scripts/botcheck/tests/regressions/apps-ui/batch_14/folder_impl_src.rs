//! Converted feature test module (was `ui-tests-batch-14` / `src/bin/ui_tests_batch_14/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Rust port of the offline tests in botui/tests listed as pending #105–#112:
//!
//!   * timer_notify.test.js
//!   * ui_orchestrator_mail_guard.test.js
//!   * usage_stats.test.js
//!   * vault_triage.test.js
//!   * vibe_standalone_sanitizer.test.js
//!   * web_search_toggle.test.js
//!   * window_fullscreen.test.js
//!   * wizard_i18n.test.js
//!
//! Each JS VM/DOM fixture is reimplemented in Rust so the checks run with
//! std + regex + serde_json only, without spawning node or python.

#[cfg(test)]
mod common;
#[cfg(test)]
mod fullscreen;
#[cfg(test)]
mod mail_guard;
#[cfg(test)]
mod timer_notify;
#[cfg(test)]
mod usage_stats;
#[cfg(test)]
mod vault_triage;
#[cfg(test)]
mod vibe_sanitizer;
#[cfg(test)]
mod web_search;
#[cfg(test)]
mod wizard_i18n;
