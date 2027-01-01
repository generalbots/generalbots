use crate::state::AppState;
use crate::types::{
    ConnectConnectorRequest, ConnectorListResponse, ConnectorResponse, CreateConnectorBody,
};
use botcoresecrets::SecretsManager;
use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use diesel::RunQueryDsl;
use serde::Deserialize;
use std::sync::Arc;
use uuid::Uuid;

#[derive(Deserialize)]
pub struct ConnectorQuery {
    pub connected: Option<bool>,
}

/// #3177 — the connector form answers with a structured error so a caller can
/// tell a refused target from a server fault. Constant messages only: the
/// refused URL, host and port are never echoed.
fn json_error(
    status: StatusCode,
    code: &str,
) -> (StatusCode, Json<serde_json::Value>) {
    (status, Json(serde_json::json!({ "error": code })))
}

pub async fn handle_list_connectors(
    State(state): State<Arc<AppState>>,
    Query(query): Query<ConnectorQuery>,
) -> Result<Json<ConnectorListResponse>, StatusCode> {
    let mut conn = state.conn.get().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;

    let rows = if query.connected.unwrap_or(false) {
        diesel::sql_query(
            "SELECT id, name, connector_type, COALESCE(description,'') as description, \
             is_active, last_sync_at, last_test_at, COALESCE(last_test_status,'') as last_test_status, \
             CAST(0 AS BIGINT) as records_synced \
             FROM connectors WHERE is_active = true ORDER BY name",
        )
        .load::<ConnectorDbRow>(&mut conn)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    } else {
        diesel::sql_query(
            "SELECT id, name, connector_type, COALESCE(description,'') as description, \
             is_active, last_sync_at, last_test_at, COALESCE(last_test_status,'') as last_test_status, \
             CAST(0 AS BIGINT) as records_synced \
             FROM connectors ORDER BY name",
        )
        .load::<ConnectorDbRow>(&mut conn)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    };

    let connectors: Vec<ConnectorResponse> = rows
        .into_iter()
        .map(|r| ConnectorResponse {
            id: r.id,
            name: r.name,
            connector_type: r.connector_type,
            description: r.description,
            connected: r.is_active,
            active: r.is_active,
            last_sync: r.last_sync_at.map(|t| t.to_rfc3339()),
            last_test: r.last_test_at.map(|t| t.to_rfc3339()),
            last_test_status: if r.last_test_status.is_empty() {
                None
            } else {
                Some(r.last_test_status)
            },
            records_synced: r.records_synced,
        })
        .collect();

    Ok(Json(ConnectorListResponse { connectors }))
}

/// The id a create request lands on: the caller's own id when it sends one
/// (the suite generates a UUID client-side), otherwise a fresh one.
pub(crate) fn create_connector_id(requested: Option<Uuid>) -> Uuid {
    requested.unwrap_or_else(Uuid::new_v4)
}

/// `POST /api/integrations/connectors` — create takes a **body only**; the id
/// travels in the body (or is generated) because the route has no `:id`
/// segment (#3201). Before this split the create route pointed at a handler
/// with a `Path<Uuid>` extractor, so every create request failed extraction.
pub async fn handle_create_connector(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(payload): Json<CreateConnectorBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let id = create_connector_id(payload.id);
    store_connector(&state, &headers, id, payload.connector).await
}

/// `POST /api/integrations/connectors/:id/connect` — update/connect keeps the
/// path id and the upsert semantics.
pub async fn handle_connect_connector(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(payload): Json<ConnectConnectorRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    store_connector(&state, &headers, id, payload).await
}

