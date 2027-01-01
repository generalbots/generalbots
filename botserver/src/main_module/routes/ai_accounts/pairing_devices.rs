//! Paired-device listing and revocation handlers (#4638).

use std::sync::Arc;

use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use botcore::shared::state::AppState;
use botsecurity_auth::device_pairing::{self, PairingKind};
use serde_json::{json, Value};
use uuid::Uuid;

use super::pairing_http::{cross_origin_error, map_pairing_error, pairing_error, same_origin_request};
use crate::security::auth_api::types::AuthenticatedUser;

pub(super) async fn list_devices(
    state: Arc<AppState>,
    user: AuthenticatedUser,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let devices = state
        .conn
        .get()
        .ok()
        .and_then(|mut conn| device_pairing::list_grants(&mut conn, user.user_id).ok())
        .unwrap_or_default();
    let items: Vec<Value> = devices
        .iter()
        .map(|grant| {
            json!({
                "id": grant.id,
                "device_id": grant.id,
                "purpose": grant.purpose,
                "kind": grant.purpose,
                "device_label": grant.device_label,
                "label": grant.device_label.clone().unwrap_or_default(),
                "scopes": grant.scopes,
                "platform": grant.platform,
                "user_agent": grant.user_agent,
                "ip_address": grant.ip_address,
                "created_at": grant.created_at.to_rfc3339(),
                "last_seen_at": grant.last_seen_at.map(|stamp| stamp.to_rfc3339()),
                "expires_at": grant.expires_at.map(|stamp| stamp.to_rfc3339()),
                "refresh_expires_at": grant.refresh_expires_at.map(|stamp| stamp.to_rfc3339()),
                "revoked": grant.revoked_at.is_some(),
                "revoked_at": grant.revoked_at.map(|stamp| stamp.to_rfc3339()),
                "active_tokens": grant.active_tokens,
            })
        })
        .collect();
    Ok(Json(json!({ "devices": items, "count": items.len() })))
}

pub(super) async fn revoke_device(
    state: Arc<AppState>,
    user: AuthenticatedUser,
    device_id: Uuid,
    headers: HeaderMap,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let locale = botcore::i18n::locale_from_headers(&headers);
    if !same_origin_request(&headers) {
        return Err(cross_origin_error(&locale));
    }
    let purpose = {
        let mut conn = state
            .conn
            .get()
            .map_err(|_| super::pairing_http::unavailable_error(&locale))?;
        device_pairing::revoke_grant(&mut conn, user.user_id, device_id)
            .map_err(|error| map_pairing_error(&locale, error))?
    };
    let Some(purpose) = purpose else {
        return Err(pairing_error(
            StatusCode::NOT_FOUND,
            &locale,
            "device-not-found",
            "login-pair-error-invalid",
        ));
    };
    if purpose == PairingKind::FreeAi.as_str() {
        let _ = crate::llm::free_relay::send_control(
            user.user_id,
            json!({ "type": "unlink", "provider": crate::core::ai_accounts::FREE, "reason": "revoked" }),
        );
    }
    Ok(Json(json!({
        "success": true,
        "revoked": true,
        "device_id": device_id,
        "purpose": purpose,
    })))
}
