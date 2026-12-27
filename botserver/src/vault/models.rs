//! DTOs, validation helpers and audit writes for the Vault app (#3321).

use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::sql_types::{Array, Bool, Jsonb, Nullable, Text, Timestamptz, Uuid as SqlUuid};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use uuid::Uuid;

use botsecurity::auth::AuthenticatedUser;

pub type ApiError = (StatusCode, Json<Value>);

pub const CATEGORIES: &[&str] = &[
    "app",
    "infra",
    "finance",
    "hr",
    "legal",
    "marketing",
    "service",
    "channel",
    "device",
    "document",
    "partner",
    "portal",
    "llm",
    "other",
];

pub const STATUSES: &[&str] = &[
    "active", "archived", "expired", "needs_review", "needs_secret_reentry",
];
pub const SHARE_ROLES: &[&str] = &["viewer", "revealer"];

pub fn error(status: StatusCode, code: &str) -> ApiError {
    let message = match code {
        "vault_unavailable" => "Vault is unavailable",
        "step_up_required" => "A fresh step-up is required",
        "step_up_failed" => "Step-up verification failed",
        "step_up_unavailable" => "Step-up is unavailable for this account",
        "forbidden" => "This action is not allowed",
        "not_found" => "Vault item not found",
        "user_not_found" => "Vault user not found",
        "invalid_request" => "The request is invalid",
        "vault_item_in_use" => {
            "This credential is still referenced by an integration connection. Remove the connection first; the secret stays in Vault"
        }
        _ => "Vault request failed",
    };
    (
        status,
        Json(json!({ "code": code, "error": code, "message": message })),
    )
}

pub fn db_error<E: std::fmt::Display>(cause: E) -> ApiError {
    log::warn!("vault: database error: {cause}");
    error(StatusCode::INTERNAL_SERVER_ERROR, "database_unavailable")
}

pub fn caller_org(user: &AuthenticatedUser) -> Uuid {
    user.organization_id.unwrap_or_else(Uuid::nil)
}

pub fn valid_category(value: &str) -> bool {
    CATEGORIES.contains(&value)
}

pub fn valid_status(value: &str) -> bool {
    STATUSES.contains(&value)
}

pub fn valid_share_role(value: &str) -> bool {
    SHARE_ROLES.contains(&value)
}

pub fn normalize_optional(value: Option<String>) -> Option<String> {
    value.and_then(|text| {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    })
}

pub fn normalize_tags(tags: Option<Vec<String>>) -> Vec<Option<String>> {
    let mut seen = std::collections::HashSet::new();
    tags.unwrap_or_default()
        .into_iter()
        .filter_map(|tag| normalize_optional(Some(tag)))
        .filter(|tag| seen.insert(tag.clone()))
        .map(Some)
        .collect()
}

/// Metadata must never become a second secret store. These names are dropped
/// recursively wherever a caller puts them; real secrets belong in Vault KV.
const SECRET_METADATA_KEYS: &[&str] = &[
    "password",
    "passwd",
    "api_key",
    "apikey",
    "secret",
    "secret_value",
    "private_key",
    "client_secret",
    "access_key",
    "token",
];

fn secret_metadata_key(key: &str) -> bool {
    SECRET_METADATA_KEYS
        .iter()
        .any(|candidate| candidate.eq_ignore_ascii_case(key))
}

fn scrub_metadata_value(value: Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut clean = Map::new();
            for (key, value) in map {
                if !secret_metadata_key(&key) {
                    clean.insert(key, scrub_metadata_value(value));
                }
            }
            Value::Object(clean)
        }
        Value::Array(values) => {
            Value::Array(values.into_iter().map(scrub_metadata_value).collect())
        }
        other => other,
    }
}

pub fn normalize_metadata(value: Option<Value>) -> Value {
    match value {
        Some(Value::Object(map)) => scrub_metadata_value(Value::Object(map)),
        _ => Value::Object(Map::new()),
    }
}

