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
#[path = "ui_tests_batch_35/support.rs"]
mod support;
#[cfg(test)]
#[path = "ui_tests_batch_35/window_geometry.rs"]
mod window_geometry;
#[cfg(test)]
#[path = "ui_tests_batch_35/rbac_policy.rs"]
mod rbac_policy;
#[cfg(test)]
#[path = "ui_tests_batch_35/rbac_tests.rs"]
mod rbac_tests;
#[cfg(test)]
#[path = "ui_tests_batch_35/scope_contract.rs"]
mod scope_contract;
#[cfg(test)]
#[path = "ui_tests_batch_35/scope_fixture.rs"]
mod scope_fixture;
#[cfg(test)]
#[path = "ui_tests_batch_35/session_isolation.rs"]
mod session_isolation;
#[cfg(test)]
#[path = "ui_tests_batch_35/entity_chat.rs"]
mod entity_chat;
#[cfg(test)]
#[path = "ui_tests_batch_35/app_transport.rs"]
mod app_transport;
#[cfg(test)]
#[path = "ui_tests_batch_35/token_resolver.rs"]
mod token_resolver;
#[cfg(test)]
#[path = "ui_tests_batch_35/app_lifecycle.rs"]
mod app_lifecycle;

fn main() {}
