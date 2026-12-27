use axum::routing::{get, post};
use axum::Router;

use crate::handlers;

pub fn configure<S: Clone + Send + Sync + 'static>() -> Router<S> {
    Router::new()
        // Queue: read + the three real transitions. The row is never deleted;
        // it becomes a transcript when resolved.
        .route("/api/handoff/queue", get(handlers::list_queue))
        .route("/api/handoff/queue/:id/claim", post(handlers::claim_item))
        .route("/api/handoff/queue/:id/resolve", post(handlers::resolve_item))
        .route(
            "/api/handoff/queue/:id/messages",
            get(handlers::list_messages).post(handlers::post_message),
        )
        // Assignment to another agent (kept for API compatibility).
        .route("/api/handoff/transfer/:id", post(handlers::transfer_item))
        // Agents: list/create plus the one-click seat for the signed-in user.
        .route(
            "/api/handoff/agents",
            get(handlers::list_agents).post(handlers::create_agent),
        )
        .route("/api/handoff/agents/self", post(handlers::ensure_self_agent))
        // Analytics family.
        .route("/api/handoff/analytics", get(handlers::get_analytics))
        .route("/api/handoff/channels", get(handlers::list_channels))
        .route(
            "/api/handoff/csat",
            get(handlers::list_csat).post(handlers::rate_session),
        )
        .route(
            "/api/handoff/transcripts",
            get(handlers::list_transcripts),
        )
        .route(
            "/api/handoff/transcripts/:id",
            get(handlers::get_transcript),
        )
        .route("/api/handoff/sla", get(handlers::get_sla))
        .route("/api/handoff/deflection", get(handlers::list_deflection))
        // #4745 — explicit admin fixture for the caller's workspace (the
        // dedicated sample branch is also seeded on schema sync).
        .route("/api/handoff/fixture", post(handlers::seed_fixture))
}
