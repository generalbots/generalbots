//! Long-horizon goal runs (#1705) that do real work (#3223) on a schedule
//! (#3225).
//!
//! `POST /api/goals/runs` starts a bounded background runner for one key
//! result. A checkpoint executes the run's program (`.gbdialog` tool) or
//! resolves its metric source (#3216); a run with neither is refused at POST.
//! Simulated progress survives only behind the explicit demo flag
//! (`GB_GOALS_DEMO`, off by default).
//!
//! #3225 adds the schedule (interval or DST-safe five-field cron in an IANA
//! zone), the consecutive-failure policy, and the database-enforced rule that
//! one key result has at most one `running` run.
//!
//! The engine lives in `botanalytics::goals::run_state` (I/O-free, tested);
//! this module keeps the router, `handlers` (HTTP), `checkpoints` (the ledger
//! read), `create_rules` (POST validation), `schedule` (cron input + PATCH),
//! `runner` (background loop), `advance` (engine wiring), `store` (PostgreSQL),
//! `work` (program/metric execution) and the shared `types`.

mod advance;
mod automation;
mod checkpoints;
mod create_rules;
mod handlers;
mod runner;
mod schedule;
mod store;
mod types;
mod work;

use std::sync::Arc;

use axum::routing::{get, patch, post};
use axum::Router;
use botcore::shared::state::AppState;

pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route(
            "/api/goals/runs",
            post(handlers::create).get(handlers::list),
        )
        .route("/api/goals/runs/:id", get(handlers::status))
        .route(
            "/api/goals/runs/:id/checkpoints",
            get(checkpoints::list),
        )
        .route("/api/goals/runs/:id/tick", post(handlers::tick_now))
        .route("/api/goals/runs/:id/stop", post(handlers::stop))
        .route("/api/goals/runs/:id/pause", post(handlers::pause))
        .route("/api/goals/runs/:id/resume", post(handlers::resume))
        .route(
            "/api/goals/runs/:id/schedule",
            patch(schedule::set_schedule),
        )
        // #3228 — conversational authoring: a draft writes nothing, an approval
        // commits the program to the bot's repository and binds a run.
        .route("/api/goals/automation/draft", post(automation::draft))
        .route("/api/goals/automation/approve", post(automation::approve))
}
