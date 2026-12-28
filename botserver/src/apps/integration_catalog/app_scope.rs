//! Shared scope and error helpers for the Integrations app JSON routes.
//!
//! The app exposes user-scoped access keys/webhooks and workspace-scoped
//! connectors/ETL jobs. Every workspace query resolves the bot's tenant,
//! branch and owner from the authenticated caller; no scope is trusted from a
//! request header. The routes live under `/api/user/integrations/*` so the
//! existing self-service RBAC rule applies and no central route table edit is
//! required.

use axum::http::StatusCode;
use axum::Json;
use botcore::shared::utils::{pool, DbPool};
use botintegrations::scope::{resolve_scope, resolve_scope_parts, ConnectionScope};
use botsecurity::auth::AuthenticatedUser;
use diesel::prelude::*;
use serde_json::{json, Value};
use uuid::Uuid;

pub(super) type ApiError = (StatusCode, Json<Value>);

pub(super) fn api_error(status: StatusCode, code: &str, message: &str) -> ApiError {
    (
        status,
        Json(json!({
            "error": code,
            "code": code,
            "message": message,
        })),
    )
}

pub(super) fn storage_error(context: &str, error: &str) -> ApiError {
    log::error!("integrations app {context} failed: {error}");
    api_error(
        StatusCode::INTERNAL_SERVER_ERROR,
        "storage_unavailable",
        "The integrations service could not complete the request.",
    )
}

pub(super) fn parse_uuid(raw: &str, code: &str, message: &str) -> Result<Uuid, ApiError> {
    Uuid::parse_str(raw).map_err(|_| api_error(StatusCode::BAD_REQUEST, code, message))
}

pub(super) fn body_bot_id(body: &Value) -> Option<Uuid> {
    body.get("bot_id")
        .and_then(Value::as_str)
        .and_then(|raw| Uuid::parse_str(raw.trim()).ok())
}

pub(super) fn required_text(
    body: &Value,
    field: &str,
    max_len: usize,
    label: &str,
) -> Result<String, ApiError> {
    let raw = body
        .get(field)
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    if raw.is_empty() {
        return Err(api_error(
            StatusCode::BAD_REQUEST,
            "validation_failed",
            &format!("{label} is required."),
        ));
    }
    if raw.chars().count() > max_len {
        return Err(api_error(
            StatusCode::BAD_REQUEST,
            "validation_failed",
            &format!("{label} is too long."),
        ));
    }
    Ok(raw.to_string())
}

pub(super) fn optional_text(body: &Value, field: &str, max_len: usize) -> Result<String, ApiError> {
    let raw = body
        .get(field)
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    if raw.chars().count() > max_len {
        return Err(api_error(
            StatusCode::BAD_REQUEST,
            "validation_failed",
            "The supplied value is too long.",
        ));
    }
    Ok(raw.to_string())
}

pub(super) fn db_pool() -> Result<&'static DbPool, ApiError> {
    pool().map_err(|(status, _message)| {
        log::error!("integrations app database pool unavailable ({status})");
        if status == StatusCode::SERVICE_UNAVAILABLE {
            api_error(
                StatusCode::SERVICE_UNAVAILABLE,
                "database_unavailable",
                "The integrations database is unavailable right now.",
            )
        } else {
            api_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "storage_unavailable",
                "The integrations service could not complete the request.",
            )
        }
    })
}

pub(super) fn connection(pool: &DbPool) -> Result<diesel::r2d2::PooledConnection<diesel::r2d2::ConnectionManager<diesel::PgConnection>>, ApiError> {
    pool.get().map_err(|error| {
        log::error!("integrations app database connection failed: {error}");
        api_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "database_unavailable",
            "The integrations database is unavailable right now.",
        )
    })
}

fn caller_org(user: &AuthenticatedUser) -> Option<Uuid> {
    user.organization_id.filter(|org| *org != Uuid::nil())
}

fn may_span_organizations(user: &AuthenticatedUser) -> bool {
    user.is_admin()
        || user.is_super_admin()
        || user.metadata.get("desktop_local").map(String::as_str) == Some("true")
}

#[derive(diesel::QueryableByName)]
struct BotRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
}

fn default_bot_id(pool: &DbPool, user: &AuthenticatedUser) -> Result<Option<Uuid>, ApiError> {
    let mut conn = connection(pool)?;
    let result = match caller_org(user) {
        Some(org) => diesel::sql_query(
            "SELECT id FROM bots WHERE is_active = TRUE AND org_id = $1 \
             ORDER BY created_at ASC LIMIT 1",
        )
        .bind::<diesel::sql_types::Uuid, _>(org)
        .get_result::<BotRow>(&mut conn)
        .optional(),
        None if may_span_organizations(user) => diesel::sql_query(
            "SELECT id FROM bots WHERE is_active = TRUE ORDER BY created_at ASC LIMIT 1",
        )
        .get_result::<BotRow>(&mut conn)
        .optional(),
        None => Ok(None),
    };
    match result {
        Ok(row) => Ok(row.map(|entry| entry.id)),
        Err(error) => Err(storage_error("default bot lookup", &error.to_string())),
    }
}

