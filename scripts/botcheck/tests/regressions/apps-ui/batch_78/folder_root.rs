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
#[path = "rollback_impact_reconciles_counts_and_freshness.rs"]
pub mod rollback_impact_reconciles_counts_and_freshness;

#[cfg(test)]
#[path = "reconcile_model.rs"]
pub mod reconcile_model;

#[cfg(test)]
#[path = "reconcile_queries.rs"]
pub mod reconcile_queries;

#[cfg(test)]
#[path = "reconcile_totals_rows_and_filters_match.rs"]
pub mod reconcile_totals_rows_and_filters_match;

#[cfg(test)]
#[path = "reconcile_view_and_action_contracts.rs"]
pub mod reconcile_view_and_action_contracts;

#[cfg(test)]
#[path = "docs_title_model.rs"]
pub mod docs_title_model;

#[cfg(test)]
#[path = "docs_rename_save_then_share_uses_one_title.rs"]
pub mod docs_rename_save_then_share_uses_one_title;

#[cfg(test)]
#[path = "collab_share_model.rs"]
pub mod collab_share_model;

#[cfg(test)]
#[path = "collab_share_cancel_resets_draft_fields.rs"]
pub mod collab_share_cancel_resets_draft_fields;

#[cfg(test)]
#[path = "collab_stale_read_alpha_to_beta_keeps_beta_list.rs"]
pub mod collab_stale_read_alpha_to_beta_keeps_beta_list;

#[cfg(test)]
#[path = "docs_share_layout_structure_and_css_contract.rs"]
pub mod docs_share_layout_structure_and_css_contract;

#[cfg(test)]
#[path = "launcher_profile_model.rs"]
pub mod launcher_profile_model;

#[cfg(test)]
#[path = "launcher_profile_names_and_initials_follow_record.rs"]
pub mod launcher_profile_names_and_initials_follow_record;

#[cfg(test)]
#[path = "docs_conflict_model.rs"]
pub mod docs_conflict_model;

#[cfg(test)]
#[path = "docs_conflict_receipt_flow_replaces_and_restores.rs"]
pub mod docs_conflict_receipt_flow_replaces_and_restores;

#[cfg(test)]
#[path = "mapping_rows_stack_readably_on_narrow_surfaces.rs"]
pub mod mapping_rows_stack_readably_on_narrow_surfaces;

