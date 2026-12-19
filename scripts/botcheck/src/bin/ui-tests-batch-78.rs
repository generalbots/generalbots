//! Offline Rust ports of eight botui regression tests (batch 78):
//!   * issue_4117_rollback_impact_offline.js
//!   * issue_4118_reconcile_offline.js
//!   * issue_4122_docs_rename_title_offline.js
//!   * issue_4123_collab_share_reset_offline.js
//!   * issue_4124_collab_share_stale_read_offline.js
//!   * issue_4125_docs_share_expiry_layout_offline.js
//!   * issue_4126_launcher_profile_identity_offline.js
//!   * issue_4127_docs_conflict_receipt_offline.js
//!
//! Each module reimplements the exercised VM/state fixtures and static source
//! assertions in Rust with std, regex and serde_json. No Node or Python is
//! spawned.

#[cfg(test)]
#[path = "ui_tests_batch_78/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_78/rollback_impact_model.rs"]
mod rollback_impact_model;

#[cfg(test)]
#[path = "ui_tests_batch_78/rollback_impact_render.rs"]
mod rollback_impact_render;

#[cfg(test)]
#[path = "ui_tests_batch_78/issue_4117.rs"]
mod issue_4117;

#[cfg(test)]
#[path = "ui_tests_batch_78/reconcile_model.rs"]
mod reconcile_model;

#[cfg(test)]
#[path = "ui_tests_batch_78/reconcile_queries.rs"]
mod reconcile_queries;

#[cfg(test)]
#[path = "ui_tests_batch_78/issue_4118.rs"]
mod issue_4118;

#[cfg(test)]
#[path = "ui_tests_batch_78/issue_4118_source.rs"]
mod issue_4118_source;

#[cfg(test)]
#[path = "ui_tests_batch_78/docs_title_model.rs"]
mod docs_title_model;

#[cfg(test)]
#[path = "ui_tests_batch_78/issue_4122.rs"]
mod issue_4122;

#[cfg(test)]
#[path = "ui_tests_batch_78/collab_share_model.rs"]
mod collab_share_model;

#[cfg(test)]
#[path = "ui_tests_batch_78/issue_4123.rs"]
mod issue_4123;

#[cfg(test)]
#[path = "ui_tests_batch_78/issue_4124.rs"]
mod issue_4124;

#[cfg(test)]
#[path = "ui_tests_batch_78/issue_4125.rs"]
mod issue_4125;

#[cfg(test)]
#[path = "ui_tests_batch_78/launcher_profile_model.rs"]
mod launcher_profile_model;

#[cfg(test)]
#[path = "ui_tests_batch_78/issue_4126.rs"]
mod issue_4126;

#[cfg(test)]
#[path = "ui_tests_batch_78/docs_conflict_model.rs"]
mod docs_conflict_model;

#[cfg(test)]
#[path = "ui_tests_batch_78/issue_4127.rs"]
mod issue_4127;

#[cfg(test)]
#[path = "ui_tests_batch_78/issue_4454.rs"]
mod issue_4454;

fn main() {
    println!("ui-tests-batch-78: run with `cargo test --bin ui-tests-batch-78`");
}
