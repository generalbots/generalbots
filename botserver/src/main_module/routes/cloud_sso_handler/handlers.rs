//! The three SSO/login handlers and their payload types.

use axum::{
    extract::{Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{Html, Response},
    Json,
};
use botcore::shared::state::AppState;
use botcoredirectory::auth_routes::{session_from_persisted, SESSION_CACHE};
use botsecurity_auth::sso_cookie::request_host;
use botsecurity_core::verified_jwt::{verify_hs256_jwt, JwtVerifyError, VerifiedJwt};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

use super::jwt::{base64_url_decode, base64_url_encode, jwt_sign_inner};
use super::pages::{
    redirect_needs_js_token, redirect_to_login, sanitize_redirect, session_cookie, sso_html,
};
use super::session::{create_suite_session, resolve_session_roles};

#[derive(Debug, Deserialize)]
pub struct SsoRequest {
    pub cloud_token: String,
}

#[derive(Debug, Serialize)]
pub struct SsoResponse {
    pub access_token: String,
    pub email: String,
    pub user_id: String,
}

fn jwt_error_key_status(error: &JwtVerifyError) -> (&'static str, StatusCode) {
    let key = match error {
        JwtVerifyError::Malformed
        | JwtVerifyError::InvalidHeader
        | JwtVerifyError::UnsupportedAlgorithm
        | JwtVerifyError::InvalidSignature => "error-token-signature-invalid",
        JwtVerifyError::InvalidPayload => "error-token-payload-invalid",
        JwtVerifyError::MissingSubject
        | JwtVerifyError::MissingExpiry
        | JwtVerifyError::Expired
        | JwtVerifyError::NotYetValid => "error-token-invalid-format",
        JwtVerifyError::MissingSecret => "error-token-signing-failed",
    };
    let status = match error {
        JwtVerifyError::MissingSecret => StatusCode::INTERNAL_SERVER_ERROR,
        JwtVerifyError::InvalidPayload => StatusCode::BAD_REQUEST,
        _ => StatusCode::UNAUTHORIZED,
    };
    (key, status)
}

fn required_email(claims: &VerifiedJwt) -> Option<String> {
    claims
        .email
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToString::to_string)
}

fn verified_org_id(claims: &VerifiedJwt) -> Option<String> {
    claims.org_id.map(|id| id.to_string())
}

/// Returns true when the token's `jti` is on the shared revocation blacklist.
///
/// `verify_hs256_jwt` checks signature/expiry but knows nothing about logout.
/// Every path that mints a *new* suite session from a cloud JWT must consult
/// the same blacklist as the normal SaaS provider (#7c77), otherwise a copied
/// token keeps working after logout until its original `exp`.
fn revoked_cloud_token(claims: &VerifiedJwt) -> bool {
    let Some(jti) = claims.jti.as_deref() else {
        // Legacy pre-#2631 token: not revocable, but still bounded by `exp`.
        return false;
    };
    if crate::security::botsecurity_auth::jwt::revocation::is_revoked_sync(jti) {
        log::warn!("sso: JWT rejected: jti is on the revocation blacklist");
        return true;
    }
    false
}

