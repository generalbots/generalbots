//! Vault health, reveal and rotate handlers (#3321).
//!
//! Reveals and rotations are the only paths that touch a secret value. Both
//! require a valid step-up grant, both fail closed when Vault is disabled or
//! unreachable, and both audit the attempt before returning.

use std::sync::Arc;
use std::time::Duration;

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::Extension;
use axum::Json;
use diesel::prelude::*;
use diesel::sql_types::{Timestamptz, Uuid as SqlUuid};
use serde_json::{json, Value};
use uuid::Uuid;

use botcore::shared::state::AppState;
use botcoresecrets::{SecretsManager, VaultState};
use botsecurity::auth::AuthenticatedUser;

use super::acl::{access_for, load_item};
use super::models::{
    audit, caller_org, db_error, error, request_ip, ApiError, AuditEvent, RotateRequest, VaultItem,
};
use super::stepup::grant_valid;

const STEP_UP_HEADER: &str = "x-vault-step-up";

fn token<'a>(headers: &'a HeaderMap) -> Option<&'a str> {
    headers
        .get(STEP_UP_HEADER)
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

pub async fn health() -> Json<Value> {
    let health = botcoresecrets::probe_vault(Duration::from_secs(3)).await;
    let (state, message) = match health.state {
        VaultState::Ok | VaultState::Standby | VaultState::PerformanceStandby => {
            ("ok", health.reason())
        }
        VaultState::Sealed | VaultState::NotInitialized => ("sealed", health.reason()),
        VaultState::NotConfigured | VaultState::Unreachable | VaultState::ProbeUnavailable => {
            ("unreachable", health.reason())
        }
    };
    Json(json!({
        "state": state,
        "reads": health.state.serves_reads(),
        "message": message,
    }))
}

fn deny(
    conn: &mut PgConnection,
    item: Option<&VaultItem>,
    user: &AuthenticatedUser,
    org: Uuid,
    headers: &HeaderMap,
    action: &str,
    reason: &str,
) {
    audit(
        conn,
        AuditEvent {
            item_id: item.map(|row| row.id),
            org_id: org,
            user: Some(user),
            action,
            allowed: false,
            reason: Some(reason),
            ip: request_ip(headers).as_deref(),
            metadata: json!({}),
        },
    );
}

pub async fn reveal(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(item_id): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    let org = caller_org(&user);
    let mut conn = state.conn.get().map_err(db_error)?;
    let item = load_item(&mut conn, org, item_id)?;
    let Some(item) = item else {
        deny(
            &mut conn,
            None,
            &user,
            org,
            &headers,
            "reveal_denied",
            "not_found",
        );
        return Err(error(StatusCode::NOT_FOUND, "not_found"));
    };

    let grant = token(&headers);
    let valid = match grant {
        Some(grant) => grant_valid(&mut conn, &user, grant)?,
        None => false,
    };
    if !valid {
        deny(
            &mut conn,
            Some(&item),
            &user,
            org,
            &headers,
            "reveal_denied",
            "step_up",
        );
        return Err(error(StatusCode::UNAUTHORIZED, "step_up_required"));
    }

    let access = access_for(&mut conn, &item, &user)?;
    if !access.can_reveal {
        deny(
            &mut conn,
            Some(&item),
            &user,
            org,
            &headers,
            "reveal_denied",
            "acl",
        );
        return Err(error(StatusCode::FORBIDDEN, "forbidden"));
    }

    let manager = SecretsManager::from_env().map_err(|e| {
        log::warn!("vault: secrets manager unavailable: {e}");
        error(StatusCode::SERVICE_UNAVAILABLE, "vault_unavailable")
    })?;
    if !manager.is_enabled() {
        deny(
            &mut conn,
            Some(&item),
            &user,
            org,
            &headers,
            "reveal_denied",
            "vault_unavailable",
        );
        return Err(error(StatusCode::SERVICE_UNAVAILABLE, "vault_unavailable"));
    }
    let fields = match manager.get_secret_uncached(&item.vault_path).await {
        Ok(fields) => fields,
        Err(e) => {
            log::warn!("vault: reveal read failed for {}: {e}", item.id);
            deny(
                &mut conn,
                Some(&item),
                &user,
                org,
                &headers,
                "reveal_denied",
                "vault_unavailable",
            );
            return Err(error(StatusCode::SERVICE_UNAVAILABLE, "vault_unavailable"));
        }
    };

    audit(
        &mut conn,
        AuditEvent {
            item_id: Some(item.id),
            org_id: org,
            user: Some(&user),
            action: "reveal",
            allowed: true,
            reason: None,
            ip: request_ip(&headers).as_deref(),
            metadata: json!({ "version": item.credential_version }),
        },
    );
    Ok(Json(json!({
        "fields": fields,
        "version": item.credential_version,
    })))
}

