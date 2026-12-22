use super::*;

pub async fn logout(
    State(_state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
) -> axum::response::Response {
    let outcome = revoke_presented_tokens(&headers).await;
    logout_response(outcome, &headers)
}

/// Builds the logout response and attaches the credential-clearing
/// `Set-Cookie` headers on every path — including a failed revocation — so a
/// browser that asked to sign out can never keep a cookie the server already
/// refused to honour.
fn logout_response(
    outcome: Result<(), (StatusCode, Json<ErrorResponse>)>,
    headers: &axum::http::HeaderMap,
) -> axum::response::Response {
    let mut response = match outcome {
        Ok(()) => Json(LogoutResponse {
            success: true,
            message: "Logged out successfully".to_string(),
        })
        .into_response(),
        Err(error) => error.into_response(),
    };
    for cookie in botsecurity::botsecurity_auth::sso_cookie::clearing_set_cookies(headers) {
        response.headers_mut().append(header::SET_COOKIE, cookie);
    }
    response
}

/// Revokes every credential the request presents: `Authorization: Bearer` and
/// the `HttpOnly` `gb-access-token` cookie the SSO hop sets.
///
/// Both transports are revoked so one copy cannot outlive the other; a logout
/// that only addressed the header left the cookie authenticating every
/// `/api/files/*` call from a page that already showed "Sign in".
async fn revoke_presented_tokens(
    headers: &axum::http::HeaderMap,
) -> Result<(), (StatusCode, Json<ErrorResponse>)> {
    let mut first_error = None;
    for token in presented_tokens(headers) {
        if let Err(error) = revoke_token(&token).await {
            first_error.get_or_insert(error);
        }
    }
    match first_error {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

/// Distinct credentials carried by the request, header first then cookies.
/// A host-only and domain cookie can coexist during a scope migration.
fn presented_tokens(headers: &axum::http::HeaderMap) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    bearer_tokens(headers)
        .chain(access_token_cookies(headers))
        .filter(|value| seen.insert(*value))
        .map(str::to_owned)
        .collect()
}

fn bearer_tokens(headers: &axum::http::HeaderMap) -> impl Iterator<Item = &str> {
    headers
        .get_all(header::AUTHORIZATION)
        .into_iter()
        .filter_map(|field| {
            let (scheme, token) = field.to_str().ok()?.split_once(' ')?;
            let token = token.trim();
            (scheme.eq_ignore_ascii_case("Bearer") && !token.is_empty()).then_some(token)
        })
}

fn access_token_cookies(headers: &axum::http::HeaderMap) -> impl Iterator<Item = &str> {
    use botsecurity::botsecurity_auth::sso_cookie::ACCESS_TOKEN_COOKIE;

    headers
        .get_all(header::COOKIE)
        .into_iter()
        .filter_map(|field| field.to_str().ok())
        .flat_map(|cookies| cookies.split(';'))
        .filter_map(|pair| {
            let (name, value) = pair.trim().split_once('=')?;
            let value = value.trim();
            (name == ACCESS_TOKEN_COOKIE && !value.is_empty()).then_some(value)
        })
}

/// Logout consumes all distinct credentials. Identity resolution selects
/// one unambiguous credential, with explicit Bearer authentication first.
fn current_session_token(headers: &axum::http::HeaderMap) -> Option<String> {
    fn unique<'a>(mut tokens: impl Iterator<Item = &'a str>) -> Option<String> {
        let first = tokens.next()?;
        tokens.all(|token| token == first).then(|| first.to_owned())
    }

    if headers.contains_key(header::AUTHORIZATION) {
        unique(bearer_tokens(headers))
    } else {
        unique(access_token_cookies(headers))
    }
}

fn revocation_result(complete: bool) -> Result<(), (StatusCode, Json<ErrorResponse>)> {
    if complete {
        Ok(())
    } else {
        Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorResponse {
                error: "Could not revoke token".to_string(),
                details: None,
            }),
        ))
    }
}

