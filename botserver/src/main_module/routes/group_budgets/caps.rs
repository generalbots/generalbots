//! Per-group run caps (#1696, #3634) split from the budget endpoints.

use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use botcore::shared::state::AppState;
use diesel::prelude::*;
use serde::Deserialize;
use serde_json::{json, Value};

use super::{api_error, api_error_db, require_group_access, user_from_headers, ApiError};

#[derive(Debug, diesel::QueryableByName)]
struct CapsRow {
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::BigInt>)]
    max_tokens: Option<i64>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::BigInt>)]
    max_seconds: Option<i64>,
}

fn caps_json(max_tokens: Option<i64>, max_seconds: Option<i64>) -> Value {
    json!({
        "max_tokens": max_tokens.unwrap_or(0).max(0),
        "max_seconds": max_seconds.unwrap_or(0).max(0),
    })
}

pub(super) async fn get_caps(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(group): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let user = user_from_headers(&headers)?;
    let locale = botcore::i18n::locale_from_headers(&headers);
    let mut conn = state
        .conn
        .get()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    require_group_access(&mut conn, &group, user, &locale)?;
    let row = diesel::sql_query(
        "SELECT max_tokens, max_seconds FROM group_cap_policies WHERE group_name = $1",
    )
    .bind::<diesel::sql_types::Text, _>(&group)
    .get_result::<CapsRow>(&mut conn);
    match row {
        Ok(row) => Ok(Json(json!({
            "group": group,
            "exists": true,
            "caps": caps_json(row.max_tokens, row.max_seconds),
        }))),
        Err(diesel::result::Error::NotFound) => Ok(Json(json!({
            "group": group,
            "exists": false,
            "caps": caps_json(None, None),
        }))),
        Err(error) => Err(api_error_db(
            &locale,
            StatusCode::INTERNAL_SERVER_ERROR,
            error,
        )),
    }
}

#[derive(Debug, Deserialize)]
pub(super) struct CapsBody {
    max_tokens: i64,
    max_seconds: i64,
}

pub(super) async fn put_caps(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(group): Path<String>,
    Json(body): Json<CapsBody>,
) -> Result<Json<Value>, ApiError> {
    let user = user_from_headers(&headers)?;
    let locale = botcore::i18n::locale_from_headers(&headers);
    if body.max_tokens < 0 || body.max_seconds < 0 {
        return Err(api_error(
            &locale,
            StatusCode::BAD_REQUEST,
            "error-group-budget-caps-invalid",
        ));
    }
    let mut conn = state
        .conn
        .get()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    require_group_access(&mut conn, &group, user, &locale)?;
    let row = diesel::sql_query(
        "INSERT INTO group_cap_policies (group_name, max_tokens, max_seconds) \
         VALUES ($1, $2, $3) \
         ON CONFLICT (group_name) DO UPDATE \
         SET max_tokens = EXCLUDED.max_tokens, max_seconds = EXCLUDED.max_seconds, \
             updated_at = NOW() \
         RETURNING max_tokens, max_seconds",
    )
    .bind::<diesel::sql_types::Text, _>(&group)
    .bind::<diesel::sql_types::BigInt, _>(body.max_tokens)
    .bind::<diesel::sql_types::BigInt, _>(body.max_seconds)
    .get_result::<CapsRow>(&mut conn)
    .map_err(|error| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, error))?;
    Ok(Json(json!({
        "group": group,
        "exists": true,
        "caps": caps_json(row.max_tokens, row.max_seconds),
    })))
}
