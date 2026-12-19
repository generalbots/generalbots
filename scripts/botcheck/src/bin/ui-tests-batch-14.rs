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
#[path = "ui_tests_batch_14/mod.rs"]
mod batch14;

fn main() {
    println!(
        "ui-tests-batch-14 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-14"
    );
}
