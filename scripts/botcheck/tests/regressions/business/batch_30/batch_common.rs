//! Converted feature test module (was `ui-tests-batch-30` / `src/bin/ui_tests_batch_30/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Rust ports of the UI offline suites assigned as batch 30.
//!
//! The assertions and fixtures from the JavaScript tests are reimplemented in
//! Rust with small DOM/model harnesses; the shipped frontend files are read as
//! inputs so the contract remains tied to the repository sources.

#[cfg(test)]
#[path = "common.rs"]
pub mod common;
#[cfg(test)]
#[path = "camera_and_timeline_contract.rs"]
pub mod camera_and_timeline_contract;
#[cfg(test)]
#[path = "jukebox_contract.rs"]
pub mod jukebox_contract;
#[cfg(test)]
#[path = "vision_evidence.rs"]
pub mod vision_evidence;
#[cfg(test)]
#[path = "plugin_workflow_contract.rs"]
pub mod plugin_workflow_contract;
#[cfg(test)]
#[path = "pos_sources.rs"]
pub mod pos_sources;
#[cfg(test)]
#[path = "retail_ticket_contract.rs"]
pub mod retail_ticket_contract;
#[cfg(test)]
#[path = "retail_sample_boot.rs"]
pub mod retail_sample_boot;
#[cfg(test)]
#[path = "timeclock_sample_boot.rs"]
pub mod timeclock_sample_boot;
#[cfg(test)]
#[path = "products_sample_boot.rs"]
pub mod products_sample_boot;
#[cfg(test)]
#[path = "handoff_contract.rs"]
pub mod handoff_contract;
#[cfg(test)]
#[path = "kyc_model_contract.rs"]
pub mod kyc_model_contract;
#[cfg(test)]
#[path = "pos_handoff_sources_and_locales.rs"]
pub mod pos_handoff_sources_and_locales;
#[cfg(test)]
#[path = "pos_handoff_model.rs"]
pub mod pos_handoff_model;

