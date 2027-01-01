//! Seller/merchant/currency reconciliation API and review queue (#4234).
//!
//! All read endpoints are scoped to the authenticated seller branch. The
//! queue is persisted in append-only runtime tables created defensively;
//! retry writes a reconciliation posting and audit record, never a real
//! processor charge or direct `billing_payments` mutation.

mod actions;
mod export;
mod handlers;
mod ledger;
mod model;
mod presenters;
mod records;
mod request;
mod rules;
mod store;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod redaction_tests;

use std::sync::Arc;

use axum::routing::{get, post};
use axum::Router;

use crate::api::BillingApiState;

pub fn configure_reconciliation_routes() -> Router<Arc<BillingApiState>> {
    Router::new()
        .route("/api/billing/reconciliation", get(handlers::get_summary))
        .route(
            "/api/billing/reconciliation/summary",
            get(handlers::get_summary),
        )
        .route(
            "/api/billing/saas/reconciliation",
            get(handlers::get_summary),
        )
        .route(
            "/api/billing/saas/reconciliation/summary",
            get(handlers::get_summary),
        )
        .route(
            "/api/billing/saas-reconciliation",
            get(handlers::get_summary),
        )
        .route(
            "/api/billing/reconciliation/queue",
            get(handlers::get_queue),
        )
        .route(
            "/api/billing/reconciliation/queue/:id",
            get(handlers::get_event),
        )
        .route(
            "/api/billing/reconciliation/queue/:id/review",
            post(handlers::review),
        )
        .route(
            "/api/billing/reconciliation/queue/:id/retry",
            post(handlers::retry),
        )
        .route(
            "/api/billing/reconciliation/events",
            post(handlers::ingest),
        )
        .route(
            "/api/billing/reconciliation/ledger",
            get(handlers::get_ledger),
        )
        .route(
            "/api/billing/reconciliation/ledger.pdf",
            get(handlers::export_pdf),
        )
        .route(
            "/api/billing/reconciliation/export",
            get(handlers::export_csv),
        )
}
