use axum::{extract::State, response::IntoResponse, Json};
use botcore::shared::state::AppState;
use botsecurity::rbac_middleware::is_admin_group_name;
use log::info;
use std::collections::HashMap;
use std::sync::Arc;

pub async fn anonymous_auth_handler(
    State(state): State<Arc<AppState>>,
    axum::extract::Query(params): axum::extract::Query<HashMap<String, String>>,
    request: axum::extract::Request,
) -> impl IntoResponse {
    let bot_name = params
        .get("bot_name")
        .cloned()
        .map_or_else(Default::default, |v| v);
    let existing_user_id = params.get("user_id").cloned();
    // Phase 1 cross-browser sync: when authenticated and no explicit session
    // is provided, reuse the user's most recent session for this bot if it
    // was active within the last 2 hours. `?new=1` forces a fresh session.
    let force_new = params.get("new").map(|v| v == "1").unwrap_or(false);

    // Resolve the real user from the suite session token (gb-access-token)
    // when present as `Authorization: Bearer <token>`.
    let (auth_user_id, auth_roles, is_authenticated) = resolve_session_user(&request);

    let user_id = if is_authenticated {
        auth_user_id.clone()
    } else {
        // Never reuse a client-supplied id for an unauthenticated caller: a
        // stale page value used to create a guest row under a real account's
        // UUID, which then scoped Drive/files to guest_*@anonymous.local.
        std::hint::black_box(existing_user_id);
        uuid::Uuid::new_v4().to_string()
    };
    let user_uuid = resolve_chat_user_uuid(&user_id);

    // #3572 — `session_id` is client-supplied and may name another account's
    // conversation. Reuse it only when its stored owner is this caller; any
    // other value (unknown id, another owner, malformed UUID) is ignored and a
    // fresh session is minted. Unauthenticated callers got a fresh `user_uuid`
    // above, so this keeps their guest flow minting new sessions as before.
    let supplied_session_id = params.get("session_id").cloned();
    // Any explicit id suppresses the "most recent session" fallback, even when
    // it is rejected: the caller asked for a conversation, and a rejected one
    // must be replaced with a new session rather than a different old one.
    let had_session_id = supplied_session_id.is_some();
    let existing_session_id = supplied_session_id.and_then(|sid| {
        let session_uuid = uuid::Uuid::parse_str(&sid).ok()?;
        let owner = state
            .session_manager
            .get_session_by_id(session_uuid)
            .ok()
            .flatten()
            .map(|sess| sess.user_id);
        if botcoresession::session_manager::session_owned_by(owner, user_uuid) {
            Some(sid)
        } else {
            if owner.is_some() {
                botlog::safe_warn!(
                    "Ignoring session {} supplied by {}: owner mismatch",
                    session_uuid,
                    user_uuid
                );
            }
            None
        }
    });
    let session_id = existing_session_id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());

    let session_uuid = match uuid::Uuid::parse_str(&session_id) {
        Ok(uuid) => uuid,
        Err(_) => uuid::Uuid::new_v4(),
    };
    if is_authenticated {
        repair_poisoned_identity(&state, user_uuid, &request);
    }

    let found_bot_id = {
        let conn = match state.conn.get() {
            Ok(c) => Some(c),
            Err(e) => {
                log::debug!("DB pool checkout failed: {e}");
                None
            }
        };
        if let Some(mut db_conn) = conn {
            use botcore::shared::models::schema::bots::dsl::*;
            use diesel::prelude::*;
            bots.filter(name.eq(&bot_name))
                .select(id)
                .first::<uuid::Uuid>(&mut db_conn)
                .ok()
                .unwrap_or_else(uuid::Uuid::nil)
        } else {
            uuid::Uuid::nil()
        }
    };

    // GHSA-x7gf-79ph-f85m — report the role held **inside the found bot's
    // tenant**, never the global one: an admin of tenant A opening tenant B's
    // bot is `user` here (execution was already tenant-scoped). A token admin
    // group claim says who the caller is, not what they may do in this tenant.
    // Anonymous callers keep the global lookup (a guest UUID holds no group).
    let claimed_admin = auth_roles.iter().any(|r| is_admin_group_name(r));
    let role = if is_authenticated {
        crate::security::user_role::resolve_user_role_for_bot(
            &state.conn,
            user_uuid,
            found_bot_id,
            None,
        )
    } else {
        crate::security::user_role::resolve_user_role(&state.conn, user_uuid)
    };

    // Phase 1: resolve to an existing recent session for authenticated users
    // so two browsers land on the same conversation and sync via the bus.
    let resolved_session_id =
        if is_authenticated && !had_session_id && !force_new && found_bot_id != uuid::Uuid::nil() {
            let sm = state.session_manager.clone();
            let sessions = sm
                .get_user_sessions(user_uuid)
                .ok()
                .map_or_else(Default::default, |v| v);
            // Filter to this bot and find the most recent one updated within 2 hours.
            let two_hours_ago = chrono::Utc::now() - chrono::Duration::hours(2);
            let recent = sessions
                .into_iter()
                .filter(|s| s.bot_id == found_bot_id)
                .filter(|s| s.updated_at > two_hours_ago)
                .max_by_key(|s| s.updated_at);
            if let Some(sess) = recent {
                Some(sess.id.to_string())
            } else {
                None
            }
        } else {
            None
        };

    let mut final_session_id = if let Some(sid) = resolved_session_id {
        sid
    } else {
        session_id.clone()
    };

    {
        let sm = state.session_manager.clone();
        if let Err(e) = sm.get_or_create_anonymous_user(Some(user_uuid)) {
            log::debug!("anonymous user creation failed: {e}");
        }
        let session_uuid = uuid::Uuid::parse_str(&final_session_id).unwrap_or(session_uuid);
        let session =
            sm.get_or_create_session_by_id(session_uuid, user_uuid, found_bot_id, "Anonymous Chat");
        if let Ok(sess) = session {
            final_session_id = sess.id.to_string();
        }
    }

    info!(
        "Anonymous auth for bot: {}, session: {}, authenticated: {}, role: {}, admin_claim: {}",
        bot_name, final_session_id, is_authenticated, role, claimed_admin
    );

    (
        axum::http::StatusCode::OK,
        Json(serde_json::json!({
            "user_id": user_id,
            "session_id": final_session_id,
            "bot_id": found_bot_id,
            "bot_name": bot_name,
            "status": if is_authenticated { "authenticated" } else { "anonymous" },
            "role": role,
            "is_authenticated": is_authenticated
        })),
    )
}

