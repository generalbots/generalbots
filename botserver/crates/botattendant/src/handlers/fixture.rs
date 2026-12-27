//! Explicit administrator fixture for Attendant (#4727).
//!
//! `POST /api/attendant/fixture` seeds the deterministic sample surface into
//! the caller's branch (idempotent, branch-scoped, synthetic data only). The
//! dedicated sample branch is also seeded lazily on console reads.

use axum::extract::{Json, State};
use axum::http::{HeaderMap, StatusCode};
use std::sync::Arc;

use crate::auth::require_admin;
use crate::handlers::{db_conn, org_and_bot, resolve_branch};
use crate::sample;

pub async fn seed_fixture(
    State(config): State<Arc<crate::AttendantConfig>>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = db_conn!(config);
    require_admin(&mut conn, &headers)?;
    let branch_id = resolve_branch(&config, &headers, &mut conn);
    let (org_id, bot_id) = org_and_bot(&mut conn, branch_id);
    if branch_id.is_nil() || bot_id.is_nil() {
        return Err((
            StatusCode::CONFLICT,
            "The workspace needs a bot before the sample fixture can be loaded".to_string(),
        ));
    }
    let org_id = if org_id.is_nil() { sample::SAMPLE_ORG_ID } else { org_id };
    let outcome = sample::seed_fixture_for_branch(&mut conn, branch_id, bot_id, org_id)
        .map_err(|error| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Seed attendant fixture: {error}"),
            )
        })?;
    let total = outcome.total_inserted();
    Ok(Json(serde_json::json!({
        "fixture": "attendant-sample",
        "branch_id": outcome.branch_id,
        "queues_inserted": outcome.queues_inserted,
        "agents_inserted": outcome.agents_inserted,
        "queue_agents_inserted": outcome.queue_agents_inserted,
        "sessions_inserted": outcome.sessions_inserted,
        "messages_inserted": outcome.messages_inserted,
        "attachments_inserted": outcome.attachments_inserted,
        "transfers_inserted": outcome.transfers_inserted,
        "tags_inserted": outcome.tags_inserted,
        "canned_inserted": outcome.canned_inserted,
        "wrap_up_codes_inserted": outcome.wrap_up_codes_inserted,
        "wrap_ups_inserted": outcome.wrap_ups_inserted,
        "total_inserted": total,
    })))
}