fn map_integration_error(error: botintegrations::error::IntegrationError) -> ApiError {
    use botintegrations::error::IntegrationError;
    match error {
        IntegrationError::UnauthorizedScope => api_error(
            StatusCode::FORBIDDEN,
            "unauthorized_scope",
            "This workspace is not available to the signed-in account.",
        ),
        IntegrationError::NotFound => api_error(
            StatusCode::NOT_FOUND,
            "not_found",
            "The workspace was not found.",
        ),
        IntegrationError::VaultUnavailable => api_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "vault_unavailable",
            "The credential vault is unavailable right now.",
        ),
        IntegrationError::ProviderUnavailable => api_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "provider_unavailable",
            "The provider is unavailable right now.",
        ),
        IntegrationError::PilotDisabled => api_error(
            StatusCode::FORBIDDEN,
            "pilot_disabled",
            "This feature is not enabled for the workspace.",
        ),
        IntegrationError::Validation(reason) => {
            log::warn!("integrations app scope validation failed: {reason}");
            api_error(
                StatusCode::BAD_REQUEST,
                "validation_failed",
                "The request could not be validated.",
            )
        }
        IntegrationError::Storage(detail) => storage_error("scope resolution", &detail),
        other @ IntegrationError::Conflict => {
            log::warn!("integrations app scope conflict: {other}");
            api_error(
                StatusCode::CONFLICT,
                "conflict",
                "The request conflicts with the current workspace state.",
            )
        }
    }
}

/// Resolves the workspace scope for a caller. `bot_id` comes from the app
/// context; when absent the first active bot of the caller's organization is
/// used (or the first active bot for an org-less desktop/administrator).
pub(super) fn resolve(
    pool: &DbPool,
    user: &AuthenticatedUser,
    bot_id: Option<Uuid>,
) -> Result<ConnectionScope, ApiError> {
    let resolved_bot = match bot_id {
        Some(id) => id,
        None => default_bot_id(pool, user)?.ok_or_else(|| {
            api_error(
                StatusCode::CONFLICT,
                "no_active_workspace",
                "This installation has no active bot workspace yet.",
            )
        })?,
    };
    if caller_org(user).is_some() {
        return resolve_scope(pool, user, resolved_bot).map_err(map_integration_error);
    }
    if may_span_organizations(user) {
        return resolve_scope_parts(pool, user.user_id, resolved_bot)
            .map_err(map_integration_error);
    }
    Err(api_error(
        StatusCode::FORBIDDEN,
        "unauthorized_scope",
        "This workspace is not available to the signed-in account.",
    ))
}

/// Workspace admin check for the fixture endpoint. The role claim is checked
/// first; a token without role claims falls back to the database, missing any
/// row as not admin (fail closed).
pub(super) fn require_workspace_admin(
    conn: &mut diesel::PgConnection,
    user: &AuthenticatedUser,
    org_id: Uuid,
) -> Result<(), ApiError> {
    if user.is_admin() || user.is_super_admin() {
        return Ok(());
    }
    #[derive(diesel::QueryableByName)]
    struct AdminRow {
        #[diesel(sql_type = diesel::sql_types::Bool)]
        is_admin: bool,
    }
    let email = user.email.clone().unwrap_or_default();
    let row = diesel::sql_query(
        "SELECT ( \
            EXISTS (SELECT 1 FROM users WHERE is_admin = TRUE \
                    AND (id = $1::uuid OR ($2 <> '' AND lower(email) = lower($2)))) \
            OR EXISTS (SELECT 1 FROM user_organizations uo \
                       JOIN users u ON u.id = uo.user_id \
                       WHERE uo.org_id = $3 AND lower(uo.role) IN ('admin', 'administrator', 'owner', 'super_admin') \
                         AND (u.id = $1::uuid OR ($2 <> '' AND lower(u.email) = lower($2)))) \
         ) AS is_admin",
    )
    .bind::<diesel::sql_types::Uuid, _>(user.user_id)
    .bind::<diesel::sql_types::Text, _>(email.as_str())
    .bind::<diesel::sql_types::Uuid, _>(org_id)
    .get_result::<AdminRow>(conn)
    .map_err(|error| storage_error("admin role lookup", &error.to_string()))?;
    if row.is_admin {
        Ok(())
    } else {
        Err(api_error(
            StatusCode::FORBIDDEN,
            "admin_required",
            "Administrator access is required to load the sample fixture.",
        ))
    }
}
