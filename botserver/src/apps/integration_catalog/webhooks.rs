//! JSON management for webhook endpoints and their delivery log.
//!
//! The signing secret lives in Vault at
//! `secret/gbo/settings/webhooks/{id}` and is shown once at creation. Rows are
//! scoped to the signed-in user (`webhooks.user_id`), matching the existing
//! settings contract. The app calls the existing
//! `POST /api/user/webhooks/{id}/test` route to enqueue a signed test delivery
//! and then reads its receipt from this module's deliveries endpoint.

use std::collections::HashMap;

use axum::extract::{Extension, Json, Path};
use axum::http::StatusCode;
use botcoresecrets::manager::SecretsManager;
use botsecurity::auth::AuthenticatedUser;
use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::sql_types::{Bool, Int4, Jsonb, Nullable, Text, Timestamptz, Uuid as SqlUuid};
use serde_json::{json, Value};
use uuid::Uuid;

use super::app_scope::{api_error, connection, db_pool, storage_error, ApiError};

#[derive(Debug, QueryableByName)]
struct WebhookRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = Text)]
    url: String,
    #[diesel(sql_type = Jsonb)]
    events: Value,
    #[diesel(sql_type = Bool)]
    is_active: bool,
    #[diesel(sql_type = Timestamptz)]
    created_at: DateTime<Utc>,
    #[diesel(sql_type = Timestamptz)]
    updated_at: DateTime<Utc>,
}

impl WebhookRow {
    fn as_json(&self) -> Value {
        json!({
            "id": self.id,
            "url": self.url,
            "events": self.events,
            "is_active": self.is_active,
            "status": if self.is_active { "active" } else { "disabled" },
            "created_at": self.created_at.to_rfc3339(),
            "updated_at": self.updated_at.to_rfc3339(),
        })
    }
}

#[derive(Debug, QueryableByName)]
struct DeliveryRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = Text)]
    event: String,
    #[diesel(sql_type = Text)]
    status: String,
    #[diesel(sql_type = Nullable<Int4>)]
    response_code: Option<i32>,
    #[diesel(sql_type = Int4)]
    attempt: i32,
    #[diesel(sql_type = Int4)]
    max_attempts: i32,
    #[diesel(sql_type = Nullable<Text>)]
    error: Option<String>,
    #[diesel(sql_type = Timestamptz)]
    created_at: DateTime<Utc>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    completed_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    next_retry_at: Option<DateTime<Utc>>,
}

impl DeliveryRow {
    fn as_json(&self) -> Value {
        json!({
            "id": self.id,
            "event": self.event,
            "status": self.status,
            "response_code": self.response_code,
            "attempt": self.attempt,
            "max_attempts": self.max_attempts,
            "error": self.error,
            "created_at": self.created_at.to_rfc3339(),
            "completed_at": self.completed_at.map(|time| time.to_rfc3339()),
            "next_retry_at": self.next_retry_at.map(|time| time.to_rfc3339()),
        })
    }
}

const SELECT: &str = "SELECT id, url, events, is_active, created_at, updated_at FROM webhooks";

fn parse_events(raw: Option<&Value>) -> Value {
    let mut events = Vec::new();
    match raw {
        Some(Value::String(text)) => {
            for part in text.split(',') {
                let value = part.trim();
                if !value.is_empty() && !events.iter().any(|entry| entry == value) {
                    events.push(value.to_string());
                }
            }
        }
        Some(Value::Array(items)) => {
            for item in items {
                if let Some(text) = item.as_str() {
                    let value = text.trim();
                    if !value.is_empty() && !events.iter().any(|entry| entry == value) {
                        events.push(value.to_string());
                    }
                }
            }
        }
        _ => {}
    }
    if events.is_empty() {
        events.push("*".to_string());
    }
    json!(events)
}

fn generate_secret() -> String {
    format!(
        "whsec_{}{}",
        Uuid::new_v4().simple(),
        Uuid::new_v4().simple()
    )
}

fn parse_uuid(raw: &str, code: &str, message: &str) -> Result<Uuid, ApiError> {
    Uuid::parse_str(raw).map_err(|_| api_error(StatusCode::BAD_REQUEST, code, message))
}

fn load_by_id(conn: &mut PgConnection, user_id: Uuid, id: Uuid) -> Result<Option<WebhookRow>, ApiError> {
    diesel::sql_query(format!("{SELECT} WHERE id = $1 AND user_id = $2"))
        .bind::<SqlUuid, _>(id)
        .bind::<SqlUuid, _>(user_id)
        .get_result::<WebhookRow>(conn)
        .optional()
        .map_err(|error| storage_error("webhook lookup", &error.to_string()))
}

