//! Converted feature test module (was `ui-tests-batch-24` / `src/bin/ui_tests_batch_24/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Rust port of the offline UI regression batch 24 (pending lines 185-192):
//! rows_primary_actions_contract, standalone_templates_launcher_is_retired_into, registry_keeps_minutes_internal_and_migrates_pins_to, server_declares_every_contextual_preview_deep_link, module_keys_tags_contract, every_plugin_call_records_bot_function_and_outcome,
//! monitoring_live_telemetry_is_honest_offline_contract and launcher_disabled_app_preferences_are_scoped_to.
//!
//! These tests use only std, regex and serde_json. They read the committed
//! sources and reimplement the small DOM/VM/file behaviours in Rust rather
//! than spawning node or python.

#[cfg(test)]
#[path = "common.rs"]
pub mod common;

#[cfg(test)]
#[path = "rows_task_sim.rs"]
pub mod rows_task_sim;

#[cfg(test)]
#[path = "rows_primary_actions_contract.rs"]
pub mod rows_primary_actions_contract;

#[cfg(test)]
#[path = "standalone_templates_launcher_is_retired_into.rs"]
pub mod standalone_templates_launcher_is_retired_into;

#[cfg(test)]
#[path = "registry_keeps_minutes_internal_and_migrates_pins_to.rs"]
pub mod registry_keeps_minutes_internal_and_migrates_pins_to;

#[cfg(test)]
#[path = "server_declares_every_contextual_preview_deep_link.rs"]
pub mod server_declares_every_contextual_preview_deep_link;

#[cfg(test)]
#[path = "module_keys_sim.rs"]
pub mod module_keys_sim;

#[cfg(test)]
#[path = "module_keys_tags_contract.rs"]
pub mod module_keys_tags_contract;

#[cfg(test)]
#[path = "refusal_carries_real_http_status_and_keeps_same.rs"]
pub mod refusal_carries_real_http_status_and_keeps_same;

#[cfg(test)]
#[path = "every_plugin_call_records_bot_function_and_outcome.rs"]
pub mod every_plugin_call_records_bot_function_and_outcome;

#[cfg(test)]
#[path = "monitoring_live_telemetry_is_honest_offline_contract.rs"]
pub mod monitoring_live_telemetry_is_honest_offline_contract;

#[cfg(test)]
#[path = "launcher_disabled_app_preferences_are_scoped_to.rs"]
pub mod launcher_disabled_app_preferences_are_scoped_to;

