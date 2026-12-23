//! User memory API (GB7-16).
//!
//! Settings → Memory lists, edits and deletes these rows and turns memory on
//! or off; the chat pipeline reads them into every conversation. Values are
//! sealed per person (`memory_store`). Entries with no bot id apply to every
//! bot.

use std::sync::Arc;

use axum::extract::{Json, Path, Query, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json as AxumJson;
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use botcore::shared::state::AppState;

use super::memory_store;
use super::settings_api::{get_conn, resolve_user_id};

/// Rows the list returns at most.
const LIST_LIMIT: i64 = 500;

#[derive(Debug, Deserialize)]
pub struct MemoryUpsert {
    /// Existing key to replace; a new entry gets a key from its value.
    #[serde(default)]
    pub key: Option<String>,
    pub value: String,
    #[serde(default)]
    pub bot_id: Option<Uuid>,
    #[serde(default)]
    pub previous_scope: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct MemorySwitch {
    pub enabled: bool,
}

struct Reply(StatusCode, AxumJson<Value>);

impl IntoResponse for Reply {
    fn into_response(self) -> Response {
        let mut response = (self.0, self.1).into_response();
        response.headers_mut().insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static("private, no-store"),
        );
        response
    }
}

fn error(status: StatusCode, message: &str) -> Reply {
    Reply(status, AxumJson(json!({ "error": message })))
}

type Conn = diesel::r2d2::PooledConnection<diesel::r2d2::ConnectionManager<diesel::PgConnection>>;

fn person(state: &Arc<AppState>, headers: &HeaderMap) -> Result<(Conn, Uuid), Reply> {
    let user_id = resolve_user_id(state, headers)
        .map_err(|(status, _)| error(status, "A valid session token is required"))?;
    let conn = get_conn(state)
        .ok_or_else(|| error(StatusCode::INTERNAL_SERVER_ERROR, "Database unavailable"))?;
    Ok((conn, user_id))
}

fn entry_json(entry: memory_store::MemoryEntry) -> Value {
    json!({
        "key": entry.key,
        "value": entry.value,
        "bot_id": entry.bot_id,
        "updated_at": entry.updated_at,
    })
}

/// GET /api/user/memory → `{ memories: [{key, value, bot_id, updated_at}], enabled }`
pub async fn list(State(state): State<Arc<AppState>>, headers: HeaderMap) -> impl IntoResponse {
    let (mut conn, user_id) = match person(&state, &headers) {
        Ok(found) => found,
        Err(reply) => return reply,
    };
    let enabled = memory_store::is_enabled(&mut conn, user_id);
    match memory_store::list(&mut conn, user_id, None, LIST_LIMIT) {
        Ok(rows) => {
            let memories: Vec<Value> = rows.into_iter().map(entry_json).collect();
            Reply(StatusCode::OK, AxumJson(json!({ "memories": memories, "enabled": enabled })))
        }
        Err(failure) => {
            log::warn!("user memory list failed: {failure}");
            error(StatusCode::INTERNAL_SERVER_ERROR, "Memory could not be read")
        }
    }
}

/// PUT /api/user/memory `{ key?, value, bot_id?, previous_scope? }` → `{ success, key }`
pub async fn upsert(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<MemoryUpsert>,
) -> impl IntoResponse {
    let value = body.value.trim();
    if value.is_empty() || value.chars().count() > memory_store::MAX_VALUE_CHARS {
        return error(StatusCode::BAD_REQUEST, "value must be 1-2000 characters");
    }
    let given_key = body.key.as_deref().map(str::trim).filter(|key| !key.is_empty());
    if given_key.is_some_and(|key| key.len() > 128) {
        return error(StatusCode::BAD_REQUEST, "key is limited to 128 characters");
    }
    let (mut conn, user_id) = match person(&state, &headers) {
        Ok(found) => found,
        Err(reply) => return reply,
    };
    if body.bot_id.is_some_and(|id| id.is_nil()) {
        return error(StatusCode::BAD_REQUEST, "Invalid memory scope");
    }
    if let Some(scope) = body.previous_scope.as_deref() {
        let Some(key) = given_key else {
            return error(StatusCode::BAD_REQUEST, "A memory key is required for edits");
        };
        let previous = match parse_scope(scope) {
            Ok(bot) => bot,
            Err(reply) => return reply,
        };
        return match memory_store::edit_one(&mut conn, user_id, previous, body.bot_id, key, value) {
            Ok(true) => Reply(StatusCode::OK, AxumJson(json!({ "success": true, "key": key }))),
            Ok(false) => error(StatusCode::CONFLICT, "The selected memory has changed"),
            Err(_) => error(StatusCode::INTERNAL_SERVER_ERROR, "Memory could not be updated"),
        };
    }
    let key = given_key.map_or_else(|| memory_store::fact_key(user_id, value), str::to_string);
    match memory_store::save(&mut conn, user_id, body.bot_id, &key, value) {
        Ok(_) => Reply(StatusCode::OK, AxumJson(json!({ "success": true, "key": key }))),
        Err(failure) => {
            log::warn!("user memory upsert failed: {failure}");
            error(StatusCode::INTERNAL_SERVER_ERROR, "Memory could not be saved")
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct MemoryScope {
    scope: Option<String>,
}

fn parse_scope(scope: &str) -> Result<Option<Uuid>, Reply> {
    if scope == "global" {
        return Ok(None);
    }
    Uuid::parse_str(scope)
        .ok()
        .filter(|id| !id.is_nil())
        .map(Some)
        .ok_or_else(|| error(StatusCode::BAD_REQUEST, "Invalid memory scope"))
}

/// DELETE /api/user/memory/:key?scope=global|<bot_uuid> → `{ success, removed }`
pub async fn delete(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(key): Path<String>,
    Query(query): Query<MemoryScope>,
) -> impl IntoResponse {
    let (mut conn, user_id) = match person(&state, &headers) {
        Ok(found) => found,
        Err(reply) => return reply,
    };
    let bot_id = match parse_scope(query.scope.as_deref().unwrap_or("global")) {
        Ok(id) => id,
        Err(reply) => return reply,
    };
    match memory_store::delete_one(&mut conn, user_id, bot_id, &key) {
        Ok(count) => Reply(StatusCode::OK, AxumJson(json!({ "success": true, "removed": count }))),
        Err(failure) => {
            log::warn!("user memory delete failed: {failure}");
            error(StatusCode::INTERNAL_SERVER_ERROR, "Memory could not be deleted")
        }
    }
}

/// DELETE /api/user/memory → `{ success, removed }` (every entry of the person)
pub async fn clear(State(state): State<Arc<AppState>>, headers: HeaderMap) -> impl IntoResponse {
    let (mut conn, user_id) = match person(&state, &headers) {
        Ok(found) => found,
        Err(reply) => return reply,
    };
    match memory_store::clear(&mut conn, user_id) {
        Ok(count) => Reply(StatusCode::OK, AxumJson(json!({ "success": true, "removed": count }))),
        Err(failure) => {
            log::warn!("user memory clear failed: {failure}");
            error(StatusCode::INTERNAL_SERVER_ERROR, "Memory could not be deleted")
        }
    }
}

/// GET /api/user/memory-settings → `{ enabled }`
pub async fn get_switch(State(state): State<Arc<AppState>>, headers: HeaderMap) -> impl IntoResponse {
    let (mut conn, user_id) = match person(&state, &headers) {
        Ok(found) => found,
        Err(reply) => return reply,
    };
    let enabled = memory_store::is_enabled(&mut conn, user_id);
    Reply(StatusCode::OK, AxumJson(json!({ "enabled": enabled })))
}

/// PUT /api/user/memory-settings `{ enabled }` → `{ success, enabled }`
pub async fn put_switch(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<MemorySwitch>,
) -> impl IntoResponse {
    let (mut conn, user_id) = match person(&state, &headers) {
        Ok(found) => found,
        Err(reply) => return reply,
    };
    match memory_store::set_enabled(&mut conn, user_id, body.enabled) {
        Ok(_) => Reply(StatusCode::OK, AxumJson(json!({ "success": true, "enabled": body.enabled }))),
        Err(failure) => {
            log::warn!("user memory switch failed: {failure}");
            error(StatusCode::INTERNAL_SERVER_ERROR, "Memory setting could not be saved")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_scope_never_broadens_an_invalid_bot_into_global() {
        let bot = Uuid::new_v4();
        assert!(matches!(parse_scope("global"), Ok(None)));
        assert!(matches!(parse_scope(&bot.to_string()), Ok(Some(id)) if id == bot));
        for value in ["", "*", "null", "all", "00000000-0000-0000-0000-000000000000"] {
            assert!(parse_scope(value).is_err());
        }
    }
}
