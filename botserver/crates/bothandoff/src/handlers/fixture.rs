//! Explicit admin fixture for Handoff (#4745).
//!
//! `POST /api/handoff/fixture` seeds the deterministic sample surface into the
//! dedicated sample branch (idempotent, branch-scoped, no real PII or side effects).
//! The dedicated sample branch is additionally seeded automatically when the
//! schema sync runs, so a fresh sample tenant needs no manual step.

use axum::extract::Json;
use axum::http::{HeaderMap, StatusCode};
use diesel::sql_types::{Bool, Nullable, Text, Uuid as SqlUuid};
use diesel::{QueryableByName, RunQueryDsl};
use serde_json::Value;

use super::{api_error, queue_conn, ApiError};
use crate::auth::{require_actor, require_admin, Actor};
use crate::sample;

#[derive(QueryableByName)]
struct AdminRow {
    #[diesel(sql_type = Bool)]
    is_admin: bool,
}

/// Whether the signed-in account is a workspace administrator in the database
/// (covers tokens without role claims, such as cloud-login JWTs).
fn workspace_admin(
    conn: &mut diesel::PgConnection,
    actor: &Actor,
) -> Result<bool, diesel::result::Error> {
    let email = actor.email.clone().unwrap_or_default();
    let row = diesel::sql_query(
        "SELECT ( \
            EXISTS (SELECT 1 FROM users WHERE is_admin = TRUE \
                    AND (id = $1::uuid OR ($2 <> '' AND lower(email) = lower($2)))) \
            OR EXISTS (SELECT 1 FROM user_organizations uo \
                       JOIN users u ON u.id = uo.user_id \
                       JOIN branches b ON b.org_id = uo.org_id \
                       WHERE b.id = $3 AND lower(uo.role) IN ('admin', 'administrator', 'owner', 'super_admin') \
                         AND (u.id = $1::uuid OR ($2 <> '' AND lower(u.email) = lower($2)))) \
         ) AS is_admin",
    )
    .bind::<Nullable<SqlUuid>, _>(actor.user_id)
    .bind::<Text, _>(email.as_str())
    .bind::<SqlUuid, _>(actor.branch_id)
    .get_result::<AdminRow>(conn)?;
    Ok(row.is_admin)
}

pub async fn seed_fixture(headers: HeaderMap) -> Result<Json<Value>, ApiError> {
    let role_admin = require_admin(&headers).is_ok();
    let actor = require_actor(&headers)?;
    if actor.branch_id != sample::SAMPLE_BRANCH_ID {
        return Err(api_error(StatusCode::FORBIDDEN, "sample workspace required"));
    }
    let mut conn = queue_conn()?;
    let db_admin = workspace_admin(&mut conn, &actor).map_err(|error| {
        api_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("resolve administrator role: {error}"),
        )
    })?;
    if !role_admin && !db_admin {
        return Err(api_error(
            StatusCode::FORBIDDEN,
            "administrator access is required to load the sample fixture",
        ));
    }
    let context = sample::resolve_context(&mut conn)
        .map_err(|error| {
            api_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("resolve fixture workspace: {error}"),
            )
        })?
        .ok_or_else(|| {
            api_error(
                StatusCode::CONFLICT,
                "the workspace needs a bot and a user before the sample fixture can be loaded",
            )
        })?;
    let outcome = sample::seed_fixture_for_branch(
        &mut conn,
        actor.branch_id,
        context.bot_id,
        context.user_id,
    )
    .map_err(|error| {
        api_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("seed handoff fixture: {error}"),
        )
    })?;
    let total = outcome.total_inserted();
    Ok(Json(serde_json::json!({
        "fixture": "handoff-sample",
        "branch_id": outcome.branch_id,
        "agents_inserted": outcome.agents_inserted,
        "queue_inserted": outcome.queue_inserted,
        "sessions_inserted": outcome.sessions_inserted,
        "messages_inserted": outcome.messages_inserted,
        "transcripts_inserted": outcome.transcripts_inserted,
        "ratings_inserted": outcome.ratings_inserted,
        "channels_inserted": outcome.channels_inserted,
        "events_inserted": outcome.events_inserted,
        "total_inserted": total,
    })))
}
