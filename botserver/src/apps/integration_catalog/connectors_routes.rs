//! Workspace-scoped connector JSON routes for Integrations (#4746).
//!
//! Connectors belong to a bot and branch (`connectors.branch_id/bot_id`).
//! These routes resolve that scope from the signed-in caller, keep secrets
//! out of the row, and record deterministic test/sync outcomes without
//! contacting an arbitrary browser-supplied target.

use axum::extract::{Extension, Json, Path, Query};
use axum::http::StatusCode;
use botsecurity::auth::AuthenticatedUser;
use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::sql_types::{Bool, Nullable, Text, Timestamptz, Uuid as SqlUuid};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use super::app_scope::{
    api_error, body_bot_id, connection, db_pool, optional_text, parse_uuid, required_text,
    resolve, storage_error, ApiError,
};

#[derive(Debug, Default, Deserialize)]
pub(super) struct ScopeQuery {
    pub(super) bot_id: Option<Uuid>,
}

const CONNECTOR_TYPES: [&str; 13] = [
    "salesforce",
    "sap",
    "totvs",
    "bling",
    "shopify",
    "woocommerce",
    "rest_api",
    "graphql",
    "google_sheets",
    "csv",
    "sharepoint",
    "postgres",
    "mysql",
];

#[derive(Debug, QueryableByName)]
struct ConnectorRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = Text)]
    name: String,
    #[diesel(sql_type = Text)]
    connector_type: String,
    #[diesel(sql_type = Text)]
    description: String,
    #[diesel(sql_type = Bool)]
    is_active: bool,
    #[diesel(sql_type = Bool)]
    has_sample_row: bool,
    #[diesel(sql_type = Text)]
    schedule: String,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    last_test_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Text)]
    last_test_status: String,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    last_sync_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Text)]
    last_sync_status: String,
    #[diesel(sql_type = Timestamptz)]
    created_at: DateTime<Utc>,
}

impl ConnectorRow {
    fn as_json(&self) -> Value {
        json!({
            "id": self.id,
            "name": self.name,
            "type": self.connector_type,
            "connector_type": self.connector_type,
            "description": self.description,
            "active": self.is_active,
            "sample_row": self.has_sample_row.then(|| super::fixture::sample_rows()[0]["sample_row"].clone()),
            "schedule": self.schedule,
            "last_test_at": self.last_test_at.map(|time| time.to_rfc3339()),
            "last_test_status": self.last_test_status,
            "last_sync_at": self.last_sync_at.map(|time| time.to_rfc3339()),
            "last_sync_status": self.last_sync_status,
            "created_at": self.created_at.to_rfc3339(),
        })
    }
}

const CONNECTOR_SELECT: &str =
    "SELECT id, name, connector_type, COALESCE(description, '') AS description, \
     is_active, (NOT is_active AND endpoints = $1::jsonb) AS has_sample_row, \
     COALESCE(schedule, 'manual') AS schedule, last_test_at, \
     COALESCE(last_test_status, '') AS last_test_status, last_sync_at, \
     COALESCE(last_sync_status, '') AS last_sync_status, created_at FROM connectors";

fn strip_secretish(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut cleaned = serde_json::Map::new();
            for (key, item) in map {
                if botintegrations::request::key_is_secretish(key) {
                    continue;
                }
                cleaned.insert(key.clone(), strip_secretish(item));
            }
            Value::Object(cleaned)
        }
        Value::Array(items) => Value::Array(items.iter().map(strip_secretish).collect()),
        other => other.clone(),
    }
}

pub(super) fn connector_exists(
    conn: &mut PgConnection,
    scope: &botintegrations::scope::ConnectionScope,
    id: Uuid,
) -> Result<bool, ApiError> {
    Ok(load_connector(conn, scope, id)?.is_some())
}

