//! Converted feature test module (was `ui-tests-batch-38` / `src/bin/ui_tests_batch_38/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Offline Rust ports of eight botui regression tests (batch 38):
//!   * issue_3705_five_editor_client.js
//!   * issue_3705_five_editor_harness.js
//!   * issue_3705_five_editor_hub.js
//!   * issue_3705_five_editor_model.js
//!   * issue_3705_sheet_five_editors_offline.js
//!   * issue_3706_chat_composer_offline.js
//!   * issue_3707_chat_options_offline.js
//!   * issue_3708_chat_media_inputs_offline.js
//!
//! Each module reimplements the exercised model/DOM/CSS assertions and
//! fixtures in Rust using std, regex, serde_json and toml, without spawning
//! node or python.

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "html.rs"]
pub mod html;

#[cfg(test)]
#[path = "five_editor_model.rs"]
pub mod five_editor_model;

#[cfg(test)]
#[path = "five_editor_harness.rs"]
pub mod five_editor_harness;

#[cfg(test)]
#[path = "five_editor_hub.rs"]
pub mod five_editor_hub;

#[cfg(test)]
#[path = "five_editor_client.rs"]
pub mod five_editor_client;

#[cfg(test)]
#[path = "five_editor_world.rs"]
pub mod five_editor_world;

#[cfg(test)]
#[path = "five_editor_offline.rs"]
pub mod five_editor_offline;

#[cfg(test)]
#[path = "chat_composer.rs"]
pub mod chat_composer;

#[cfg(test)]
#[path = "chat_options.rs"]
pub mod chat_options;

#[cfg(test)]
#[path = "chat_media_inputs.rs"]
pub mod chat_media_inputs;

