//! Converted feature test module (was `ui-tests-batch-35` / `src/bin/ui_tests_batch_35/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Rust ports of the offline suite JS regression tests assigned to batch 35.
//!
//! Mapped files (see `scripts/botcheck/pending.txt` lines 273-280):
//! - issue_3661_offline.js -> `window_geometry`
//! - issue_3663_offline.js -> `rbac_policy` + `rbac_tests`
//! - issue_3664_scope_contract_offline.js -> `scope_contract` + `scope_fixture`
//! - issue_3665_branch_identity_offline.js -> `session_isolation`
//! - issue_3667_entity_chat_handoff_offline.js -> `entity_chat`
//! - issue_3669_transport_reconcile_offline.js -> `app_transport`
//! - issue_3670_transport_offline.js -> `token_resolver`
//! - issue_3671_offline.js -> `app_lifecycle`

#[cfg(test)]
#[path = "support.rs"]
pub mod support;
#[cfg(test)]
#[path = "window_geometry.rs"]
pub mod window_geometry;
#[cfg(test)]
#[path = "rbac_policy.rs"]
pub mod rbac_policy;
#[cfg(test)]
#[path = "rbac_tests.rs"]
pub mod rbac_tests;
#[cfg(test)]
#[path = "scope_contract.rs"]
pub mod scope_contract;
#[cfg(test)]
#[path = "scope_fixture.rs"]
pub mod scope_fixture;
#[cfg(test)]
#[path = "session_isolation.rs"]
pub mod session_isolation;
#[cfg(test)]
#[path = "entity_chat.rs"]
pub mod entity_chat;
#[cfg(test)]
#[path = "app_transport.rs"]
pub mod app_transport;
#[cfg(test)]
#[path = "token_resolver.rs"]
pub mod token_resolver;
#[cfg(test)]
#[path = "app_lifecycle.rs"]
pub mod app_lifecycle;

