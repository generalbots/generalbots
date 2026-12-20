//! Consent HTTP surface (routes per the shared API contract):
//! - `GET    /api/consent/permissions`        — list the caller's grants
//! - `DELETE /api/consent/permissions/{id}`   — revoke one owned grant
//! - `POST   /api/consent/resolve`            — resolve one pending request
//! - `GET    /api/consent/pending`            — list pending prompts for caller
//! - `GET    /api/ui/consent/table`           — server-rendered settings fragment

use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use std::sync::Arc;
use uuid::Uuid;

use crate::cards;
use crate::enforce::{self, PendingRequest};
use crate::models::{Decision, ResolveBody};
use crate::store;
use crate::ConsentService;
use botsecurity_core::verified_jwt::{bearer_token, verify_saas_jwt, VerifiedJwt};

/// User id named by a **verified** token subject, mapped the same way the auth
/// middleware maps a session subject: a UUID is used as-is, any other subject
/// becomes the stable `UUIDv5("zitadel:{sub}")`. No claim is read until
/// `verify_saas_jwt` has checked the HS256 signature and expiry, so a forged
/// `user_id`/`sub`/`role` payload can never name another caller (#2773).
fn user_id_from_verified(claims: &VerifiedJwt) -> Option<Uuid> {
    let raw = claims.sub.trim();
    if raw.is_empty() {
        return None;
    }
    Some(Uuid::parse_str(raw).unwrap_or_else(|_| {
        Uuid::new_v5(&Uuid::NAMESPACE_DNS, format!("zitadel:{raw}").as_bytes())
    }))
}

/// Verified caller id of the request, or `None` for an absent, unsigned,
/// tampered, foreign-key or expired token.
fn verified_jwt_user_id(headers: &HeaderMap) -> Option<Uuid> {
    verified_token_user_id(bearer_token(headers)?)
}

fn verified_token_user_id(token: &str) -> Option<Uuid> {
    let claims = verify_saas_jwt(token).ok()?;
    user_id_from_verified(&claims)
}

/// `gb-access-token` from the request Cookie header, the documented
/// browser-session transport. Returns `None` when absent or blank.
fn cookie_access_token(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(axum::http::header::COOKIE)?
        .to_str()
        .ok()?
        .split(';')
        .find_map(|cookie| {
            let (name, value) = cookie.trim().split_once('=')?;
            if name == "gb-access-token" {
                let value = value.trim();
                if value.is_empty() { None } else { Some(value) }
            } else {
                None
            }
        })
}

/// Resolves the owner of a suite `gb_<uuid>_<ts>` token from the persisted
/// login session. The chat sends that opaque token, not a JWT, so a
/// JWT-only check made every consent call 403 — including resolving a prompt.
fn opaque_session_user_id(pool: &crate::DbPool, token: &str) -> Option<Uuid> {
    use diesel::prelude::*;
    #[derive(QueryableByName)]
    struct SessionRow {
        #[diesel(sql_type = diesel::sql_types::Text)]
        user_data: String,
    }
    let mut conn = pool.get().ok()?;
    let row = diesel::sql_query(
        "SELECT user_data::text AS user_data FROM login_sessions WHERE token = $1 LIMIT 1",
    )
    .bind::<diesel::sql_types::Text, _>(token)
    .get_result::<SessionRow>(&mut conn)
    .optional()
    .ok()??;
    let claims: serde_json::Value = serde_json::from_str(&row.user_data).ok()?;
    claims
        .get("user_id")
        .and_then(|value| value.as_str())
        .and_then(|value| {
            // The auth middleware maps ANY non-UUID user_id to
            // UUIDv5("zitadel:{id}") — local admin IDs, Zitadel numeric
            // IDs, etc.  The same mapping here makes the consent surface
            // accept the suite session token (#2562).
            Some(Uuid::parse_str(value).unwrap_or_else(|_| {
                Uuid::new_v5(
                    &Uuid::NAMESPACE_DNS,
                    format!("zitadel:{value}").as_bytes(),
                )
            }))
        })
}

pub(crate) fn require_consent_user(
    headers: &HeaderMap,
    pool: &crate::DbPool,
) -> Result<Uuid, (StatusCode, String)> {
    if let Some(user_id) = verified_jwt_user_id(headers) {
        return Ok(user_id);
    }
    if let Some(token) = bearer_token(headers) {
        if let Some(user_id) = opaque_session_user_id(pool, token) {
            return Ok(user_id);
        }
    }
    if let Some(token) = cookie_access_token(headers) {
        if let Some(user_id) = verified_token_user_id(token) {
            return Ok(user_id);
        }
        if let Some(user_id) = opaque_session_user_id(pool, token) {
            return Ok(user_id);
        }
    }
    Err((StatusCode::UNAUTHORIZED, "Authentication required".to_string()))
}

pub fn configure_routes() -> Router<Arc<ConsentService>> {
    Router::new()
        .route("/api/consent/permissions", get(list_permissions))
        .route(
            "/api/consent/permissions/:id",
            axum::routing::delete(revoke_permission),
        )
        .route("/api/consent/resolve", post(resolve_consent))
        .route("/api/consent/pending", get(pending_requests))
        .route("/api/ui/consent/table", get(permissions_table))
        // Issue #2501 — approvals/e-signature share the consent service state.
        .merge(crate::approvals::api::router())
}