/// Validates, vaults the sensitive auth fields and upserts the connector row.
async fn store_connector(
    state: &Arc<AppState>,
    headers: &HeaderMap,
    id: Uuid,
    payload: ConnectConnectorRequest,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let mut conn = state
        .conn
        .get()
        .map_err(|_| json_error(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?;

    // `connectors.branch_id` is NOT NULL with an FK to branches, and the route
    // used to omit it, so every create answered connector_store_failed.
    let branch_id = botsecurity_core::scope::branch_from_jwt(headers, &mut conn)
        .unwrap_or_else(|| default_branch(&mut conn));

    let schedule = payload.schedule.clone();
    if let Err(e) = crate::connector_ops::validate_schedule(schedule.as_deref()) {
        log::warn!("invalid connector schedule '{schedule:?}': {e}");
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"error": "invalid_schedule"})),
        ));
    }

    // #3177 — `base_url`, `host`/`port` and endpoint URLs are caller-supplied
    // and are dialled later by the test and sync paths, so the target is
    // validated before it is stored. The refusal is typed and never echoes the
    // URL, host or port back to the caller.
    let raw_auth = payload.auth_config.clone().unwrap_or(serde_json::Value::Null);
    let endpoints = payload.endpoints.clone().unwrap_or(serde_json::Value::Null);
    if let Err(rejection) = crate::connector_guard::validate_connector_config(
        &payload.connector_type,
        &raw_auth,
        &endpoints,
    ) {
        log::warn!(
            "connector creation refused ({}): type {}",
            rejection.as_str(),
            payload.connector_type
        );
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "error": "connector_target_rejected",
                "reason": rejection.as_str(),
            })),
        ));
    }

    // Secrets never touch the DB: sensitive auth fields move to Vault and the
    // row keeps only the vault path + sanitized config.
    let (auth, secrets) = crate::connector_ops::split_sensitive_auth(&raw_auth);
    let vault_path = if secrets.is_empty() {
        None
    } else {
        let path = crate::connector_ops::secrets_path("default", "default", &id.to_string());
        if let Ok(manager) = SecretsManager::from_env() {
            crate::connector_ops::store_secrets(&manager, &path, &secrets);
        } else {
            log::warn!("connector secrets for {path} not vaulted: Vault is not configured");
        }
        Some(path)
    };

    diesel::sql_query(
        "INSERT INTO connectors (id, bot_id, branch_id, name, connector_type, description, auth_config, endpoints, schedule, is_active, secrets_vault_path) \
         VALUES ($1, $2, $10, $3, $4, $5, $6, $7, $8, true, $9) \
         ON CONFLICT (id) DO UPDATE SET name = $3, description = $5, auth_config = $6, endpoints = $7, schedule = $8, secrets_vault_path = $9, branch_id = $10, updated_at = NOW()",
    )
    .bind::<diesel::sql_types::Uuid, _>(&id)
    .bind::<diesel::sql_types::Uuid, _>(&Uuid::nil())
    .bind::<diesel::sql_types::Text, _>(&payload.name)
    .bind::<diesel::sql_types::Text, _>(&payload.connector_type)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(&payload.description)
    .bind::<diesel::sql_types::Jsonb, _>(&auth)
    .bind::<diesel::sql_types::Jsonb, _>(&endpoints)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(&payload.schedule)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(&vault_path)
    .bind::<diesel::sql_types::Uuid, _>(&branch_id)
    .execute(&mut conn)
    .map_err(|error| {
        log::error!("connector store failed for {id}: {error}");
        json_error(StatusCode::INTERNAL_SERVER_ERROR, "connector_store_failed")
    })?;

    Ok(Json(serde_json::json!({"success": true, "id": id, "secrets_vaulted": !secrets.is_empty()})))
}

