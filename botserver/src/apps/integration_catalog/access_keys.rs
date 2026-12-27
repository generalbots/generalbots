//! JSON management for personal API keys in the Integrations app.
//!
//! Mirrors the existing `/api/user/api-keys` lifecycle (hashed secret, shown
//! once, scopes restricted to `user`, optional expiry) so the app can render
//! structured rows instead of the settings HTML fragment. The tables are
//! user-scoped by schema (`api_keys.user_id`); the handler always filters by
//! the signed-in caller and never accepts a target user id from the request.

use axum::extract::{Extension, Json, Path};
use axum::http::StatusCode;
use botsecurity::auth::AuthenticatedUser;
use chrono::{DateTime, Duration, Utc};
use diesel::prelude::*;
use diesel::sql_types::{Bool, Jsonb, Nullable, Text, Timestamptz, Uuid as SqlUuid};
use serde_json::{json, Value};
use uuid::Uuid;

use super::app_scope::{api_error, connection, db_pool, storage_error, ApiError};

#[derive(Debug, QueryableByName)]
struct ApiKeyRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = Text)]
    name: String,
    #[diesel(sql_type = Text)]
    key_prefix: String,
    #[diesel(sql_type = Jsonb)]
    scopes: Value,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    expires_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    last_used_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Bool)]
    is_active: bool,
    #[diesel(sql_type = Timestamptz)]
    created_at: DateTime<Utc>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    revoked_at: Option<DateTime<Utc>>,
}

impl ApiKeyRow {
    fn as_json(&self) -> Value {
        let status = if !self.is_active {
            "revoked"
        } else if self
            .expires_at
            .is_some_and(|expires_at| expires_at <= Utc::now())
        {
            "expired"
        } else {
            "active"
        };
        json!({
            "id": self.id,
            "name": self.name,
            "key_prefix": self.key_prefix,
            "scopes": self.scopes,
            "status": status,
            "is_active": self.is_active,
            "expires_at": self.expires_at.map(|time| time.to_rfc3339()),
            "last_used_at": self.last_used_at.map(|time| time.to_rfc3339()),
            "revoked_at": self.revoked_at.map(|time| time.to_rfc3339()),
            "created_at": self.created_at.to_rfc3339(),
        })
    }
}

const SELECT: &str = "SELECT id, name, key_prefix, scopes, expires_at, last_used_at, \
    is_active, created_at, revoked_at FROM api_keys";

fn generate_secret() -> String {
    format!(
        "gb_{}{}",
        Uuid::new_v4().simple(),
        Uuid::new_v4().simple()
    )
}

fn display_prefix(secret: &str) -> String {
    secret.chars().take(12).collect()
}

fn parse_scopes(raw: Option<&Value>) -> Value {
    // Personal keys are low-privilege by definition; unknown or admin-like
    // values are dropped instead of stored verbatim.
    let mut scopes = Vec::new();
    match raw {
        Some(Value::String(text)) => {
            for part in text.split(',') {
                let value = part.trim().to_ascii_lowercase();
                if value == "user" && !scopes.contains(&value) {
                    scopes.push(value);
                }
            }
        }
        Some(Value::Array(items)) => {
            for item in items {
                if let Some(text) = item.as_str() {
                    let value = text.trim().to_ascii_lowercase();
                    if value == "user" && !scopes.contains(&value) {
                        scopes.push(value);
                    }
                }
            }
        }
        _ => {}
    }
    if scopes.is_empty() {
        scopes.push("user".to_string());
    }
    json!(scopes)
}

fn parse_expiry(days: Option<i64>) -> Option<DateTime<Utc>> {
    days.filter(|value| *value > 0)
        .map(|value| Utc::now() + Duration::days(value.clamp(1, 3650)))
}

fn load_by_id(conn: &mut PgConnection, user_id: Uuid, id: Uuid) -> Result<Option<ApiKeyRow>, ApiError> {
    diesel::sql_query(format!("{SELECT} WHERE id = $1 AND user_id = $2"))
        .bind::<SqlUuid, _>(id)
        .bind::<SqlUuid, _>(user_id)
        .get_result::<ApiKeyRow>(conn)
        .optional()
        .map_err(|error| storage_error("api key lookup", &error.to_string()))
}

pub(super) async fn list(
    Extension(user): Extension<AuthenticatedUser>,
) -> Result<Json<Value>, ApiError> {
    let pool = db_pool()?;
    let mut conn = connection(pool)?;
    let rows = diesel::sql_query(format!("{SELECT} WHERE user_id = $1 ORDER BY created_at DESC"))
        .bind::<SqlUuid, _>(user.user_id)
        .load::<ApiKeyRow>(&mut conn)
        .map_err(|error| storage_error("api key list", &error.to_string()))?;
    Ok(Json(json!({
        "items": rows.iter().map(ApiKeyRow::as_json).collect::<Vec<_>>(),
    })))
}