/// `GET /api/consent/permissions`
pub async fn list_permissions(
    State(service): State<Arc<ConsentService>>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let user_id = require_consent_user(&headers, &service.pool)?;
    let rows = {
        let mut conn = service
            .pool
            .get()
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB pool: {e}")))?;
        store::list_for_user(&mut conn, user_id)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Query failed: {e}")))?
    };
    Ok(Json(serde_json::json!({ "permissions": rows })))
}

/// `DELETE /api/consent/permissions/{id}`
pub async fn revoke_permission(
    State(service): State<Arc<ConsentService>>,
    headers: HeaderMap,
    Path(permission_id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let user_id = require_consent_user(&headers, &service.pool)?;
    let deleted = {
        let mut conn = service
            .pool
            .get()
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB pool: {e}")))?;
        store::revoke(&mut conn, permission_id, user_id)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Revoke failed: {e}")))?
    };
    if !deleted {
        return Err((StatusCode::NOT_FOUND, "Permission not found".to_string()));
    }
    Ok(Json(serde_json::json!({ "status": "revoked", "id": permission_id })))
}

/// `GET /api/consent/pending`
pub async fn pending_requests(
    State(service): State<Arc<ConsentService>>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let user_id = require_consent_user(&headers, &service.pool)?;
    let now = std::time::Instant::now();
    let pend = service.pending.lock().await;
    let items: Vec<&PendingRequest> = pend
        .values()
        .filter(|(req, born)| req.user_id == user_id && now.duration_since(*born) < enforce_ttl())
        .map(|(req, _)| req)
        .collect();
    Ok(Json(serde_json::json!({ "pending": items })))
}

fn enforce_ttl() -> std::time::Duration {
    std::time::Duration::from_secs(enforce::PENDING_TTL_SECS)
}

/// Accepts both JSON bodies and HTMX form-encoded `hx-vals` payloads.
fn parse_resolve_body(headers: &HeaderMap, body: &[u8]) -> Result<ResolveBody, String> {
    let is_form = headers
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .map(|ct| ct.contains("application/x-www-form-urlencoded"))
        .unwrap_or(false);
    if is_form {
        parse_urlencoded(std::str::from_utf8(body).map_err(|e| format!("encoding: {e}"))?)
    } else {
        serde_json::from_slice(body).map_err(|e| format!("invalid body: {e}"))
    }
}

fn decode_percent(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
                match u8::from_str_radix(hex, 16) {
                    Ok(b) => {
                        out.push(b);
                        i += 3;
                    }
                    Err(_) => {
                        out.push(bytes[i]);
                        i += 1;
                    }
                }
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).to_string()
}

fn parse_urlencoded(body: &str) -> Result<ResolveBody, String> {
    let mut request_id: Option<String> = None;
    let mut decision_raw: Option<String> = None;
    let mut thread_id: Option<String> = None;
    for pair in body.split('&') {
        let (k, v) = match pair.split_once('=') {
            Some(kv) => kv,
            None => continue,
        };
        match k {
            "request_id" => request_id = Some(decode_percent(v)),
            "decision" => decision_raw = Some(decode_percent(v)),
            "thread_id" => thread_id = Some(decode_percent(v)).filter(|t| !t.is_empty()),
            _ => {}
        }
    }
    let request_id = request_id.filter(|s| !s.is_empty()).ok_or("request_id required")?;
    let decision_raw = decision_raw.ok_or("decision required")?;
    let decision: Decision =
        serde_json::from_value(serde_json::Value::String(decision_raw)).map_err(|e| format!("{e}"))?;
    Ok(ResolveBody { request_id, decision, thread_id })
}