fn owned(conn: &mut PgConnection, user_id: Uuid, id: Uuid) -> Result<bool, ApiError> {
    #[derive(diesel::QueryableByName)]
    struct CountRow {
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        owned: i64,
    }
    let row = diesel::sql_query(
        "SELECT COUNT(*)::bigint AS owned FROM webhooks WHERE id = $1 AND user_id = $2",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(user_id)
    .get_result::<CountRow>(conn)
    .map_err(|error| storage_error("webhook ownership check", &error.to_string()))?;
    Ok(row.owned > 0)
}

pub(super) async fn list(
    Extension(user): Extension<AuthenticatedUser>,
) -> Result<Json<Value>, ApiError> {
    let pool = db_pool()?;
    let mut conn = connection(pool)?;
    let rows = diesel::sql_query(format!("{SELECT} WHERE user_id = $1 ORDER BY created_at DESC"))
        .bind::<SqlUuid, _>(user.user_id)
        .load::<WebhookRow>(&mut conn)
        .map_err(|error| storage_error("webhook list", &error.to_string()))?;
    Ok(Json(json!({
        "items": rows.iter().map(WebhookRow::as_json).collect::<Vec<_>>(),
    })))
}

pub(super) async fn create(
    Extension(user): Extension<AuthenticatedUser>,
    Json(body): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    let url = body
        .get("url")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    if let Err(message) = botsettings::webhook_delivery::validate_webhook_url(url) {
        return Err(api_error(StatusCode::BAD_REQUEST, "invalid_webhook_url", message));
    }
    let events = parse_events(body.get("events"));
    let id = Uuid::new_v4();
    let vault_path = botsettings::webhook_delivery::webhook_vault_path(id);
    let secret = generate_secret();
    if let Ok(manager) = SecretsManager::get() {
        if manager.is_enabled() {
            let mut fields = HashMap::new();
            fields.insert("secret".to_string(), secret.clone());
            if let Err(error) = manager.put_secret(&vault_path, fields).await {
                log::error!("integrations app webhook vault write failed for {id}: {error}");
                return Err(api_error(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "vault_unavailable",
                    "The webhook signing secret could not be stored right now.",
                ));
            }
        } else {
            log::warn!("integrations app webhook {id} stored without a signing secret: Vault disabled");
        }
    } else {
        log::warn!("integrations app webhook {id} stored without a signing secret: Vault unavailable");
    }
    let events_text = events.to_string();
    let pool = db_pool()?;
    let insert_result = {
        let mut conn = connection(pool)?;
        diesel::sql_query(
            "INSERT INTO webhooks \
             (id, user_id, url, events, is_active, secret_vault_path, created_at, updated_at) \
             VALUES ($1, $2, $3, $4::jsonb, true, $5, NOW(), NOW())",
        )
        .bind::<SqlUuid, _>(id)
        .bind::<SqlUuid, _>(user.user_id)
        .bind::<Text, _>(url)
        .bind::<Text, _>(events_text)
        .bind::<Text, _>(&vault_path)
        .execute(&mut conn)
    };
    if let Err(error) = insert_result {
        if let Ok(manager) = SecretsManager::get() {
            if manager.is_enabled() {
                let _ = manager.delete_secret(&vault_path).await;
            }
        }
        return Err(storage_error("webhook create", &error.to_string()));
    }
    let row = {
        let mut conn = connection(pool)?;
        load_by_id(&mut conn, user.user_id, id)?
            .ok_or_else(|| api_error(StatusCode::NOT_FOUND, "not_found", "Webhook was not stored."))?
    };
    Ok(Json(json!({
        "webhook": row.as_json(),
        "secret": secret,
        "notice": "Copy the signing secret now; it is shown only once.",
    })))
}

pub(super) async fn delete(
    Extension(user): Extension<AuthenticatedUser>,
    Path(webhook_id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let id = parse_uuid(
        &webhook_id,
        "invalid_webhook_id",
        "The webhook id is not valid.",
    )?;
    let pool = db_pool()?;
    {
        let mut conn = connection(pool)?;
        let affected = diesel::sql_query("DELETE FROM webhooks WHERE id = $1 AND user_id = $2")
            .bind::<SqlUuid, _>(id)
            .bind::<SqlUuid, _>(user.user_id)
            .execute(&mut conn)
            .map_err(|error| storage_error("webhook delete", &error.to_string()))?;
        if affected == 0 {
            return Err(api_error(
                StatusCode::NOT_FOUND,
                "webhook_not_found",
                "Webhook not found.",
            ));
        }
    }
    if let Ok(manager) = SecretsManager::get() {
        if manager.is_enabled() {
            let path = botsettings::webhook_delivery::webhook_vault_path(id);
            if let Err(error) = manager.delete_secret(&path).await {
                log::warn!("integrations app webhook {id} vault cleanup failed: {error}");
            }
        }
    }
    Ok(Json(json!({ "id": id, "deleted": true })))
}

pub(super) async fn deliveries(
    Extension(user): Extension<AuthenticatedUser>,
    Path(webhook_id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let id = parse_uuid(
        &webhook_id,
        "invalid_webhook_id",
        "The webhook id is not valid.",
    )?;
    let pool = db_pool()?;
    let mut conn = connection(pool)?;
    if !owned(&mut conn, user.user_id, id)? {
        return Err(api_error(
            StatusCode::NOT_FOUND,
            "webhook_not_found",
            "Webhook not found.",
        ));
    }
    let rows = diesel::sql_query(
        "SELECT id, event, status, response_code, attempt, max_attempts, error, \
         created_at, completed_at, next_retry_at \
         FROM webhook_deliveries WHERE webhook_id = $1 \
         ORDER BY created_at DESC LIMIT 50",
    )
    .bind::<SqlUuid, _>(id)
    .load::<DeliveryRow>(&mut conn)
    .map_err(|error| storage_error("webhook deliveries", &error.to_string()))?;
    Ok(Json(json!({
        "webhook_id": id,
        "items": rows.iter().map(DeliveryRow::as_json).collect::<Vec<_>>(),
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_parse_strings_arrays_and_default_to_wildcard() {
        assert_eq!(parse_events(None), json!(["*"]));
        assert_eq!(parse_events(Some(&json!(""))), json!(["*"]));
        assert_eq!(
            parse_events(Some(&json!("test, sync.completed, test"))),
            json!(["test", "sync.completed"])
        );
        assert_eq!(
            parse_events(Some(&json!(["action.invoked", " "]))),
            json!(["action.invoked"])
        );
    }

    #[test]
    fn webhook_secret_is_prefixed_and_unique() {
        let first = generate_secret();
        let second = generate_secret();
        assert!(first.starts_with("whsec_"));
        assert_eq!(first.len(), "whsec_".len() + 64);
        assert_ne!(first, second);
    }
}
