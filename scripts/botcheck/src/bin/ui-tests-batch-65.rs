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
#[path = "ui_tests_batch_65/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_65/vibe_db_model.rs"]
mod vibe_db_model;

#[cfg(test)]
#[path = "ui_tests_batch_65/vibe_db_resolve.rs"]
mod vibe_db_resolve;

#[cfg(test)]
#[path = "ui_tests_batch_65/vibe_db_csv.rs"]
mod vibe_db_csv;

#[cfg(test)]
#[path = "ui_tests_batch_65/vibe_new_project_model.rs"]
mod vibe_new_project_model;

#[cfg(test)]
#[path = "ui_tests_batch_65/vibe_deploy_model.rs"]
mod vibe_deploy_model;

#[cfg(test)]
#[path = "ui_tests_batch_65/vibe_deploy_resolve.rs"]
mod vibe_deploy_resolve;

#[cfg(test)]
#[path = "ui_tests_batch_65/issue_3903.rs"]
mod issue_3903;

#[cfg(test)]
#[path = "ui_tests_batch_65/issue_3912.rs"]
mod issue_3912;

#[cfg(test)]
#[path = "ui_tests_batch_65/issue_3915.rs"]
mod issue_3915;

#[cfg(test)]
#[path = "ui_tests_batch_65/issue_3916.rs"]
mod issue_3916;

#[cfg(test)]
#[path = "ui_tests_batch_65/issue_3918.rs"]
mod issue_3918;

#[cfg(test)]
#[path = "ui_tests_batch_65/issue_3922.rs"]
mod issue_3922;

#[cfg(test)]
#[path = "ui_tests_batch_65/issue_3925.rs"]
mod issue_3925;

#[cfg(test)]
#[path = "ui_tests_batch_65/issue_3927.rs"]
mod issue_3927;

fn main() {
    println!(
        "ui-tests-batch-65 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-65"
    );
}