/// Resolves the chat user UUID from a raw user identifier: parses it as a
/// UUID when possible, otherwise derives a deterministic UUID from non-UUID
/// identifiers (e.g. Zitadel numeric user_id / sub claim).
pub(crate) fn resolve_chat_user_uuid(user_id: &str) -> uuid::Uuid {
    if let Ok(uuid) = uuid::Uuid::parse_str(user_id) {
        return uuid;
    }
    uuid::Uuid::new_v5(
        &uuid::Uuid::NAMESPACE_DNS,
        format!("zitadel:{user_id}").as_bytes(),
    )
}

/// A real account whose `users` row was first materialised by the anonymous
/// path carries a `guest_*@anonymous.local` email. Restore the verified email
/// from the token so Drive and file scopes address the right folder.
/// Resolves the full session identity for a suite/cloud token, including the
/// verified email needed by the guest-repair path.
fn session_identity(token: &str) -> Option<botcoredirectory::auth_routes::SessionUserData> {
    if !botcoredirectory::auth_routes::device_login_token_active(token) {
        return None;
    }
    if let Ok(cache) = botcoredirectory::auth_routes::SESSION_CACHE.try_read() {
        if let Some(user) = cache.get(token) {
            return Some(user.clone());
        }
    }
    botcoredirectory::auth_routes::session_from_persisted(token)
}