pub fn request_ip(headers: &HeaderMap) -> Option<String> {
    let forwarded = headers
        .get("x-forwarded-for")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(',').next())
        .map(str::trim)
        .filter(|value| !value.is_empty());
    forwarded.map(str::to_string).or_else(|| {
        headers
            .get("x-real-ip")
            .and_then(|value| value.to_str().ok())
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
    })
}

pub fn vault_path_for(item_id: Uuid) -> String {
    format!("gbo/credentials/{item_id}")
}

/// One metadata row. Secret fields are deliberately absent: the list/detail
/// contract is metadata-only, and `vault_path` is never rendered by the UI.
#[derive(Debug, Clone, QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct VaultItem {
    #[diesel(sql_type = SqlUuid)]
    pub id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    pub org_id: Uuid,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    pub branch_id: Option<Uuid>,
    #[diesel(sql_type = SqlUuid)]
    pub owner_user_id: Uuid,
    #[diesel(sql_type = Text)]
    pub owner_username: String,
    #[diesel(sql_type = Text)]
    pub name: String,
    #[diesel(sql_type = Text)]
    pub category: String,
    #[diesel(sql_type = Text)]
    pub environment: String,
    #[diesel(sql_type = Nullable<Text>)]
    pub username: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    pub url: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    pub notes: Option<String>,
    #[diesel(sql_type = Text)]
    pub status: String,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    pub expires_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    pub last_rotated_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    pub credential_version: i64,
    #[diesel(sql_type = Nullable<Array<Nullable<Text>>>)]
    pub tags: Option<Vec<Option<String>>>,
    #[diesel(sql_type = Jsonb)]
    pub metadata: Value,
    #[diesel(sql_type = Text)]
    pub vault_path: String,
    #[diesel(sql_type = Bool)]
    pub secret_present: bool,
    #[diesel(sql_type = Timestamptz)]
    pub created_at: DateTime<Utc>,
    #[diesel(sql_type = Timestamptz)]
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
pub struct VaultItemResponse {
    pub id: Uuid,
    pub name: String,
    pub category: String,
    pub environment: String,
    pub username: Option<String>,
    pub url: Option<String>,
    pub notes: Option<String>,
    pub status: String,
    pub expires_at: Option<DateTime<Utc>>,
    pub last_rotated_at: Option<DateTime<Utc>>,
    pub credential_version: i64,
    pub tags: Vec<String>,
    pub metadata: Value,
    pub secret_present: bool,
    pub reference_count: i64,
    pub owner_user_id: Uuid,
    pub owner_username: String,
    pub can_reveal: bool,
    pub can_manage: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl VaultItem {
    pub fn to_response(&self, can_reveal: bool, can_manage: bool) -> VaultItemResponse {
        let privileged = can_reveal || can_manage;
        VaultItemResponse {
            id: self.id,
            name: self.name.clone(),
            category: self.category.clone(),
            environment: self.environment.clone(),
            username: self.username.clone(),
            url: if privileged { self.url.clone() } else { None },
            notes: if privileged { self.notes.clone() } else { None },
            status: self.status.clone(),
            expires_at: self.expires_at,
            last_rotated_at: self.last_rotated_at,
            credential_version: self.credential_version,
            tags: if privileged {
                self.tags.iter().flatten().flatten().cloned().collect()
            } else {
                Vec::new()
            },
            metadata: if privileged {
                normalize_metadata(Some(self.metadata.clone()))
            } else {
                json!({})
            },
            secret_present: self.secret_present,
            reference_count: 0,
            owner_user_id: self.owner_user_id,
            owner_username: self.owner_username.clone(),
            can_reveal,
            can_manage,
            created_at: self.created_at,
            updated_at: self.updated_at,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct SecretFields {
    pub username: Option<String>,
    pub password: Option<String>,
    pub notes: Option<String>,
    pub api_key: Option<String>,
}

impl SecretFields {
    /// KV fields with empty values omitted. Returns `None` when nothing was
    /// supplied, so a create without a secret stays metadata-only.
    pub fn to_fields(&self) -> Option<std::collections::HashMap<String, String>> {
        let mut fields = std::collections::HashMap::new();
        for (key, value) in [
            ("username", &self.username),
            ("password", &self.password),
            ("notes", &self.notes),
            ("api_key", &self.api_key),
        ] {
            // Spaces around passwords and keys are part of the stored value.
            if let Some(value) = value.as_deref().filter(|text| !text.trim().is_empty()) {
                fields.insert(key.to_string(), value.to_string());
            }
        }
        if fields.is_empty() {
            None
        } else {
            Some(fields)
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct CreateItemRequest {
    pub name: String,
    pub category: Option<String>,
    pub environment: Option<String>,
    pub username: Option<String>,
    pub url: Option<String>,
    pub notes: Option<String>,
    pub expires_at: Option<DateTime<Utc>>,
    pub tags: Option<Vec<String>>,
    pub metadata: Option<Value>,
    pub secret: Option<SecretFields>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateItemRequest {
    #[serde(default)]
    pub clear_expiry: bool,
    pub name: Option<String>,
    pub category: Option<String>,
    pub environment: Option<String>,
    pub username: Option<String>,
    pub url: Option<String>,
    pub notes: Option<String>,
    pub status: Option<String>,
    pub expires_at: Option<DateTime<Utc>>,
    pub tags: Option<Vec<String>>,
    pub metadata: Option<Value>,
}

#[derive(Debug, Deserialize)]
pub struct ListQuery {
    pub q: Option<String>,
    pub category: Option<String>,
    pub status: Option<String>,
    pub environment: Option<String>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct RotateRequest {
    pub secret: SecretFields,
}

#[derive(Debug, Deserialize)]
pub struct ShareRequest {
    pub user_id: Uuid,
    pub role: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct StepUpRequest {
    pub password: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ImportRequest {
    pub items: Vec<ImportItem>,
}

#[derive(Debug, Deserialize)]
pub struct ImportItem {
    pub name: String,
    pub category: Option<String>,
    pub environment: Option<String>,
    pub username: Option<String>,
    pub url: Option<String>,
    pub notes: Option<String>,
    pub status: Option<String>,
    pub expires_at: Option<DateTime<Utc>>,
    pub last_rotated_at: Option<DateTime<Utc>>,
    pub tags: Option<Vec<String>>,
    pub metadata: Option<Value>,
    pub vault_path: Option<String>,
}

pub struct AuditEvent<'a> {
    pub item_id: Option<Uuid>,
    pub org_id: Uuid,
    pub user: Option<&'a AuthenticatedUser>,
    pub action: &'a str,
    pub allowed: bool,
    pub reason: Option<&'a str>,
    pub ip: Option<&'a str>,
    pub metadata: Value,
}

/// Inserts one audit row. Audit failures are logged, never returned: the
/// caller's action already happened, and a logging error must not double as a
/// misleading request failure.
pub fn audit(conn: &mut PgConnection, event: AuditEvent<'_>) {
    let actor_id = event.user.map(|u| u.user_id);
    let actor_email = event.user.and_then(|u| u.email.clone());
    let result = diesel::sql_query(
        "INSERT INTO vault_item_events \
         (item_id, org_id, actor_user_id, actor_email, action, allowed, reason, ip, metadata) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind::<Nullable<SqlUuid>, _>(event.item_id)
    .bind::<SqlUuid, _>(event.org_id)
    .bind::<Nullable<SqlUuid>, _>(actor_id)
    .bind::<Nullable<Text>, _>(actor_email)
    .bind::<Text, _>(event.action)
    .bind::<Bool, _>(event.allowed)
    .bind::<Nullable<Text>, _>(event.reason.map(str::to_string))
    .bind::<Nullable<Text>, _>(event.ip.map(str::to_string))
    .bind::<Jsonb, _>(event.metadata)
    .execute(conn);
    if let Err(e) = result {
        log::warn!("vault: could not write {} audit row: {e}", event.action);
    }
}
