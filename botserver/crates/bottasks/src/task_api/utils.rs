use axum::http::HeaderMap;
use diesel::prelude::*;
use uuid::Uuid;

use crate::state::TasksState;

/// Raw session value carried by `x-session-id` or a `session_id=` cookie.
fn session_value(headers: &HeaderMap) -> Option<&str> {
    let session_val = headers
        .get("x-session-id")
        .or_else(|| headers.get("cookie"))
        .and_then(|v| v.to_str().ok())?;

    Some(
        session_val
            .split(';')
            .find(|s| s.trim().starts_with("session_id="))
            .map(|s| s.trim().strip_prefix("session_id=").unwrap_or(s).trim())
            .unwrap_or(session_val),
    )
}

/// Opaque suite credentials (`gb_*`) as a Bearer header or `gb-access-token`
/// cookie.
///
/// Every other suite API authenticates these; Tasks only read a legacy
/// `session_id`, so a valid suite session got a 200 with
/// `{"error":"Session lookup error: Record not found"}`.
fn opaque_token(headers: &HeaderMap) -> Option<String> {
    if let Some(token) = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        return Some(token.to_string());
    }
    headers
        .get_all("cookie")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|raw| raw.split(';'))
        .find_map(|part| {
            let (name, value) = part.trim().split_once('=')?;
            (name.trim() == "gb-access-token" && !value.is_empty()).then(|| value.to_string())
        })
}

fn cached_user_id(headers: &HeaderMap) -> Option<Uuid> {
    let token = opaque_token(headers)?;
    let entry = botsecurity_core::lookup_session_cache(&token)?;
    // Numeric Zitadel subjects are mapped by the shared UUIDv5 derivation.
    botsecurity_core::canonical_identity::canonical_user_id(&entry.user_id)
}

/// `user_sessions.user_id` for the session carried by the request headers.
///
/// Connection-based so both the REST handlers and the HTMX list fragment can
/// resolve "the caller" without owning the shared state (issue #3211).
pub fn session_user_id(conn: &mut diesel::PgConnection, headers: &HeaderMap) -> Option<Uuid> {
    use crate::schema::user_sessions::dsl::*;

    let sid = session_value(headers)?.parse::<Uuid>().ok()?;
    let resolved = user_sessions
        .find(sid)
        .select(user_id)
        .first::<String>(conn)
        .ok()
        .and_then(|raw| raw.parse::<Uuid>().ok());
    resolved.or_else(|| cached_user_id(headers))
}

pub fn get_user_id_from_headers(state: &TasksState, headers: &HeaderMap) -> Result<Uuid, String> {
    let resolved = session_value(headers)
        .and_then(|raw| raw.parse::<Uuid>().ok())
        .and_then(|sid| {
            use crate::schema::user_sessions::dsl::*;

            let mut conn = state.pool.get().ok()?;
            let user_id_str: String = user_sessions
                .find(sid)
                .select(user_id)
                .first::<String>(&mut conn)
                .ok()?;
            user_id_str.parse::<Uuid>().ok()
        });
    resolved
        .or_else(|| cached_user_id(headers))
        .ok_or_else(|| "No valid session or access token".to_string())
}

pub fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub fn truncate(s: &str, max_len: usize) -> String {
    botlib::text::truncate_with_suffix(s, max_len, "...")
}