fn repair_poisoned_identity(
    state: &Arc<AppState>,
    user_uuid: uuid::Uuid,
    request: &axum::extract::Request,
) {
    use botcore::shared::models::schema::users::dsl as u;
    use diesel::prelude::*;
    let Some(token) = request_credential(request) else {
        return;
    };
    let token = token.as_str();
    // Cloud tokens are JWTs; suite tokens are opaque `gb_<uuid>_<ts>` values
    // resolved from the session cache/DB. Both carry the verified email, and
    // both must repair a guest row — otherwise an admin chat keeps the
    // workspace locked as guest_*@anonymous.local after a restart.
    //
    // #2123 — the JWT email comes from `cloud_jwt_session_user`, which checks
    // the HMAC signature and `exp` first. A raw payload decode here let a
    // forged token rewrite any guest row's identity.
    let email = if token.split('.').count() == 3 {
        cloud_jwt_session_user(token).map(|user| user.email)
    } else {
        session_identity(token).map(|user| user.email)
    };
    let Some(email) = email else { return };
    if email.trim().is_empty() {
        return;
    }
    let Ok(mut conn) = state.conn.get() else {
        return;
    };
    let repaired = diesel::update(
        u::users
            .filter(u::id.eq(user_uuid))
            .filter(u::email.like("guest\\_%@anonymous.local")),
    )
    .set((
        u::email.eq(&email),
        u::username.eq(email.split('@').next().unwrap_or("user")),
        u::updated_at.eq(chrono::Utc::now()),
    ))
    .execute(&mut conn);
    match repaired {
        Ok(count) if count > 0 => botlog::safe_info!(
            "Repaired guest identity for user {} -> {}",
            user_uuid,
            email
        ),
        _ => {}
    }
}

/// The caller's credential from HTTP headers: `Authorization: Bearer` first,
/// then the `gb-access-token` cookie the login domain sets `HttpOnly`.
///
/// Shared by route handlers (workspace tabs, conversation autotasks) so a
/// cookie-only browser session is not rejected as unauthenticated just because
/// JavaScript cannot read the HttpOnly cookie into an Authorization header.
pub(crate) fn credential_from_headers(headers: &axum::http::HeaderMap) -> Option<String> {
    let header_token = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| {
            s.strip_prefix("Bearer ")
                .or_else(|| s.strip_prefix("bearer "))
        })
        .map(str::to_string);
    if header_token.is_some() {
        return header_token;
    }
    headers
        .get(axum::http::header::COOKIE)
        .and_then(|v| v.to_str().ok())
        .and_then(|cookies| {
            cookies.split(';').find_map(|pair| {
                let (name, value) = pair.trim().split_once('=')?;
                (name == "gb-access-token" && !value.is_empty()).then(|| value.to_string())
            })
        })
}

/// The caller's credential: `Authorization: Bearer` first, then the
/// `gb-access-token` cookie the login domain sets `HttpOnly`.
///
/// The cookie transport exists because page JavaScript can neither read it nor
/// copy it into a header. `/api/auth` must therefore read it server-side, or a
/// cookie-only browser session looks signed in on public routes and anonymous
/// here — exactly the half-accepted state #3313 removed from the suite gate.
fn request_credential(request: &axum::extract::Request) -> Option<String> {
    credential_from_headers(request.headers())
}

pub(crate) fn resolve_session_user_from_headers(
    headers: &axum::http::HeaderMap,
) -> (String, Vec<String>, bool) {
    let Some(token) = credential_from_headers(headers) else {
        return (String::new(), Vec::new(), false);
    };
    match resolve_token_user(&token) {
        Some((user_id, roles)) => (user_id, roles, true),
        None => (String::new(), Vec::new(), false),
    }
}

pub(crate) fn resolve_session_user(
    request: &axum::extract::Request,
) -> (String, Vec<String>, bool) {
    resolve_session_user_from_headers(request.headers())
}

/// Resolves a raw suite/cloud token to `(user_id, roles)`. Shared by HTTP
/// auth (`/api/auth`) and the WebSocket handshake, so a socket can never be
/// opened under an identity the caller does not hold.
pub(crate) fn resolve_token_user(token: &str) -> Option<(String, Vec<String>)> {
    if token.is_empty() {
        return None;
    }
    if !botcoredirectory::auth_routes::device_login_token_active(token) {
        return None;
    }
    // A cache busy with a write (another sign-in) must not turn a valid token
    // into "no identity": fall through to the persisted sessions instead.
    if let Ok(cache) = botcoredirectory::auth_routes::SESSION_CACHE.try_read() {
        if let Some(user_data) = cache.get(token) {
            return Some((user_data.user_id.clone(), user_data.roles.clone()));
        }
    }

    // In-memory cache miss — rehydrate from the persisted login_sessions
    // table (parity with the auth middleware lookup in main.rs) so tokens
    // minted before the last restart keep their identity.
    if let Some(user_data) = botcoredirectory::auth_routes::session_from_persisted(token) {
        return Some((user_data.user_id.clone(), user_data.roles.clone()));
    }

    // Not an SSO-session token — try the cloud management JWT (signed with the
    // SaaS secret, subject = Zitadel user id). Verified signature required;
    // roles are resolved later through RBAC group membership.
    let (user_id, roles, ok) = resolve_cloud_jwt_user(token);
    ok.then_some((user_id, roles))
}

