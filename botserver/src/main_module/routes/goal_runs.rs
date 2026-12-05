//! Long-horizon goal runs (#1705) that do real work (#3223).
//!
//! `POST /api/goals/runs` starts a bounded background runner for one key
//! result. A checkpoint executes the run's program (`.gbdialog` tool) or
//! resolves its metric source (#3216); a run with neither is refused at POST.
//! Simulated progress survives only behind the explicit demo flag
//! (`GB_GOALS_DEMO`, off by default).
//!
//! The engine lives in `botanalytics::goals::run_state` (I/O-free, tested);
//! this module keeps the router, `handlers` (HTTP), `runner` (background loop),
//! `advance` (engine wiring), `store` (PostgreSQL), `work` (program/metric
//! execution) and the shared `types`.

mod advance;
mod handlers;
mod runner;
mod store;
mod types;
mod work;

use std::sync::Arc;

use axum::routing::{get, post};
use axum::Router;
use botcore::shared::state::AppState;

pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route(
            "/api/goals/runs",
            post(handlers::create).get(handlers::list),
        )
        .route("/api/goals/runs/:id", get(handlers::status))
        .route("/api/goals/runs/:id/tick", post(handlers::tick_now))
        .route("/api/goals/runs/:id/stop", post(handlers::stop))
        .route("/api/goals/runs/:id/pause", post(handlers::pause))
        .route("/api/goals/runs/:id/resume", post(handlers::resume))
}