/// POST /api/auth/cloud-sso
///
/// Exchanges a Cloud JWT for a Suite session token.
/// The JWT signature, algorithm, identity claims and expiry are fully
/// verified (#2364, #2365) — invalid, expired or incomplete tokens are
/// rejected and never mapped onto a shared identity.
pub async fn handle_cloud_sso(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Json(req): Json<SsoRequest>,
) -> Result<Json<SsoResponse>, (StatusCode, Json<serde_json::Value>)> {
    let locale = botcore::i18n::locale_from_headers(&headers);
    let jwt_secret =
        botsecurity_core::verified_jwt::resolve_saas_jwt_secret().map_err(|error| {
            log::error!("cloud-sso: {error}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(botcore::i18n::error_body(
                    &locale,
                    "error-token-signing-failed",
                )),
            )
        })?;

    let verified = verify_hs256_jwt(&req.cloud_token, &jwt_secret).map_err(|error| {
        log::warn!("cloud-sso: JWT rejected: {error}");
        let (key, status) = jwt_error_key_status(&error);
        (status, Json(botcore::i18n::error_body(&locale, key)))
    })?;

    let email = required_email(&verified).ok_or_else(|| {
        log::warn!("cloud-sso: JWT rejected: missing email claim");
        (
            StatusCode::UNAUTHORIZED,
            Json(botcore::i18n::error_body(
                &locale,
                "error-token-invalid-format",
            )),
        )
    })?;
    if revoked_cloud_token(&verified) {
        return Err((
            StatusCode::UNAUTHORIZED,
            Json(botcore::i18n::error_body(
                &locale,
                "error-token-invalid-format",
            )),
        ));
    }
    let user_id = verified.sub.clone();

    let roles = resolve_session_roles(&state, &user_id);
    let api_token =
        create_suite_session(&email, &user_id, None, roles, verified_org_id(&verified)).await;

    Ok(Json(SsoResponse {
        access_token: api_token,
        email,
        user_id,
    }))
}

/// Host of a `Referer` header, reduced like [`request_host`].
fn referer_host(headers: &HeaderMap) -> Option<String> {
    let raw = headers.get(header::REFERER)?.to_str().ok()?.trim();
    if raw.is_empty() {
        return None;
    }
    url::Url::parse(raw).ok()?.host_str().map(str::to_string)
}

/// Whether the opaque `gb_*` hop was a browser-initiated same-site navigation.
///
/// GHSA-4632-79jh-vx6g — the opaque branch answered any caller with the
/// credential `Set-Cookie`, so a cross-site page or a server-side `fetch` that
/// learned the URL could mint a session. Accept `Sec-Fetch-Site` values
/// `same-origin`, `same-site` and `none` (address-bar load); without the
/// header, `Referer` must name this same host.
fn same_site_navigation(headers: &HeaderMap) -> bool {
    match headers
        .get("sec-fetch-site")
        .and_then(|value| value.to_str().ok())
        .map(|value| value.trim().to_ascii_lowercase())
    {
        Some(value) => matches!(value.as_str(), "same-origin" | "same-site" | "none"),
        None => match referer_host(headers) {
            Some(host) => request_host(headers).is_some_and(|request| request == host),
            None => false,
        },
    }
}

#[derive(Debug, Deserialize)]
pub struct SuiteSsoQuery {
    pub token: String,
    pub redirect: String,
}

