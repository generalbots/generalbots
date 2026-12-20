//! Converted feature test module (was `ui-tests-batch-26` / `src/bin/ui_tests_batch_26/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Rust port of the offline UI regression batch 26 (pending lines 201-208):
//! issue_3464_social_schedule_offline, issue_3466_offline, issue_3470_offline,
//! issue_3471_offline, issue_3472_offline, issue_3473_offline,
//! issue_3474_offline and issue_3475_offline.
//!
//! These tests use only std, regex and serde_json. They read the committed
//! sources and reimplement the small DOM/VM/file behaviours in Rust instead of
//! spawning node or python.

#[cfg(test)]
#[path = "mod.rs"]
mod folder_impl_src;
