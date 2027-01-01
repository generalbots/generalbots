//! Converted feature test module (was `ui-tests-batch-65` / `src/bin/ui_tests_batch_65/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Offline Rust ports of eight botui regression tests (batch 65):
//!   * issue_3903_project_mobile_artifact_offline.js
//!   * issue_3912_3913_3914_vibe_db_offline.js
//!   * issue_3915_vibe_deploy_snapshot_offline.js
//!   * issue_3916_vibe_deploy_run_destination_offline.js
//!   * issue_3918_vibe_new_project_framework_offline.js
//!   * issue_3922_vibe_source_control_mobile_offline.js
//!   * issue_3925_vibe_review_ask_context_offline.js
//!   * issue_3927_import_starter_offline.js
//!
//! Each module ports the JavaScript assertions with std, regex and serde_json,
//! using static source checks and Rust state machines instead of spawning node.

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "vibe_db_model.rs"]
pub mod vibe_db_model;

#[cfg(test)]
#[path = "vibe_db_resolve.rs"]
pub mod vibe_db_resolve;

#[cfg(test)]
#[path = "vibe_db_csv.rs"]
pub mod vibe_db_csv;

#[cfg(test)]
#[path = "vibe_new_project_model.rs"]
pub mod vibe_new_project_model;

#[cfg(test)]
#[path = "vibe_deploy_model.rs"]
pub mod vibe_deploy_model;

#[cfg(test)]
#[path = "vibe_deploy_resolve.rs"]
pub mod vibe_deploy_resolve;

#[cfg(test)]
#[path = "project_html_references_the_shipped_mobile_artifact.rs"]
pub mod project_html_references_the_shipped_mobile_artifact;

#[cfg(test)]
#[path = "vibe_db_source_contracts.rs"]
pub mod vibe_db_source_contracts;

#[cfg(test)]
#[path = "deploy_confirmation_source_contract.rs"]
pub mod deploy_confirmation_source_contract;

#[cfg(test)]
#[path = "deploy_completion_source_contract.rs"]
pub mod deploy_completion_source_contract;

#[cfg(test)]
#[path = "vibe_new_project_source_contract.rs"]
pub mod vibe_new_project_source_contract;

#[cfg(test)]
#[path = "source_control_mobile_css_stacks_at_900px.rs"]
pub mod source_control_mobile_css_stacks_at_900px;

#[cfg(test)]
#[path = "review_ask_source_contract.rs"]
pub mod review_ask_source_contract;

#[cfg(test)]
#[path = "new_project_creation_writes_no_workspace_file.rs"]
pub mod new_project_creation_writes_no_workspace_file;