/// `POST /api/consent/resolve` — HTMX callers receive the summary card; plain
/// API callers receive JSON.
pub async fn resolve_consent(
    State(service): State<Arc<ConsentService>>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> Result<Response, (StatusCode, String)> {
    let user_id = require_consent_user(&headers, &service.pool)?;
    let parsed = parse_resolve_body(&headers, &body)
        .map_err(|e| (StatusCode::BAD_REQUEST, format!("Invalid body: {e}")))?;

    let caller = enforce::Resolver { user_id, thread_id: parsed.thread_id.as_deref() };
    let outcome = match enforce::resolve(&service, &parsed.request_id, parsed.decision, caller).await {
        Ok(o) => o,
        Err(e) if e.contains(enforce::NOT_OWNER) => {
            // The request stays pending for its owner; nothing is revealed
            // about it to this caller.
            tracing::warn!("consent resolve refused (forbidden)");
            if is_hx_request(&headers) {
                return Ok((StatusCode::FORBIDDEN, Html(cards::summary_card_html("forbidden"))).into_response());
            }
            return Ok((
                StatusCode::FORBIDDEN,
                Json(serde_json::json!({
                    "error": "forbidden",
                    "message": "This permission request belongs to someone else",
                })),
            )
                .into_response());
        }
        Err(e) => {
            // #2561 — return a machine-readable code so the UI can show a
            // specific message and unlock the composer.
            let code = if e.contains("expired") {
                "expired"
            } else {
                "not_found"
            };
            tracing::error!("consent resolve failed ({code}): {e}");
            if is_hx_request(&headers) {
                return Ok(Html(cards::summary_card_html(code)).into_response());
            }
            return Ok(Json(serde_json::json!({
                "error": code,
                "message": "Consent request not found or expired",
            })).into_response());
        }
    };

    let label = match outcome {
        enforce::ResolvedOutcome::ConsumeOnce(_) => "allow_once",
        enforce::ResolvedOutcome::PersistGrant(_, scope) => scope.as_str(),
        enforce::ResolvedOutcome::RecordDenial(_) => "deny",
    };
    if is_hx_request(&headers) {
        return Ok(Html(cards::summary_card_html(label)).into_response());
    }
    Ok(Json(serde_json::json!({ "status": "resolved", "outcome": label })).into_response())
}

fn is_hx_request(headers: &HeaderMap) -> bool {
    headers
        .get("hx-request")
        .and_then(|v| v.to_str().ok())
        .map(|v| v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

/// `GET /api/ui/consent/table` — server-rendered settings fragment.
pub async fn permissions_table(
    State(service): State<Arc<ConsentService>>,
    headers: HeaderMap,
) -> Result<Html<String>, (StatusCode, String)> {
    let user_id = require_consent_user(&headers, &service.pool)?;
    let rows = {
        let mut conn = service
            .pool
            .get()
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB pool: {e}")))?;
        store::list_for_user(&mut conn, user_id)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Query failed: {e}")))?
    };
    Ok(Html(cards::permissions_table_html(&rows)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_htmx_form_payload() {
        let body = "request_id=abc%20123&decision=allow_once";
        let parsed = parse_urlencoded(body).expect("form parse ok");
        assert_eq!(parsed.request_id, "abc 123");
        assert_eq!(parsed.decision, Decision::AllowOnce);
    }

    #[test]
    fn rejects_missing_fields() {
        assert!(parse_urlencoded("decision=always").is_err());
        assert!(parse_urlencoded("request_id=x").is_err());
        assert!(parse_urlencoded("request_id=x&decision=nope").is_err());
    }

    #[test]
    fn decodes_percent_and_plus() {
        assert_eq!(decode_percent("a%20b+c"), "a b c");
    }

    fn verified_claims(sub: &str) -> VerifiedJwt {
        VerifiedJwt {
            sub: sub.to_string(),
            email: None,
            org_id: None,
            branch_id: None,
            bot_id: None,
            roles: Vec::new(),
            exp: chrono::Utc::now().timestamp() + 3600,
            jti: None,
        }
    }

    #[test]
    fn verified_subject_maps_to_consent_user_id() {
        let id = "00000000-0000-0000-0000-000000000001";
        assert_eq!(
            user_id_from_verified(&verified_claims(id)),
            Some(Uuid::parse_str(id).expect("valid uuid"))
        );
    }

    #[test]
    fn non_uuid_subject_uses_stable_zitadel_mapping() {
        assert_eq!(
            user_id_from_verified(&verified_claims("123456789")),
            Some(Uuid::new_v5(
                &Uuid::NAMESPACE_DNS,
                b"zitadel:123456789"
            ))
        );
    }

    #[test]
    fn forged_claim_token_never_yields_a_caller() {
        // `alg:none` payload claiming another user's `sub`/`user_id` and the
        // `admin` role. The old hand-rolled decoder accepted it (#2773).
        let forged = "eyJhbGciOiJub25lIn0.eyJzdWIiOiIwMDAwMDAwMC0wMDAwLTAwMDAtMDAwMC0wMDAwMDAwMDAwMDEiLCJ1c2VyX2lkIjoiMDAwMDAwMDAtMDAwMC0wMDAwLTAwMDAtMDAwMDAwMDAwMDAxIiwicm9sZSI6ImFkbWluIiwiZXhwIjo0MTAyNDQ0ODAwfQ.";
        let mut map = HeaderMap::new();
        map.insert(
            "authorization",
            axum::http::HeaderValue::from_str(&format!("Bearer {forged}")).expect("header"),
        );
        assert!(verified_jwt_user_id(&map).is_none());
    }

    #[test]
    fn missing_token_never_yields_a_caller() {
        assert!(verified_jwt_user_id(&HeaderMap::new()).is_none());
    }

    #[test]
    fn access_token_cookie_is_extracted_for_cookie_only_sessions() {
        let mut headers = HeaderMap::new();
        headers.insert(
            axum::http::header::COOKIE,
            axum::http::HeaderValue::from_static(
                "theme=dark; gb-access-token=abc.def.ghi; csrf_token=x",
            ),
        );
        assert_eq!(cookie_access_token(&headers), Some("abc.def.ghi"));
        let mut blank = HeaderMap::new();
        blank.insert(
            axum::http::header::COOKIE,
            axum::http::HeaderValue::from_static("gb-access-token=; other=1"),
        );
        assert_eq!(cookie_access_token(&blank), None);
    }
}
