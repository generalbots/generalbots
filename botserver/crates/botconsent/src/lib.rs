//! General Bots per-app agent consent system (issue #1176).
//!
//! Executors call [`authorize`] before performing an application action; a
//! missing grant produces a five-minute [`PendingRequest`] rendered as an
//! HTMX consent card. Users resolve prompts through `/api/consent/resolve`;
//! `allow_once` payloads are handed back to executors via
//! [`take_pending_approved`]. Sensitive action classes (`payment`) ignore
//! stored "always" grants once the monthly cycle ends.

pub mod api;
pub mod approvals;
pub mod cards;
pub mod enforce;
pub mod models;
pub mod schema;
pub mod store;

#[cfg(test)]
mod store_tests;


pub use botlib::db_pool::DbPool;

pub use enforce::{
    authorize, authorize_with_context, has_blocking_request, raise_blocking, resolve,
    take_approved_match, take_pending_approved, turn_superseded, withdraw, withdraw_thread,
    ConsentContext, ConsentDecision, ConsentService, PendingRequest, ResolvedOutcome, Resolver,
};
pub use approvals::{
    content_hash, ApprovalRecord, ApprovalStatus, ApprovalStep, ApprovalStore, DecisionKind,
    Delegation, PrivateNote, PublishedArtifact, ReviewAcknowledgement, ReviewComparison, ReviewView,
    SignedDecision, SlaEvent, SlaEventKind, StepKind, StepMode,
};
pub use models::{AppPermissionRow, ConsentScope, Decision, GrantBody, ResolveBody};

/// Builds the consent router over a shared service instance. The integrator
/// merges this into the server router and calls
/// `ConsentService::ensure_sweeper` once at boot.
use std::sync::Arc;

pub fn configure_routes() -> axum::Router<Arc<ConsentService>> {
    api::configure_routes()
}