pub async fn rotate(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(item_id): Path<Uuid>,
    headers: HeaderMap,
    Json(req): Json<RotateRequest>,
) -> Result<Json<Value>, ApiError> {
    let org = caller_org(&user);
    let mut conn = state.conn.get().map_err(db_error)?;
    let item = load_item(&mut conn, org, item_id)?
        .ok_or_else(|| error(StatusCode::NOT_FOUND, "not_found"))?;

    let access = access_for(&mut conn, &item, &user)?;
    if !access.can_manage {
        deny(
            &mut conn,
            Some(&item),
            &user,
            org,
            &headers,
            "rotate_denied",
            "acl",
        );
        return Err(error(StatusCode::FORBIDDEN, "forbidden"));
    }

    let grant = token(&headers);
    let valid = match grant {
        Some(grant) => grant_valid(&mut conn, &user, grant)?,
        None => false,
    };
    if !valid {
        deny(
            &mut conn,
            Some(&item),
            &user,
            org,
            &headers,
            "rotate_denied",
            "step_up",
        );
        return Err(error(StatusCode::UNAUTHORIZED, "step_up_required"));
    }

    let Some(fields) = req.secret.to_fields() else {
        return Err(error(StatusCode::BAD_REQUEST, "invalid_request"));
    };
    let manager = SecretsManager::from_env().map_err(|e| {
        log::warn!("vault: secrets manager unavailable: {e}");
        error(StatusCode::SERVICE_UNAVAILABLE, "vault_unavailable")
    })?;
    if !manager.is_enabled() {
        deny(
            &mut conn,
            Some(&item),
            &user,
            org,
            &headers,
            "rotate_denied",
            "vault_unavailable",
        );
        return Err(error(StatusCode::SERVICE_UNAVAILABLE, "vault_unavailable"));
    }
    if let Err(e) = manager.put_secret(&item.vault_path, fields).await {
        log::warn!("vault: rotate write failed for {}: {e}", item.id);
        deny(
            &mut conn,
            Some(&item),
            &user,
            org,
            &headers,
            "rotate_denied",
            "vault_unavailable",
        );
        return Err(error(StatusCode::SERVICE_UNAVAILABLE, "vault_unavailable"));
    }

    #[derive(QueryableByName)]
    struct RotatedRow {
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        credential_version: i64,
        #[diesel(sql_type = Timestamptz)]
        last_rotated_at: chrono::DateTime<chrono::Utc>,
    }
    let rows: Vec<RotatedRow> = diesel::sql_query(
        "UPDATE vault_items SET \
           credential_version = credential_version + 1, \
           last_rotated_at = now(), \
           status = CASE WHEN status = 'needs_secret_reentry' THEN 'needs_review' ELSE status END, \
           secret_present = TRUE, \
           updated_at = now() \
         WHERE id = $1 AND org_id = $2 \
         RETURNING credential_version, last_rotated_at",
    )
    .bind::<SqlUuid, _>(item_id)
    .bind::<SqlUuid, _>(org)
    .load(&mut conn)
    .map_err(db_error)?;
    let rotated = rows
        .into_iter()
        .next()
        .ok_or_else(|| error(StatusCode::NOT_FOUND, "not_found"))?;

    audit(
        &mut conn,
        AuditEvent {
            item_id: Some(item_id),
            org_id: org,
            user: Some(&user),
            action: "rotate",
            allowed: true,
            reason: None,
            ip: request_ip(&headers).as_deref(),
            metadata: json!({ "version": rotated.credential_version }),
        },
    );
    Ok(Json(json!({
        "id": item_id,
        "credential_version": rotated.credential_version,
        "last_rotated_at": rotated.last_rotated_at,
        "secret_present": true,
    })))
}
