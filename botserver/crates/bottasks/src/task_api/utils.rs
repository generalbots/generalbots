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

/// `user_sessions.user_id` for the session carried by the request headers.
///
/// Connection-based so both the REST handlers and the HTMX list fragment can
/// resolve "the caller" without owning the shared state (issue #3211).
pub fn session_user_id(conn: &mut diesel::PgConnection, headers: &HeaderMap) -> Option<Uuid> {
    use crate::schema::user_sessions::dsl::*;

    let sid = session_value(headers)?.parse::<Uuid>().ok()?;
    let user_id_str: String = user_sessions
        .find(sid)
        .select(user_id)
        .first::<String>(conn)
        .ok()?;
    user_id_str.parse::<Uuid>().ok()
}

pub fn get_user_id_from_headers(
    state: &TasksState,
    headers: &HeaderMap,
) -> Result<Uuid, String> {
    let raw = session_value(headers).ok_or_else(|| "No session header found".to_string())?;
    let sid = raw
        .parse::<Uuid>()
        .map_err(|_| "Invalid session ID format".to_string())?;

    use crate::schema::user_sessions::dsl::*;

    let mut conn = state
        .pool
        .get()
        .map_err(|e| format!("Pool error: {}", e))?;

    let user_id_str: String = user_sessions
        .find(sid)
        .select(user_id)
        .first::<String>(&mut conn)
        .map_err(|e| format!("Session lookup error: {}", e))?;

    user_id_str
        .parse::<Uuid>()
        .map_err(|_| "Invalid user ID format".to_string())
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
