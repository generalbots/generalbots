//! Credential extraction from an HTTP request.
//!
//! # The suite API identity rule (#3313)
//!
//! `Authorization: Bearer <token>` is the **canonical** credential; the
//! header-less transports are documented fallbacks, tried only when the
//! preceding one does not resolve to a verified identity:
//!
//! 1. `Authorization: Bearer <token>` — canonical. Also `Basic user:<token>`,
//!    the only shape native calendar/mail clients can produce.
//! 2. `?token=` — browser WebSocket upgrades and iframe loads cannot set a
//!    header.
//! 3. the `gb-access-token` cookie — what `/api/auth/suite-sso` sets
//!    `HttpOnly`, so page JavaScript can neither read it nor copy it into a
//!    header. Without this fallback a browser session that signed in through
//!    the login domain looks authenticated on public routes and 401 everywhere
//!    else (the exact "half-accepted" symptom in #3313).
//! 4. the legacy `session_id` cookie.
//!
//! Every source is verified by the **same** validator: the provider chain
//! (local JWT, SaaS/cloud JWT, API key) and then the session store. No handler
//! reads a credential itself, so the rule cannot drift per endpoint.

use crate::auth_api::{config::AuthConfig, error::AuthError, types::AuthenticatedUser};
use axum::body::Body;
use uuid::Uuid;

use super::tokens::{validate_bearer_token_sync, validate_session_sync};

/// Cookie that carries the same credential as `Authorization: Bearer`.
///
/// `/api/auth/suite-sso` sets it with `HttpOnly` (see
/// `cloud_sso_handler::pages::session_cookie`), which is why the middleware —
/// not the page — has to read it.
pub const ACCESS_TOKEN_COOKIE: &str = "gb-access-token";

/// Extracts the caller's identity from the credentials a request carries.
///
/// The order is the documented identity rule at the top of this module; a later
/// source is only consulted when every earlier one fails to verify, so an
/// explicit header always describes the caller when it is valid.
///
/// `X-API-Key` is not consulted here (GHSA-jvq2). A shared key is a real
/// credential only once it has been checked against the key store or the
/// directory, which needs I/O; hashing the header and trusting its length
/// minted an `api-client` service principal for ANY 16-byte value, which
/// skipped bearer evaluation and passed the auth middleware on routes whose
/// RBAC entry says anonymous. API keys are therefore validated exclusively by
/// the async provider chain (`authenticate_with_extracted_data` →
/// `ApiKeyAuthProvider` / `ZitadelAuthProvider`).
pub fn extract_user_from_request(
    request: &axum::http::Request<Body>,
    config: &AuthConfig,
) -> Result<AuthenticatedUser, AuthError> {
    let mut last_error = None;

    let header_token = request
        .headers()
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|auth_header| {
            // `Basic user:token` is how native clients (calendar, mail) present
            // the credential, since they have no field for a bearer token.
            auth_header
                .strip_prefix(&config.bearer_prefix)
                .map(str::to_string)
                .or_else(|| super::tokens::basic_password_as_token(auth_header))
        });

    let candidates = [
        header_token,
        extract_query_token(request),
        extract_cookie_token(request, config),
    ];

    for token in candidates.into_iter().flatten() {
        match identity_from_token_sync(&token, config) {
            Ok(user) => {
                return Ok(match extract_bot_id_from_request(request, config) {
                    Some(bot_id) => user.with_authorized_bot(bot_id),
                    None => user,
                })
            }
            Err(error) => last_error = Some(error),
        }
    }

    Err(last_error.unwrap_or(AuthError::MissingToken))
}

/// Verifies one bearer-equivalent token without I/O that needs a runtime.
///
/// JWT-shaped values go through signature/expiry verification; everything else
/// is treated as a session id and must exist in the session store. This mirrors
/// the async provider chain in `authenticate_with_extracted_data`.
fn identity_from_token_sync(
    token: &str,
    config: &AuthConfig,
) -> Result<AuthenticatedUser, AuthError> {
    if super::tokens::is_jwt_format(token) {
        return validate_bearer_token_sync(token, config);
    }
    validate_session_sync(token)
}

/// Browser WebSocket clients cannot set headers; allow the bearer token via
/// `?token=` for WS upgrades (/api/terminal/ws) and XHR-delivered WebSocket
/// session bootstraps.
pub fn extract_query_token(request: &axum::http::Request<Body>) -> Option<String> {
    request
        .uri()
        .query()
        .and_then(|q| {
            q.split('&').find_map(|kv| {
                let (k, v) = kv.split_once('=')?;
                if k == "token" && !v.is_empty() {
                    Some(v)
                } else {
                    None
                }
            })
        })
        .map(|v| v.replace("%20", " ").replace("%2B", "+").trim().to_string())
        .filter(|token| !token.is_empty())
}

