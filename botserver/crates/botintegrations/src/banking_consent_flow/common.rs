use axum::http::HeaderMap;
use axum::response::{IntoResponse, Redirect, Response};
use botsecurity_auth::auth_api::types::{AuthenticatedUser, Permission};
use serde_json::{json, Value};

use crate::banking_store::{finish_request, BankingAuthorizationRequest};
use crate::error::IntegrationError;
use crate::handlers_connections::record_outcome;
use crate::scope::ConnectionScope;
use crate::state::IntegrationState;

pub(super) fn session_key(user: &AuthenticatedUser) -> String {
    use base64::Engine as _;
    use sha2::{Digest, Sha256};
    let raw = user
        .session_id
        .clone()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| format!("user:{}", user.user_id));
    let digest = Sha256::digest(raw.as_bytes());
    format!(
        "session:{}",
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(digest)
    )
}

fn has_connect_permission(user: &AuthenticatedUser, scope: &ConnectionScope) -> bool {
    user.is_admin()
        || user.metadata.get("desktop_local").map(String::as_str) == Some("true")
        || user.has_bot_permission(&scope.bot_id, &Permission::IntegrationsCanConnectSources)
}

pub(super) fn require_connect_permission(
    user: &AuthenticatedUser,
    scope: &ConnectionScope,
) -> Result<(), IntegrationError> {
    if has_connect_permission(user, scope) {
        Ok(())
    } else {
        Err(IntegrationError::UnauthorizedScope)
    }
}

pub(super) fn parse_expiry(raw: Option<&str>) -> Result<Option<i64>, IntegrationError> {
    let Some(value) = raw.map(str::trim).filter(|text| !text.is_empty()) else {
        return Ok(None);
    };
    chrono::DateTime::parse_from_rfc3339(value)
        .map(|parsed| Some(parsed.timestamp()))
        .map_err(|_| {
            IntegrationError::Validation("expires_at must be an RFC 3339 timestamp".to_string())
        })
}

pub(super) fn clean_accounts(raw: &[String]) -> Vec<String> {
    let mut seen = std::collections::BTreeSet::new();
    let mut cleaned = Vec::new();
    for account in raw {
        let trimmed = account.trim();
        if !trimmed.is_empty() && seen.insert(trimmed.to_string()) {
            cleaned.push(trimmed.to_string());
        }
    }
    cleaned
}

pub(super) fn clean_scopes(raw: &[String]) -> Vec<String> {
    let mut seen = std::collections::BTreeSet::new();
    let mut cleaned = Vec::new();
    for scope in raw {
        for token in crate::banking_core::parse_scope_list(scope) {
            if seen.insert(token.clone()) {
                cleaned.push(token);
            }
        }
    }
    cleaned
}

pub(super) fn pkce_challenge(verifier: &str) -> String {
    use base64::Engine as _;
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(verifier.as_bytes());
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(digest)
}

pub(super) fn request_base(headers: &HeaderMap) -> Option<String> {
    let host = headers
        .get(axum::http::header::HOST)?
        .to_str()
        .ok()?
        .to_string();
    let scheme = headers
        .get("x-forwarded-proto")
        .and_then(|value| value.to_str().ok())
        .unwrap_or_else(|| {
            let hostname = host
                .rsplit_once(':')
                .filter(|(_, port)| port.parse::<u16>().is_ok())
                .map(|(name, _)| name)
                .unwrap_or(host.as_str());
            if matches!(hostname, "127.0.0.1" | "localhost" | "[::1]" | "::1") {
                "http"
            } else {
                "https"
            }
        });
    Some(format!("{scheme}://{host}"))
}

pub(super) fn redirect_to_catalog(
    base: &str,
    return_to: &str,
    outcome: &str,
    provider: &str,
) -> Response {
    let safe = crate::oauth::safe_return_to(Some(return_to));
    let separator = if safe.contains('?') { '&' } else { '?' };
    let target = format!(
        "{base}{safe}{separator}integration={}&oauth_provider={}",
        urlencoding::encode(outcome),
        urlencoding::encode(provider)
    );
    Redirect::to(&target).into_response()
}

pub(super) fn failure_metadata(request: &BankingAuthorizationRequest, reason: &str) -> Value {
    json!({
        "provider": request.provider_slug.clone(),
        "environment": request.environment.clone(),
        "institution": request
            .institution_name
            .clone()
            .or_else(|| request.institution_id.clone())
            .unwrap_or_default(),
        "account_count": request.requested_accounts.len(),
        "scope_count": request.requested_scopes.len(),
        "status": "failed",
        "reason": reason,
    })
}

pub(super) fn mark_failed(
    state: &IntegrationState,
    scope: &ConnectionScope,
    request: &BankingAuthorizationRequest,
    status: &str,
    event_type: &str,
    outcome: &str,
    reason: &str,
) {
    if let Ok(mut conn) = state.pool.get() {
        let _ = finish_request(&mut conn, scope, request.id, status, Some(reason));
        record_outcome(
            &mut conn,
            scope,
            request.connection_id,
            event_type,
            outcome,
            "medium",
            &failure_metadata(request, reason),
        );
    }
}