/// Revokes one credential: the opaque session (cache + persisted store) and,
/// for a cloud JWT, its `jti` on the shared blacklist.
///
/// #2631 — removing the opaque session is not enough: the cloud JWT itself is
/// accepted by every API route until `exp`. The jti goes onto the shared
/// blacklist with the token's remaining TTL so a stolen copy is rejected
/// immediately, on this and every other instance.
async fn revoke_token(token_str: &str) -> Result<(), (StatusCode, Json<ErrorResponse>)> {
    if SESSION_CACHE.write().await.remove(token_str).is_some() {
        info!("User logged out, session removed from cache");
    } else {
        info!("User logged out (session was not in cache)");
    }
    let persisted = super::set_external_token_verifier::revoke_persisted_session(token_str);
    // A concurrent cache miss may have reloaded the session before deletion.
    SESSION_CACHE.write().await.remove(token_str);

    if token_str.split('.').count() != 3 {
        return revocation_result(persisted);
    }

    use botsecurity::botsecurity_auth::jwt::revocation;

    let verified = botsecurity::botsecurity_core::verified_jwt::verify_saas_jwt(token_str)
        .map_err(|_| {
            warn!("logout: presented JWT could not be verified");
            (
                StatusCode::UNAUTHORIZED,
                Json(ErrorResponse {
                    error: "Invalid or expired token".to_string(),
                    details: None,
                }),
            )
        })?;
    match verified.jti.as_deref() {
        Some(jti) => {
            let entry = revocation::revocation_entry(jti, verified.exp, chrono::Utc::now());
            let stored = revocation::global_blacklist().insert(entry).await;
            // Refuse the credential here even if the shared write failed.
            revocation::record_local_revocation(jti);
            if stored.is_err() {
                log::error!("logout: failed to persist JWT revocation");
                return revocation_result(false);
            }
            info!("logout: revoked JWT (jti on shared blacklist)");
        }
        None => {
            // Legacy pre-#2631 token: no jti, so it cannot be revoked
            // individually. Its session is gone and it expires at exp.
            warn!("logout: JWT has no jti claim; it stays valid until exp");
        }
    }
    revocation_result(persisted)
}