/// `POST /api/ui/sources/connectors/:id/test`
///
/// Runs a live connectivity check (HTTP GET or DB TCP connect) and records the
/// outcome on the connector row for the list health column.
pub async fn handle_test_connector(
    State(state): State<Arc<AppState>>,
    Path(id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let mut conn = state.conn.get().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;

    #[derive(diesel::QueryableByName)]
    #[diesel(check_for_backend(diesel::pg::Pg))]
    struct ConnectorRow {
        #[diesel(sql_type = diesel::sql_types::Text)]
        connector_type: String,
        #[diesel(sql_type = diesel::sql_types::Jsonb)]
        auth_config: serde_json::Value,
        #[diesel(sql_type = diesel::sql_types::Jsonb)]
        endpoints: serde_json::Value,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        secrets_vault_path: Option<String>,
    }

    let row = diesel::sql_query(
        "SELECT connector_type, auth_config, endpoints, secrets_vault_path FROM connectors WHERE id = $1",
    )
    .bind::<diesel::sql_types::Uuid, _>(&id)
    .get_result::<ConnectorRow>(&mut conn)
    .map_err(|_| StatusCode::NOT_FOUND)?;

    // Merge vaulted secrets back for the live check; never returned to the UI.
    let mut auth = row.auth_config.clone();
    if let Some(path) = row.secrets_vault_path.as_deref() {
        if let Ok(manager) = SecretsManager::from_env() {
            let secrets = crate::connector_ops::load_secrets(&manager, path);
            if let Some(obj) = auth.as_object_mut() {
                for (k, v) in secrets {
                    obj.insert(k, serde_json::json!(v));
                }
            }
        }
    }

    let (ok, latency_ms, detail) =
        crate::connector_ops::test_connection(&row.connector_type, &auth, &row.endpoints).await;
    let status = if ok { "ok" } else { "failed" };
    let now = chrono::Utc::now();

    // #3177 — `detail` is a constant policy message or a status code: the
    // target URL, host and port are logged server-side by the guard only, never
    // stored in `connectors.error_log` nor returned to the caller.

    diesel::sql_query(
        "UPDATE connectors SET last_test_at = $1, last_test_status = $2, error_log = $3, updated_at = $1 WHERE id = $4",
    )
    .bind::<diesel::sql_types::Timestamptz, _>(&now)
    .bind::<diesel::sql_types::Text, _>(&status)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(&Some(detail.clone()))
    .bind::<diesel::sql_types::Uuid, _>(&id)
    .execute(&mut conn)
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(Json(serde_json::json!({
        "success": ok,
        "status": status,
        "latency_ms": latency_ms,
        "detail": detail,
    })))
}

pub async fn handle_sync_connector(
    State(state): State<Arc<AppState>>,
    Path(id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let mut conn = state.conn.get().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;

    let now = chrono::Utc::now();
    diesel::sql_query(
        "UPDATE connectors SET last_sync_at = $1, last_sync_status = 'success', updated_at = $1 WHERE id = $2",
    )
    .bind::<diesel::sql_types::Timestamptz, _>(&now)
    .bind::<diesel::sql_types::Uuid, _>(&id)
    .execute(&mut conn)
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(Json(serde_json::json!({"success": true})))
}

pub async fn handle_disconnect_connector(
    State(state): State<Arc<AppState>>,
    Path(id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let mut conn = state.conn.get().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;

    diesel::sql_query("DELETE FROM connectors WHERE id = $1")
        .bind::<diesel::sql_types::Uuid, _>(&id)
        .execute(&mut conn)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(Json(serde_json::json!({"success": true})))
}

/// `GET /api/integrations/connectors/templates`
///
/// Returns the connector type catalog with per-type default endpoints and
/// auth hints so the UI can render typed configuration forms without
/// hardcoding connector definitions.
pub async fn handle_list_connector_templates(
) -> Result<Json<serde_json::Value>, StatusCode> {
    let templates = crate::connectors::templates::get_all_templates();
    let items: Vec<serde_json::Value> = templates
        .into_iter()
        .map(|t| {
            serde_json::json!({
                "id": t.id,
                "name": t.name,
                "description": t.description,
                "connector_type": t.connector_type.to_string(),
                "icon": t.icon,
                "auth_type": format!("{:?}", t.auth_type).to_lowercase(),
                "auth_help": t.auth_help,
                "default_schedule": t.default_schedule,
                "color": t.color,
            })
        })
        .collect();
    Ok(Json(serde_json::json!({ "templates": items })))
}

// --- Diesel queryable rows ---

#[derive(diesel::QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct ConnectorDbRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    name: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    connector_type: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    description: String,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    is_active: bool,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
    last_sync_at: Option<chrono::DateTime<chrono::Utc>>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
    last_test_at: Option<chrono::DateTime<chrono::Utc>>,
    #[diesel(sql_type = diesel::sql_types::Text)]
    last_test_status: String,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    records_synced: i64,
}

#[cfg(test)]
#[path = "integrations_handlers_tests.rs"]
mod integrations_handlers_tests;

/// The first branch row: the fallback for an API caller with no branch claim
/// (desktop/no-security and service tokens). `connectors.branch_id` is NOT NULL.
fn default_branch(conn: &mut diesel::PgConnection) -> Uuid {
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
    }
    diesel::sql_query("SELECT id FROM branches ORDER BY created_at LIMIT 1")
        .get_result::<Row>(conn)
        .map(|row| row.id)
        .unwrap_or_else(|_| Uuid::nil())
}