/// GET /api/auth/suite-sso
///
/// Server-side SSO hop: validates a Cloud JWT (signature, exp, identity
/// claims) or a previously minted opaque `gb_*` Suite token, stores the
/// suite token in localStorage via HTML+script, then redirects to a clean
/// URL. Invalid, expired or incomplete credentials are rejected (#2364, #2365).
/// The opaque branch additionally requires a browser-initiated same-site
/// navigation (GHSA-4632-79jh-vx6g); the JWT branch is the cloud→tenant path
/// and stays usable by the redirect that initiates it.
pub async fn handle_suite_sso(
    State(state): State<Arc<AppState>>,
    Query(query): Query<SuiteSsoQuery>,
    headers: HeaderMap,
) -> Result<Response, StatusCode> {
    let jwt_secret = match botsecurity_core::verified_jwt::resolve_saas_jwt_secret() {
        Ok(secret) => secret,
        Err(error) => {
            log::error!("suite-sso: {error}");
            return Err(StatusCode::INTERNAL_SERVER_ERROR);
        }
    };

    let parts: Vec<&str> = query.token.split('.').collect();

    // #1660 — `/api/auth/login` issues opaque `gb_<uuid>_<ts>` session tokens,
    // not JWTs. Validate those against the directory session store and hand
    // the same token to the suite; never answer the main frame with a 400.
    if parts.len() != 3 {
        // GHSA-4632-79jh-vx6g — the opaque `gb_*` token is a browser session,
        // not a bearer credential for arbitrary callers. Reject a cross-site
        // or non-browser hop before the token is looked up and before any
        // `Set-Cookie` can leave this handler.
        if !same_site_navigation(&headers) {
            log::warn!("suite-sso: opaque token hop rejected: not a same-site navigation");
            return Ok(redirect_to_login("invalid_token"));
        }
        if !query.token.starts_with("gb_") {
            return Ok(redirect_to_login("invalid_token"));
        }
        let valid = {
            let cache = SESSION_CACHE.read().await;
            match cache.get(&query.token) {
                Some(session) => chrono::Utc::now().timestamp() - session.created_at < 3600,
                // Cache miss after a restart: fall back to the persisted
                // login_sessions row the auth middleware would use.
                None => session_from_persisted(&query.token)
                    .map(|session| chrono::Utc::now().timestamp() - session.created_at < 3600)
                    .unwrap_or(false),
            }
        };
        if !valid {
            return Ok(redirect_to_login("session_expired"));
        }
        let redirect = sanitize_redirect(&query.redirect);
        let store_token = redirect_needs_js_token(&redirect, request_host(&headers).as_deref());
        return Ok(session_cookie(
            query.token.clone(),
            Html(sso_html(&query.token, &redirect, store_token)),
        ));
    }

    let verified = match verify_hs256_jwt(&query.token, &jwt_secret) {
        Ok(claims) => claims,
        Err(error) => {
            log::warn!("suite-sso: JWT rejected: {error}");
            return Ok(redirect_to_login("invalid_token"));
        }
    };

    let Some(email) = required_email(&verified) else {
        log::warn!("suite-sso: JWT rejected: missing email claim");
        return Ok(redirect_to_login("invalid_token"));
    };
    if revoked_cloud_token(&verified) {
        return Ok(redirect_to_login("invalid_token"));
    }
    let user_id = verified.sub.clone();
    let bucket = decode_jwt_claim_string(&query.token, "bucket");

    let roles = resolve_session_roles(&state, &user_id);
    let suite_token =
        create_suite_session(&email, &user_id, bucket, roles, verified_org_id(&verified)).await;
    let redirect = sanitize_redirect(&query.redirect);
    let store_token = redirect_needs_js_token(&redirect, request_host(&headers).as_deref());
    let html = Html(sso_html(&suite_token, &redirect, store_token));
    Ok(session_cookie(suite_token, html))
}

fn decode_jwt_claim_string(token: &str, claim: &str) -> Option<String> {
    let payload_b64 = token.split('.').nth(1)?;
    let payload_bytes = base64_url_decode(payload_b64).ok()?;
    let claims: serde_json::Value = serde_json::from_slice(&payload_bytes).ok()?;
    claims
        .get(claim)
        .and_then(|v| v.as_str())
        .map(str::to_string)
}