pub async fn get_current_user(
    State(_state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
) -> Json<CurrentUserResponse> {
    let session_token = current_session_token(&headers);

    match session_token.as_deref() {
        None => {
            info!("get_current_user: no unambiguous credential, returning anonymous user");
            Json(CurrentUserResponse {
                id: None,
                username: None,
                email: None,
                first_name: None,
                last_name: None,
                display_name: None,
                roles: None,
                organization_id: None,
                bucket: None,
                avatar_url: None,
                is_anonymous: true,
            })
        }
        Some(session_token) => {
            // #2766 — never emit token material (not even a 20-char prefix).
            // Only the length and a one-way fingerprint are logged.
            info!("{}", session_lookup_log_message(session_token));

            let cache = SESSION_CACHE.read().await;
            // Clone the entry so the read guard's borrow ends before any write
            // lock is taken for TTL eviction (E0505: cannot drop while borrowed).
            if let Some(user_data) = cache.get(session_token).cloned() {
                if session_expired(&user_data) {
                    drop(cache);
                    info!("get_current_user: session expired (TTL exceeded) - removing {}", user_data.email);
                    let mut cache = SESSION_CACHE.write().await;
                    cache.remove(session_token);
                    remove_persisted_session(session_token);
                    return Json(CurrentUserResponse {
                        id: None,
                        username: None,
                        email: None,
                        first_name: None,
                        last_name: None,
                        display_name: None,
                        roles: None,
                        organization_id: None,
                        bucket: None,
                        avatar_url: None,
                        is_anonymous: true,
                    });
                }
                info!("get_current_user: found cached session for user: {}", user_data.email);
                return Json(CurrentUserResponse {
                    id: Some(user_data.user_id),
                    username: Some(user_data.username),
                    email: Some(user_data.email),
                    first_name: user_data.first_name,
                    last_name: user_data.last_name,
                    display_name: user_data.display_name,
                    roles: Some(user_data.roles),
                    organization_id: user_data.organization_id,
                    bucket: user_data.bucket,
                    avatar_url: None,
                    is_anonymous: false,
                });
            }
            drop(cache);

            // Cache miss: rehydrate from the persisted `login_sessions` table so
            // sessions survive server restarts instead of silently logging users out.
            if let Some(user_data) = session_from_persisted(session_token) {
                if session_expired(&user_data) {
                    info!("get_current_user: persisted session expired - removing {}", user_data.email);
                    remove_persisted_session(session_token);
                    return Json(CurrentUserResponse {
                        id: None,
                        username: None,
                        email: None,
                        first_name: None,
                        last_name: None,
                        display_name: None,
                        roles: None,
                        organization_id: None,
                        bucket: None,
                        avatar_url: None,
                        is_anonymous: true,
                    });
                }
                info!("get_current_user: rehydrated persisted session for user: {}", user_data.email);
                {
                    let mut cache = SESSION_CACHE.write().await;
                    cache.insert(session_token.to_string(), user_data.clone());
                }
                Json(CurrentUserResponse {
                    id: Some(user_data.user_id.clone()),
                    username: Some(user_data.username.clone()),
                    email: Some(user_data.email.clone()),
                    first_name: user_data.first_name.clone(),
                    last_name: user_data.last_name.clone(),
                    display_name: user_data.display_name.clone(),
                    roles: Some(user_data.roles.clone()),
                    organization_id: user_data.organization_id.clone(),
                    bucket: user_data.bucket.clone(),
                    avatar_url: None,
                    is_anonymous: false,
                })
            } else if let Some(user_data) = resolve_cloud_bearer(session_token) {
                // #1364 — not a suite session token: it may still be a cloud
                // management JWT (SaaS surface). Resolve it through the wired
                // external verifier so signed-in cloud users see their identity
                // in the suite sidebar instead of a stale "Sign in" affordance.
                info!("get_current_user: resolved external (cloud JWT) bearer");
                Json(CurrentUserResponse {
                    id: Some(user_data.user_id),
                    username: Some(user_data.username),
                    email: Some(user_data.email),
                    first_name: user_data.first_name,
                    last_name: user_data.last_name,
                    display_name: user_data.display_name,
                    roles: Some(user_data.roles),
                    organization_id: user_data.organization_id,
                    bucket: user_data.bucket,
                    avatar_url: None,
                    is_anonymous: false,
                })
            } else {
                info!("get_current_user: session not found in cache or persisted store - returning anonymous user");
                Json(CurrentUserResponse {
                    id: None,
                    username: None,
                    email: None,
                    first_name: None,
                    last_name: None,
                    display_name: None,
                    roles: None,
                    organization_id: None,
                    bucket: None,
                    avatar_url: None,
                    is_anonymous: true,
                })
            }
        }
    }
}

/// Short, non-reversible fingerprint of a secret for log correlation (#2634).
/// The raw token is never emitted, so a clear-text credential cannot reach
/// stdout/journald. A stable hash keeps "same token retried" traceable without
/// exposing the token itself.
pub(super) fn redact_session_token(token: &str) -> String {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    token.hash(&mut hasher);
    format!("redacted:{:016x}", hasher.finish())
}

/// Builds the exact INFO payload emitted for a session-token lookup (#2766).
/// Only the token length and the one-way fingerprint from
/// [`redact_session_token`] are included — no prefix, suffix or any other
/// token material — so a clear-text credential can never reach
/// stdout/journald. Kept as a pure function so tests can assert on the exact
/// string that `info!` logs without installing a global logger.
fn session_lookup_log_message(token: &str) -> String {
    format!(
        "get_current_user: looking up session token (len={}, fingerprint={})",
        token.len(),
        redact_session_token(token)
    )
}

#[cfg(test)]
#[path = "logout_tests.rs"]
mod tests;