/// #1364 — verifies a bearer token as a cloud management JWT and maps it to
/// a session user for `/api/auth/me`. Same HMAC check as
/// `resolve_cloud_jwt_user`, but returns the full identity the sidebar
/// needs (name/email/org from the JWT claims).
pub(crate) fn cloud_jwt_session_user(
    token: &str,
) -> Option<botcoredirectory::auth_routes::SessionUserData> {
    // #2140 — one resolver, failing closed: no secret means no identity.
    let secret = match botsecurity_core::verified_jwt::resolve_saas_jwt_secret() {
        Ok(secret) => secret,
        Err(error) => {
            log::error!("cloud-jwt session: {error}");
            return None;
        }
    };

    let parts: Vec<&str> = token.split('.').collect();
    if parts.len() != 3 {
        return None;
    }
    let signing_input = format!("{}.{}", parts[0], parts[1]);
    let expected = base64_url_decode_impl(parts[2])?;

    // #2908 — constant-time signature comparison: never `!=` on HMAC bytes.
    if !verify_hmac_signature(&secret, &signing_input, &expected) {
        return None;
    }
    let payload_json = base64_url_decode_impl(parts[1])?;
    let payload: serde_json::Value = serde_json::from_slice(&payload_json).ok()?;
    let sub = payload.get("sub").and_then(|v| v.as_str()).unwrap_or("");
    if sub.is_empty() {
        return None;
    }
    // Require a present, unexpired `exp` claim (GHSA-w75j-gh4m-v8wr). An
    // optional check let a token with no expiry stay valid forever on the
    // public self-authenticating routes; the sibling verifiers already require
    // it, so this resolver must too.
    let Some(exp) = payload.get("exp").and_then(|v| v.as_i64()) else {
        log::warn!("cloud-jwt session: token has no exp claim");
        return None;
    };
    if chrono::Utc::now().timestamp() >= exp {
        return None;
    }
    let email = payload
        .get("email")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    // #2631/#2830 — this resolver is a synchronous fn pointer and cannot await
    // the Redis blacklist, but the local mirror alone only covers logouts
    // handled by this instance. `is_revoked_sync` also reads the shared store
    // so a revocation on another instance is honoured here as well.
    if let Some(jti) = payload.get("jti").and_then(|v| v.as_str()) {
        if crate::security::botsecurity_auth::jwt::revocation::is_revoked_sync(jti) {
            return None;
        }
    }
    let name = email.split('@').next().unwrap_or("User").to_string();
    Some(botcoredirectory::auth_routes::SessionUserData {
        user_id: sub.to_string(),
        username: name,
        email,
        first_name: None,
        last_name: None,
        display_name: payload
            .get("name")
            .and_then(|v| v.as_str())
            .map(ToString::to_string),
        organization_id: payload
            .get("org_id")
            .and_then(|v| v.as_str())
            .map(ToString::to_string),
        roles: Vec::new(),
        bucket: None,
        created_at: chrono::Utc::now().timestamp(),
    })
}

