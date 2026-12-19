//! Goals growth-plan flow (#4294-#4300).
//!
//! One editable draft carries the interpreted intent, server-computed revenue
//! target, cross-department cascade, capacity-assigned work, linked initiatives,
//! review/approval binding and safe publication/reconciliation. All amounts are
//! decimal minor units; previews never create live business records.

use super::*;

mod assign;
mod cascade;
mod compose;
mod handlers;
mod handlers_preview;
mod initiatives;
mod intent;
mod money;
mod publish;
mod reconcile;
mod reconcile_components;
mod reconcile_draft;
mod reconcile_draft_work;
mod reconcile_read;
mod reconcile_rules;
mod review;
mod store;
mod types;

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
            axum::routing::get(handlers_preview::read_growth_plan_revenue),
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

// Re-export pure helpers for the crate-internal tests and other Goals modules.
pub(crate) use assign::{apply_assignment_preview, assign_work, dedupe_bookings, resolve_availability};
pub(crate) use cascade::{
    build_org_units, match_existing_objective, propose_cascade, propose_contributions,
    reconcile_contributions, stable_item_id,
};
pub(crate) use initiatives::{
    decompose_work_items, propose_initiatives, retain_selected_initiatives, InitiativeContext,
};
pub(crate) use intent::{classify_prompt, extract_detail_unit, interpret_request};
pub(crate) use money::{
    calculate_growth_target, format_minor, growth_rate_percent, parse_money_minor, parse_percent,
    reconcile_revenue_events, resolve_revenue, round_decimal_places,
};
pub(crate) use publish::{apply_subset_selection, prepare_publication_items, publish_plan};
pub(crate) use reconcile::{build_reconcile_report, corrected_actual};
pub(crate) use reconcile_read::read_only_revenue_answer;
pub(crate) use review::{bind_approval, build_review, can_approve_plan, revalidate_approval};
