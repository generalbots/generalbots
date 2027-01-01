//! Recoverable Private Cloud migration for a Standard workspace (#4237).
//!
//! Separation of concerns:
//! - `model`: serializable job/checkpoint/refusal/audit data;
//! - `inventory`: dry-run manifest, hashing, drift and copy planning;
//! - `planning`: preflight checks, review and plan revision;
//! - `engine` / `engine_rehearsal` / `engine_cutover`: pure state machine;
//! - `store`: Diesel persistence for jobs, manifests, checkpoints and audit;
//! - `api`: Cloud API handlers wired by `api::configure_cloud_api_routes`.

pub mod api;
pub mod collector;
pub mod engine;
pub mod fragment;
pub mod engine_approval;
pub mod engine_acceptance;
pub mod engine_cutover;
pub mod engine_rehearsal;
pub mod engine_rollback;
pub mod engine_steps;
pub mod inventory;
pub mod model;
pub mod model_recovery;
pub mod model_refusal;
pub mod planning;
pub mod planning_review;
mod roles;
mod secret_scan;
pub mod store;
pub mod transfer;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_support;
#[cfg(test)]
mod tests_audit;
#[cfg(test)]
mod tests_audit_rollback;

pub use engine::WorkspaceMigrationJob;
pub use model::*;

#[cfg(test)]
mod store_tests;
