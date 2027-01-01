//! Goals growth-plan flow (#4294-#4300).
//!
//! One editable draft carries the interpreted intent, server-computed revenue
//! target, cross-department cascade, capacity-assigned work, linked initiatives,
//! review/approval binding and safe publication/reconciliation. All amounts are
//! decimal minor units; previews never create live business records.

use super::*;

mod assign;
mod baseline_source;
mod cascade;
#[cfg(test)]
mod cascade_tests;
mod compose;
mod handlers;
mod handlers_preview;
mod initiatives;
mod intent;
mod localized_decimal;
mod live_membership;
mod live_bookings;
mod live_capacity;
mod live_people;
mod money;
mod publish;
mod project_lookup;
mod reconcile;
mod reconcile_components;
mod reconcile_draft;
mod reconcile_draft_work;
mod reconcile_read;
mod reconcile_rules;
mod review;
pub(super) mod scope;
mod store;
mod types;
#[cfg(test)]
mod publish_tests;

pub use types::*;

pub(crate) fn routes() -> Router<(Arc<DbPool>, GetBotContextFn)> {
    Router::new()
        .route(
            "/api/goals/growth-plan/draft",
            axum::routing::post(handlers::create_growth_plan_draft),
        )
        .route(
            "/api/goals/growth-plan/revenue",
            axum::routing::get(handlers_preview::read_growth_plan_revenue),
        )
        .route(
            "/api/goals/growth-plan/revenue/query",
            axum::routing::get(handlers_preview::read_growth_plan_revenue)
                .post(handlers_preview::query_growth_plan_revenue),
        )
        .route(
            "/api/goals/growth-plan/reconcile",
            axum::routing::post(handlers_preview::reconcile_growth_plan),
        )
        .route(
            "/api/goals/growth-plan/:draft_id",
            axum::routing::get(handlers::get_growth_plan_draft)
                .put(handlers::update_growth_plan_draft),
        )
        .route(
            "/api/goals/growth-plan/:draft_id/review",
            axum::routing::post(handlers::review_growth_plan_draft),
        )
        .route(
            "/api/goals/growth-plan/:draft_id/approve",
            axum::routing::post(handlers::approve_growth_plan_draft),
        )
        .route(
            "/api/goals/growth-plan/:draft_id/publish",
            axum::routing::post(handlers::publish_growth_plan_draft),
        )
        .route(
            "/api/goals/growth-plan/:draft_id/reject",
            axum::routing::post(handlers::reject_growth_plan_branch),
        )
        .route(
            "/api/goals/growth-plan/:draft_id/cancel",
            axum::routing::post(handlers::cancel_growth_plan_draft),
        )
        .route(
            "/api/goals/growth-plan/:draft_id/assignments/preview",
            axum::routing::post(handlers_preview::preview_growth_plan_assignment),
        )
        .route(
            "/api/goals/growth-plan/:draft_id/initiatives/preview",
            axum::routing::post(handlers_preview::preview_growth_plan_initiatives),
        )
        .route(
            "/api/goals/growth-plan/:draft_id/reconcile",
            axum::routing::post(handlers_preview::reconcile_growth_plan_draft),
        )
}
