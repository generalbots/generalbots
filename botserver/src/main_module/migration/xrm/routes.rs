//! The XRM routes, merged by the parent `handlers::router`.
//!
//! Keeping them in their own file preserves the one-router merge point and the
//! per-file line budget. Every handler does the admin + tenant check itself.

use std::sync::Arc;

use axum::routing::{get, post, put};
use axum::Router;
use botcore::shared::state::AppState;

use super::{api, api_cutover, api_rollback, manifest_api};

pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route(
            "/api/migrations/:job_id/inventory",
            get(api::get_inventory).post(api::post_inventory),
        )
        .route(
            "/api/migrations/:job_id/map",
            get(api::get_map).put(api::put_map),
        )
        .route("/api/migrations/:job_id/dry-run", post(api::post_dry_run))
        .route(
            "/api/migrations/:job_id/cutover",
            get(api_cutover::get_cutover),
        )
        .route(
            "/api/migrations/:job_id/cutover/freeze",
            post(api_cutover::post_freeze),
        )
        .route(
            "/api/migrations/:job_id/cutover/final-delta",
            post(api_cutover::post_final_delta),
        )
        .route(
            "/api/migrations/:job_id/cutover/approve",
            post(api_cutover::post_approve),
        )
        .route(
            "/api/migrations/:job_id/cutover/switch",
            post(api_cutover::post_switch),
        )
        .route(
            "/api/migrations/:job_id/cutover/verify",
            post(api_cutover::post_verify),
        )
        .route(
            "/api/migrations/:job_id/cutover/rollback",
            post(api_rollback::post_rollback),
        )
        .route(
            "/api/migrations/:job_id/cutover/decommission",
            post(api_cutover::post_decommission),
        )
        .route(
            "/api/migrations/:job_id/decommission/manifest",
            get(manifest_api::get_manifest),
        )
}