pub(super) async fn create(
    Extension(user): Extension<AuthenticatedUser>,
    Json(body): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    let name = body
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("Personal access token");
    if name.is_empty() || name.chars().count() > 120 {
        return Err(api_error(
            StatusCode::BAD_REQUEST,
            "invalid_name",
            "A token name between 1 and 120 characters is required.",
        ));
    }
    let scopes = parse_scopes(body.get("scopes"));
    let expiry = parse_expiry(body.get("expires_in_days").and_then(Value::as_i64));
    let (secret, hash) = {
        let secret = generate_secret();
        let hash = botsettings::settings_credentials::hash_secret(&secret);
        (secret, hash)
    };
    let id = Uuid::new_v4();
    let prefix = display_prefix(&secret);
    let scopes_text = scopes.to_string();
    let pool = db_pool()?;
    let mut conn = connection(pool)?;
    diesel::sql_query(
        "INSERT INTO api_keys \
         (id, user_id, name, key_hash, key_prefix, scopes, expires_at, is_active, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6::jsonb, $7, true, NOW())",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(user.user_id)
    .bind::<Text, _>(name)
    .bind::<Text, _>(&hash)
    .bind::<Text, _>(&prefix)
    .bind::<Text, _>(scopes_text)
    .bind::<Nullable<Timestamptz>, _>(expiry)
    .execute(&mut conn)
    .map_err(|error| storage_error("api key create", &error.to_string()))?;
    let row = load_by_id(&mut conn, user.user_id, id)?
        .ok_or_else(|| api_error(StatusCode::NOT_FOUND, "not_found", "API key was not stored."))?;
    Ok(Json(json!({
        "key": row.as_json(),
        "secret": secret,
        "notice": "Copy this key now; it is shown only once.",
    })))
}

pub(super) async fn revoke(
    Extension(user): Extension<AuthenticatedUser>,
    Path(key_id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let id = Uuid::parse_str(&key_id).map_err(|_| {
        api_error(
            StatusCode::BAD_REQUEST,
            "invalid_key_id",
            "The API key id is not valid.",
        )
    })?;
    let pool = db_pool()?;
    let mut conn = connection(pool)?;
    let affected = diesel::sql_query(
        "UPDATE api_keys SET is_active = false, revoked_at = NOW() \
         WHERE id = $1 AND user_id = $2 AND is_active = true",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(user.user_id)
    .execute(&mut conn)
    .map_err(|error| storage_error("api key revoke", &error.to_string()))?;
    if affected == 0 {
        return Err(api_error(
            StatusCode::NOT_FOUND,
            "key_not_found",
            "API key not found or already revoked.",
        ));
    }
    Ok(Json(json!({ "id": id, "revoked": true })))
}

pub(super) async fn rotate(
    Extension(user): Extension<AuthenticatedUser>,
    Path(key_id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let id = Uuid::parse_str(&key_id).map_err(|_| {
        api_error(
            StatusCode::BAD_REQUEST,
            "invalid_key_id",
            "The API key id is not valid.",
        )
    })?;
    let (secret, hash) = {
        let secret = generate_secret();
        let hash = botsettings::settings_credentials::hash_secret(&secret);
        (secret, hash)
    };
    let prefix = display_prefix(&secret);
    let pool = db_pool()?;
    let mut conn = connection(pool)?;
    let affected = diesel::sql_query(
        "UPDATE api_keys SET key_hash = $1, key_prefix = $2 \
         WHERE id = $3 AND user_id = $4 AND is_active = true",
    )
    .bind::<Text, _>(&hash)
    .bind::<Text, _>(&prefix)
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(user.user_id)
    .execute(&mut conn)
    .map_err(|error| storage_error("api key rotate", &error.to_string()))?;
    if affected == 0 {
        return Err(api_error(
            StatusCode::NOT_FOUND,
            "key_not_found",
            "API key not found or already revoked.",
        ));
    }
    let row = load_by_id(&mut conn, user.user_id, id)?
        .ok_or_else(|| api_error(StatusCode::NOT_FOUND, "not_found", "API key not found."))?;
    Ok(Json(json!({
        "key": row.as_json(),
        "secret": secret,
        "notice": "Copy the rotated key now; it is shown only once.",
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scopes_are_restricted_to_user_and_default_when_missing() {
        assert_eq!(parse_scopes(None), json!(["user"]));
        assert_eq!(parse_scopes(Some(&json!("admin, user"))), json!(["user"]));
        assert_eq!(parse_scopes(Some(&json!(["super_admin"]))), json!(["user"]));
        assert_eq!(parse_scopes(Some(&json!(["user", "user"]))), json!(["user"]));
    }

    #[test]
    fn expiry_rejects_non_positive_values_and_caps_days() {
        assert!(parse_expiry(None).is_none());
        assert!(parse_expiry(Some(0)).is_none());
        assert!(parse_expiry(Some(-5)).is_none());
        assert!(parse_expiry(Some(30)).is_some());
    }

    #[test]
    fn generated_keys_use_public_prefix_and_never_expose_hash_helper() {
        let secret = generate_secret();
        assert!(secret.starts_with("gb_"));
        assert_eq!(display_prefix(&secret).chars().count(), 12);
        assert_eq!(secret.len(), 3 + 64);
        assert_ne!(secret, generate_secret());
    }
}
