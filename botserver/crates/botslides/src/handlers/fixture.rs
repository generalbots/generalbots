//! `POST /api/slides/fixture` — release-safe, idempotent seed of the
//! deterministic four-slide sample deck (#4776) into the caller's own Drive
//! presentations namespace, scoped by the caller's branch.

use crate::auth::SlidesUser;
use crate::mvp_fixture::{ensure_slides_fixture, normalized_locale, FixtureSeedOutcome};
use crate::storage::DriveOps;
use crate::SlidesState;
use axum::{
    extract::{Query, State},
    http::{header::ACCEPT_LANGUAGE, HeaderMap, StatusCode},
    Json,
};
use diesel::prelude::*;
use serde::Deserialize;
use std::sync::Arc;

#[derive(Debug, Default, Deserialize)]
pub struct FixtureQuery {
    #[serde(default)]
    pub branch_id: Option<String>,
    #[serde(default)]
    pub locale: Option<String>,
}

fn requested_locale(query: &FixtureQuery, headers: &HeaderMap) -> &'static str {
    if let Some(locale) = query.locale.as_deref() {
        return normalized_locale(locale);
    }
    headers
        .get(ACCEPT_LANGUAGE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(',').next())
        .and_then(|value| value.split(';').next())
        .map(normalized_locale)
        .unwrap_or("en")
}

/// Resolves the caller's active branch so the same sample user/branch always
/// maps to the same deterministic deck id. Falls back to a stable personal
/// scope when the caller has no branch or the database is unavailable; the
/// owner namespace still isolates the write.
fn caller_branch<D: DriveOps>(state: &SlidesState<D>, owner_id: &str) -> String {
    let Ok(user_id) = uuid::Uuid::parse_str(owner_id) else {
        return "personal".to_string();
    };
    let Ok(mut conn) = state.conn.get() else {
        return "personal".to_string();
    };
    #[derive(QueryableByName)]
    struct BranchRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: uuid::Uuid,
    }
    diesel::sql_query(
        "SELECT b.id FROM user_organizations uo \
         JOIN branches b ON b.org_id = uo.org_id AND b.is_active = true \
         WHERE uo.user_id = $1 \
         ORDER BY uo.is_default DESC, b.created_at ASC LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(user_id)
    .get_result::<BranchRow>(&mut conn)
    .optional()
    .ok()
    .flatten()
    .map(|row| row.id.to_string())
    .unwrap_or_else(|| "personal".to_string())
}

pub async fn handle_slides_fixture<D: DriveOps + Send + Sync + 'static>(
    State(state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
    headers: HeaderMap,
    Query(query): Query<FixtureQuery>,
) -> Result<Json<FixtureSeedOutcome>, (StatusCode, Json<serde_json::Value>)> {
    let owner_id = user.owner_id().trim().to_string();
    if owner_id.is_empty() {
        return Err((
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({
                "error": "Authentication required",
                "code": "slides_unauthorized",
            })),
        ));
    }
    let branch_id = query
        .branch_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty() && value.len() <= 128)
        .map(str::to_string)
        .unwrap_or_else(|| caller_branch(&state, &owner_id));
    let locale = requested_locale(&query, &headers);
    let drive = state.drive.as_ref().ok_or_else(|| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({
                "error": "Could not seed the sample presentation: storage is unavailable",
                "code": "slides_fixture_storage_unavailable",
                "retryable": true,
            })),
        )
    })?;
    ensure_slides_fixture(drive, &owner_id, &branch_id, locale)
        .await
        .map(Json)
        .map_err(|error| {
            log::warn!("slides fixture seed failed: {error}");
            (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(serde_json::json!({
                    "error": "Could not seed the sample presentation",
                    "code": "slides_fixture_failed",
                    "retryable": true,
                })),
            )
        })
}