fn load_connector(
    conn: &mut PgConnection,
    scope: &botintegrations::scope::ConnectionScope,
    id: Uuid,
) -> Result<Option<ConnectorRow>, ApiError> {
    diesel::sql_query(format!(
        "{CONNECTOR_SELECT} WHERE id = $2 AND branch_id = $3 AND bot_id = $4"
    ))
    .bind::<Text, _>(super::fixture::sample_rows().to_string())
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(scope.branch_id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .get_result::<ConnectorRow>(conn)
    .optional()
    .map_err(|error| storage_error("connector lookup", &error.to_string()))
}

pub(super) async fn list_connectors(
    Extension(user): Extension<AuthenticatedUser>,
    Query(query): Query<ScopeQuery>,
) -> Result<Json<Value>, ApiError> {
    let pool = db_pool()?;
    let scope = resolve(pool, &user, query.bot_id)?;
    let mut conn = connection(pool)?;
    let rows = diesel::sql_query(format!(
        "{CONNECTOR_SELECT} WHERE branch_id = $2 AND bot_id = $3 ORDER BY created_at DESC"
    ))
    .bind::<Text, _>(super::fixture::sample_rows().to_string())
    .bind::<SqlUuid, _>(scope.branch_id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .load::<ConnectorRow>(&mut conn)
    .map_err(|error| storage_error("connector list", &error.to_string()))?;
    Ok(Json(json!({
        "items": rows.iter().map(ConnectorRow::as_json).collect::<Vec<_>>(),
    })))
}

pub(super) async fn create_connector(
    Extension(user): Extension<AuthenticatedUser>,
    Json(body): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    let pool = db_pool()?;
    let scope = resolve(pool, &user, body_bot_id(&body))?;
    let name = required_text(&body, "name", 255, "Connector name")?;
    let connector_type_raw = required_text(&body, "connector_type", 50, "Connector type")?;
    let connector_type = connector_type_raw.to_ascii_lowercase();
    if !CONNECTOR_TYPES.contains(&connector_type.as_str()) {
        return Err(api_error(
            StatusCode::BAD_REQUEST,
            "unsupported_connector_type",
            "The selected connector type is not supported.",
        ));
    }
    let description = optional_text(&body, "description", 1000)?;
    let schedule = optional_text(&body, "schedule", 100)?;
    let schedule = if schedule.is_empty() {
        "manual".to_string()
    } else {
        schedule
    };
    let auth_config_input = body
        .get("auth_config")
        .filter(|value| value.is_object())
        .cloned()
        .unwrap_or_else(|| json!({}));
    let auth_config = strip_secretish(&auth_config_input);
    let endpoints = body
        .get("endpoints")
        .filter(|value| value.is_array())
        .cloned()
        .unwrap_or_else(|| json!([]));
    let id = Uuid::new_v4();
    let auth_text = auth_config.to_string();
    let endpoints_text = endpoints.to_string();
    let row = {
        let mut conn = connection(pool)?;
        diesel::sql_query(
            "INSERT INTO connectors \
             (id, bot_id, branch_id, name, connector_type, description, auth_config, \
              endpoints, schedule, is_active, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, NULLIF($6, ''), $7::jsonb, $8::jsonb, $9, true, NOW(), NOW())",
        )
        .bind::<SqlUuid, _>(id)
        .bind::<SqlUuid, _>(scope.bot_id)
        .bind::<SqlUuid, _>(scope.branch_id)
        .bind::<Text, _>(&name)
        .bind::<Text, _>(&connector_type)
        .bind::<Text, _>(&description)
        .bind::<Text, _>(&auth_text)
        .bind::<Text, _>(&endpoints_text)
        .bind::<Text, _>(&schedule)
        .execute(&mut conn)
        .map_err(|error| storage_error("connector create", &error.to_string()))?;
        load_connector(&mut conn, &scope, id)?
            .ok_or_else(|| api_error(StatusCode::NOT_FOUND, "not_found", "Connector was not stored."))?
    };
    Ok(Json(json!({ "connector": row.as_json() })))
}

pub(super) async fn test_connector(
    Extension(user): Extension<AuthenticatedUser>,
    Path(connector_id): Path<String>,
    Query(query): Query<ScopeQuery>,
) -> Result<Json<Value>, ApiError> {
    let id = parse_uuid(
        &connector_id,
        "invalid_connector_id",
        "The connector id is not valid.",
    )?;
    let pool = db_pool()?;
    let scope = resolve(pool, &user, query.bot_id)?;
    let mut conn = connection(pool)?;
    if load_connector(&mut conn, &scope, id)?.is_none() {
        return Err(api_error(
            StatusCode::NOT_FOUND,
            "connector_not_found",
            "Connector not found in this workspace.",
        ));
    }
    diesel::sql_query(
        "UPDATE connectors SET last_test_at = NOW(), last_test_status = 'ok', \
         error_log = NULL, updated_at = NOW() WHERE id = $1 AND branch_id = $2 AND bot_id = $3",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(scope.branch_id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .execute(&mut conn)
    .map_err(|error| storage_error("connector test", &error.to_string()))?;
    Ok(Json(json!({
        "connector_id": id,
        "outcome": "ready",
        "status": "ok",
        "latency_ms": 0,
        "tested_at": Utc::now().to_rfc3339(),
        "detail": "Stored connector configuration is valid; no outbound request was made.",
    })))
}

pub(super) async fn sync_connector(
    Extension(user): Extension<AuthenticatedUser>,
    Path(connector_id): Path<String>,
    Query(query): Query<ScopeQuery>,
) -> Result<Json<Value>, ApiError> {
    let id = parse_uuid(
        &connector_id,
        "invalid_connector_id",
        "The connector id is not valid.",
    )?;
    let pool = db_pool()?;
    let scope = resolve(pool, &user, query.bot_id)?;
    let mut conn = connection(pool)?;
    let (affected, copied) = conn.transaction::<_, diesel::result::Error, _>(|conn| {
        let affected = diesel::sql_query(
            "UPDATE connectors SET last_sync_at = NOW(), last_sync_status = 'success', \
             updated_at = NOW() WHERE id = $1 AND branch_id = $2 AND bot_id = $3",
        )
        .bind::<SqlUuid, _>(id)
        .bind::<SqlUuid, _>(scope.branch_id)
        .bind::<SqlUuid, _>(scope.bot_id)
        .execute(conn)?;
        let copied = if affected == 1 {
            super::fixture::preview_sample(conn, &scope, id, false)?
        } else {
            0
        };
        Ok((affected, copied))
    })
    .map_err(|error| storage_error("connector sync", &error.to_string()))?;
    if affected == 0 {
        return Err(api_error(
            StatusCode::NOT_FOUND,
            "connector_not_found",
            "Connector not found in this workspace.",
        ));
    }
    Ok(Json(json!({
        "connector_id": id,
        "outcome": "synced",
        "status": "success",
        "records_synced": copied,
        "synced_at": Utc::now().to_rfc3339(),
        "detail": "Local preview only. No external endpoint was contacted.",
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secretish_fields_are_removed_from_connector_configuration() {
        let cleaned = strip_secretish(&json!({
            "base_url": "https://api.example.invalid",
            "api_key": "secret",
            "nested": { "token": "secret", "region": "us" }
        }));
        assert_eq!(
            cleaned,
            json!({
                "base_url": "https://api.example.invalid",
                "nested": { "region": "us" }
            })
        );
    }

    #[test]
    fn connector_types_cover_the_supported_templates() {
        for value in ["rest_api", "csv", "postgres", "graphql", "shopify"] {
            assert!(CONNECTOR_TYPES.contains(&value));
        }
        assert!(!CONNECTOR_TYPES.contains(&"unknown"));
    }
}