/// POST /api/auth/unified-login
///
/// Unified login returning both Suite (session cache) and Cloud (JWT) tokens.
/// Accepts `{ cloud_token }` and exchanges it only after full JWT
/// verification (signature, exp, identity claims) (#2364, #2365).
pub async fn handle_unified_login(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Json(body): Json<serde_json::Value>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let locale = botcore::i18n::locale_from_headers(&headers);
    let jwt_secret =
        botsecurity_core::verified_jwt::resolve_saas_jwt_secret().map_err(|error| {
            log::error!("cloud-sso: {error}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(botcore::i18n::error_body(
                    &locale,
                    "error-token-signing-failed",
                )),
            )
        })?;

    let Some(cloud_token_in) = body.get("cloud_token").and_then(|v| v.as_str()) else {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(botcore::i18n::error_body(
                &locale,
                "error-cloud-token-required",
            )),
        ));
    };

    let verified = verify_hs256_jwt(cloud_token_in, &jwt_secret).map_err(|error| {
        log::warn!("unified-login: JWT rejected: {error}");
        let (key, status) = jwt_error_key_status(&error);
        (status, Json(botcore::i18n::error_body(&locale, key)))
    })?;
    let email = required_email(&verified).ok_or_else(|| {
        log::warn!("unified-login: JWT rejected: missing email claim");
        (
            StatusCode::UNAUTHORIZED,
            Json(botcore::i18n::error_body(
                &locale,
                "error-token-invalid-format",
            )),
        )
    })?;
    let user_id = verified.sub.clone();
    let org_scope = verified_org_id(&verified);
    if revoked_cloud_token(&verified) {
        return Err((
            StatusCode::UNAUTHORIZED,
            Json(botcore::i18n::error_body(
                &locale,
                "error-token-invalid-format",
            )),
        ));
    }

    let roles = resolve_session_roles(&state, &user_id);
    let suite_token = create_suite_session(&email, &user_id, None, roles, org_scope).await;

    // Sign Cloud JWT
    let header = serde_json::json!({"alg": "HS256", "typ": "JWT"});
    // #2631/#7c77 — every minted token carries a `jti` so logout can revoke it
    // in the shared blacklist; a token without one stays valid until `exp`.
    let jti = crate::security::botsecurity_auth::jwt::revocation::generate_jti();
    let payload = serde_json::json!({
        "sub": user_id,
        "email": email,
        "exp": chrono::Utc::now().timestamp() + 3600,
        "jti": jti,
    });
    let header_b64 = base64_url_encode(&serde_json::to_vec(&header).map_or_else(
        |_| {
            log::warn!("defaulting after error at {}:{}", file!(), line!());
            Default::default()
        },
        |v| v,
    ));
    let payload_b64 = base64_url_encode(&serde_json::to_vec(&payload).map_or_else(
        |_| {
            log::warn!("defaulting after error at {}:{}", file!(), line!());
            Default::default()
        },
        |v| v,
    ));
    let sig = jwt_sign_inner(
        &format!("{}.{}", header_b64, payload_b64),
        jwt_secret.as_bytes(),
    )
    .map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({
                "error": botsecurity::error_sanitizer::log_and_sanitize_json(
                    &e,
                    "main_module::routes::cloud_sso_handler",
                    None
                )
            })),
        )
    })?;
    let cloud_token = format!("{}.{}.{}", header_b64, payload_b64, sig);

    Ok(Json(serde_json::json!({
        "access_token": suite_token,
        "cloud_token": cloud_token,
        "email": email,
        "user_id": user_id,
        "success": true,
    })))
}

#[cfg(test)]
mod navigation_tests {
    use super::same_site_navigation;
    use axum::http::{header, HeaderMap, HeaderValue};

    const HOST: &str = "pragmatismo.generalbots.org";

    fn headers(fetch_site: Option<&'static str>, referer: Option<&'static str>) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert("x-forwarded-host", HeaderValue::from_static(HOST));
        if let Some(value) = fetch_site {
            headers.insert("sec-fetch-site", HeaderValue::from_static(value));
        }
        if let Some(value) = referer {
            headers.insert(header::REFERER, HeaderValue::from_static(value));
        }
        headers
    }

    #[test]
    fn only_browser_initiated_same_site_hops_pass() {
        let cases = [
            (Some("same-origin"), None, true),
            (Some("same-site"), None, true),
            (Some("none"), None, true),
            (Some(" SAME-SITE "), None, true),
            (Some("cross-site"), None, false),
            (Some("cross-site"), Some("https://pragmatismo.generalbots.org/"), false),
            (Some("other"), None, false),
            (None, Some("https://pragmatismo.generalbots.org:3000/drive"), true),
            (None, Some("https://PRAGMATISMO.generalbots.org/"), true),
            (None, Some("https://evil.example/drive"), false),
            (None, Some("https://pragmatismo.generalbots.org.evil.example/"), false),
            (None, Some("not a url"), false),
            (None, Some(""), false),
            (None, None, false),
        ];
        for (fetch_site, referer, expected) in cases {
            assert_eq!(
                same_site_navigation(&headers(fetch_site, referer)),
                expected,
                "{fetch_site:?} {referer:?}"
            );
        }
        // No Host/x-forwarded-host: the Referer fallback cannot be judged.
        let mut hostless = headers(None, Some("https://pragmatismo.generalbots.org/"));
        hostless.remove("x-forwarded-host");
        assert!(!same_site_navigation(&hostless));
    }
}