/// Validates a cloud management JWT (HMAC-SHA256, SaaS secret) and returns
/// the verified subject (Zitadel user id) as the chat user identity.
fn resolve_cloud_jwt_user(token: &str) -> (String, Vec<String>, bool) {
    // #2140 — one resolver, failing closed: no secret means no identity.
    let secret = match botsecurity_core::verified_jwt::resolve_saas_jwt_secret() {
        Ok(secret) => secret,
        Err(error) => {
            log::error!("cloud-jwt user: {error}");
            return (String::new(), Vec::new(), false);
        }
    };

    let parts: Vec<&str> = token.split('.').collect();
    if parts.len() != 3 {
        return (String::new(), Vec::new(), false);
    }
    let signing_input = format!("{}.{}", parts[0], parts[1]);
    let expected = match base64_url_decode_impl(parts[2]) {
        Some(sig) => sig,
        None => return (String::new(), Vec::new(), false),
    };

    // #2908 — constant-time signature comparison: never `!=` on HMAC bytes.
    if !verify_hmac_signature(&secret, &signing_input, &expected) {
        return (String::new(), Vec::new(), false);
    }

    let payload_json = match base64_url_decode_impl(parts[1]) {
        Some(bytes) => bytes,
        None => return (String::new(), Vec::new(), false),
    };
    let Ok(payload) = serde_json::from_slice::<serde_json::Value>(&payload_json) else {
        return (String::new(), Vec::new(), false);
    };
    let sub = payload.get("sub").and_then(|v| v.as_str()).unwrap_or("");
    if sub.is_empty() {
        return (String::new(), Vec::new(), false);
    }
    // Require a present, unexpired `exp` claim (GHSA-w75j-gh4m-v8wr). This
    // resolver is the identity gate on the public self-authenticating routes;
    // without the check a revoked-by-age token kept working until it was
    // removed from every log and referrer.
    let Some(exp) = payload.get("exp").and_then(|v| v.as_i64()) else {
        log::warn!("cloud-jwt user: token has no exp claim");
        return (String::new(), Vec::new(), false);
    };
    if chrono::Utc::now().timestamp() >= exp {
        return (String::new(), Vec::new(), false);
    }
    // #2631/#2830 — do not resolve a just-logged-out JWT into a chat identity.
    // `is_revoked_sync` covers both this instance's local mirror and the shared
    // blacklist written by any other instance.
    if let Some(jti) = payload.get("jti").and_then(|v| v.as_str()) {
        if crate::security::botsecurity_auth::jwt::revocation::is_revoked_sync(jti) {
            return (String::new(), Vec::new(), false);
        }
    }
    info!(
        "Cloud JWT verified for chat session: sub={}...",
        botlib::text::truncate_at_char_boundary(sub, 24)
    );
    (sub.to_string(), Vec::new(), true)
}

/// Constant-time HS256 signature verification (#2908); `==`/`!=` on HMAC
/// bytes short-circuits and leaks the matching prefix via timing.
fn verify_hmac_signature(secret: &str, signing_input: &str, expected: &[u8]) -> bool {
    use hmac::{Hmac, Mac};
    use sha2::Sha256;
    type HmacSha256 = Hmac<Sha256>;
    if secret.is_empty() {
        return false;
    }
    let Ok(mut mac) = HmacSha256::new_from_slice(secret.as_bytes()) else {
        return false;
    };
    mac.update(signing_input.as_bytes());
    let computed = mac.finalize().into_bytes();
    botsecurity_core::constant_time::eq(computed.as_slice(), expected)
}

fn base64_url_decode_impl(input: &str) -> Option<Vec<u8>> {
    use base64::{engine::general_purpose, Engine as _};
    let raw = input.replace('-', "+").replace('_', "/");
    let raw = match raw.len() % 4 {
        2 => format!("{raw}=="),
        3 => format!("{raw}="),
        0 => raw,
        _ => return None,
    };
    general_purpose::STANDARD.decode(raw).ok()
}

#[cfg(test)]
mod tests {
    use super::verify_hmac_signature;
    use hmac::{Hmac, Mac};
    use sha2::Sha256;

    const SECRET: &str = "test-saas-jwt-secret";
    const SIGNING_INPUT: &str = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiJ1c2VyLTEifQ";

    fn expected_signature(input: &str) -> Vec<u8> {
        let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(SECRET.as_bytes())
            .expect("HMAC-SHA256 accepts keys of any length");
        mac.update(input.as_bytes());
        mac.finalize().into_bytes().to_vec()
    }

    #[test]
    fn equal_signatures_are_accepted() {
        let signature = expected_signature(SIGNING_INPUT);
        assert!(verify_hmac_signature(SECRET, SIGNING_INPUT, &signature));
    }

    #[test]
    fn unequal_signatures_are_rejected() {
        let mut signature = expected_signature(SIGNING_INPUT);
        signature[0] ^= 0x01;
        assert!(!verify_hmac_signature(SECRET, SIGNING_INPUT, &signature));
    }

    #[test]
    fn different_length_signatures_are_rejected() {
        let signature = expected_signature(SIGNING_INPUT);
        let truncated = &signature[..signature.len() - 1];
        assert!(!verify_hmac_signature(SECRET, SIGNING_INPUT, truncated));
        assert!(!verify_hmac_signature(SECRET, SIGNING_INPUT, &[]));
    }
}
