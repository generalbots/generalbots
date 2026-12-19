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
#[path = "ui_tests_batch_38/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_38/html.rs"]
mod html;

#[cfg(test)]
#[path = "ui_tests_batch_38/issue_3705_model.rs"]
mod issue_3705_model;

#[cfg(test)]
#[path = "ui_tests_batch_38/issue_3705_harness.rs"]
mod issue_3705_harness;

#[cfg(test)]
#[path = "ui_tests_batch_38/issue_3705_hub.rs"]
mod issue_3705_hub;

#[cfg(test)]
#[path = "ui_tests_batch_38/issue_3705_client.rs"]
mod issue_3705_client;

#[cfg(test)]
#[path = "ui_tests_batch_38/issue_3705_world.rs"]
mod issue_3705_world;

#[cfg(test)]
#[path = "ui_tests_batch_38/issue_3705_offline.rs"]
mod issue_3705_offline;

#[cfg(test)]
#[path = "ui_tests_batch_38/issue_3706_chat_composer.rs"]
mod issue_3706_chat_composer;

#[cfg(test)]
#[path = "ui_tests_batch_38/issue_3707_chat_options.rs"]
mod issue_3707_chat_options;

#[cfg(test)]
#[path = "ui_tests_batch_38/issue_3708_chat_media_inputs.rs"]
mod issue_3708_chat_media_inputs;

fn main() {
    println!(
        "ui-tests-batch-38 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-38"
    );
}