/// The bearer-equivalent credential carried by a cookie, if any.
///
/// `gb-access-token` is read first because it is what the suite/cloud SSO hop
/// sets; the legacy `session_id` cookie stays honoured for clients that still
/// use it.
pub fn extract_cookie_token(
    request: &axum::http::Request<Body>,
    config: &AuthConfig,
) -> Option<String> {
    extract_session_from_cookies(request, ACCESS_TOKEN_COOKIE)
        .or_else(|| extract_session_from_cookies(request, &config.session_cookie_name))
        .map(|token| token.trim().to_string())
        .filter(|token| !token.is_empty())
}

pub fn extract_bot_id_from_request(
    request: &axum::http::Request<Body>,
    config: &AuthConfig,
) -> Option<Uuid> {
    // #3642 — the value is caller-controlled and is only a *requested* scope.
    // Its consumer must call `with_authorized_bot`, never `with_current_bot`.
    request
        .headers()
        .get(&config.bot_id_header)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| Uuid::parse_str(s).ok())
}

pub fn extract_session_from_cookies(
    request: &axum::http::Request<Body>,
    cookie_name: &str,
) -> Option<String> {
    request
        .headers()
        .get(axum::http::header::COOKIE)
        .and_then(|v| v.to_str().ok())
        .and_then(|cookies| {
            cookies.split(';').find_map(|cookie| {
                let (name, value) = cookie.trim().split_once('=')?;

                if name == cookie_name {
                    Some(value.to_string())
                } else {
                    None
                }
            })
        })
}

/// The scheme of an `Authorization` header value, safe to log.
///
/// Only the leading word is returned, and only when it looks like a scheme
/// name (ASCII letters, followed by a space). A bare token, or anything else,
/// yields `"unrecognized"`, so no part of a credential ever reaches a log.
pub fn authorization_scheme(header_value: &str) -> &str {
    match header_value.split_once(' ') {
        Some((scheme, _))
            if !scheme.is_empty()
                && scheme.len() <= 16
                && scheme.bytes().all(|b| b.is_ascii_alphabetic()) =>
        {
            scheme
        }
        _ => "unrecognized",
    }
}

#[cfg(test)]
mod authorization_scheme_tests {
    use super::authorization_scheme;

    #[test]
    fn known_schemes_are_reported() {
        assert_eq!(authorization_scheme("Bearer gb_2145f351-862f"), "Bearer");
        assert_eq!(authorization_scheme("Basic dXNlcjpwYXNz"), "Basic");
    }

    #[test]
    fn a_bare_or_odd_value_reveals_nothing() {
        assert_eq!(authorization_scheme("gb_2145f351-862f-414e"), "unrecognized");
        assert_eq!(authorization_scheme("gb_2145f351 rest"), "unrecognized");
        assert_eq!(authorization_scheme(""), "unrecognized");
    }
}

/// Regression tests for GHSA-jvq2: an `X-API-Key` value alone must never mint
/// an identity, and it must not stop the bearer token from being evaluated.
#[cfg(test)]
mod api_key_header_tests {
    use super::extract_user_from_request;
    use crate::auth_api::{config::AuthConfig, error::AuthError};
    use axum::http::StatusCode;

    const UNKNOWN_KEY: &str = "0123456789abcdef";

    fn signed_bearer(secret: &str) -> String {
        let claims = serde_json::json!({
            "sub": uuid::Uuid::new_v4(),
            "email": "real@example.com",
            "roles": ["User"],
            "exp": chrono::Utc::now().timestamp() + 3600,
        });
        jsonwebtoken::encode(
            &jsonwebtoken::Header::new(jsonwebtoken::Algorithm::HS256),
            &claims,
            &jsonwebtoken::EncodingKey::from_secret(secret.as_bytes()),
        )
        .expect("test JWT encodes")
    }

    #[test]
    fn an_unknown_api_key_alone_is_a_401() {
        let config = AuthConfig::default();
        let request = axum::http::Request::builder()
            .uri("/api/chat")
            .header(config.api_key_header.as_str(), UNKNOWN_KEY)
            .body(axum::body::Body::empty())
            .expect("request builds");

        let error = extract_user_from_request(&request, &config)
            .expect_err("an unverified API key must not authenticate");
        assert!(matches!(error, AuthError::MissingToken));
        assert_eq!(error.status_code(), StatusCode::UNAUTHORIZED);
    }

    #[test]
    fn an_unknown_api_key_does_not_shadow_the_bearer_token() {
        let config = AuthConfig::default().with_jwt_secret("unit-test-secret");
        let request = axum::http::Request::builder()
            .uri("/api/chat")
            .header(config.api_key_header.as_str(), UNKNOWN_KEY)
            .header(
                axum::http::header::AUTHORIZATION,
                format!("Bearer {}", signed_bearer("unit-test-secret")),
            )
            .body(axum::body::Body::empty())
            .expect("request builds");

        let user = extract_user_from_request(&request, &config)
            .expect("the signed bearer token identifies the caller");
        assert!(user.is_authenticated());
        assert_eq!(user.email.as_deref(), Some("real@example.com"));
    }
}
