//! Converted feature test module (was `ui-tests-batch-78` / `src/bin/ui_tests_batch_78/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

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
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "rollback_impact_model.rs"]
pub mod rollback_impact_model;

#[cfg(test)]
#[path = "rollback_impact_render.rs"]
pub mod rollback_impact_render;

#[cfg(test)]
#[path = "issue_4117.rs"]
pub mod issue_4117;

#[cfg(test)]
#[path = "reconcile_model.rs"]
pub mod reconcile_model;

#[cfg(test)]
#[path = "reconcile_queries.rs"]
pub mod reconcile_queries;

#[cfg(test)]
#[path = "issue_4118.rs"]
pub mod issue_4118;

#[cfg(test)]
#[path = "issue_4118_source.rs"]
pub mod issue_4118_source;

#[cfg(test)]
#[path = "docs_title_model.rs"]
pub mod docs_title_model;

#[cfg(test)]
#[path = "issue_4122.rs"]
pub mod issue_4122;

#[cfg(test)]
#[path = "collab_share_model.rs"]
pub mod collab_share_model;

#[cfg(test)]
#[path = "issue_4123.rs"]
pub mod issue_4123;

#[cfg(test)]
#[path = "issue_4124.rs"]
pub mod issue_4124;

#[cfg(test)]
#[path = "issue_4125.rs"]
pub mod issue_4125;

#[cfg(test)]
#[path = "launcher_profile_model.rs"]
pub mod launcher_profile_model;

#[cfg(test)]
#[path = "issue_4126.rs"]
pub mod issue_4126;

#[cfg(test)]
#[path = "docs_conflict_model.rs"]
pub mod docs_conflict_model;

#[cfg(test)]
#[path = "issue_4127.rs"]
pub mod issue_4127;

#[cfg(test)]
#[path = "issue_4454.rs"]
pub mod issue_4454;

