use axum::http::HeaderMap;
use diesel::prelude::*;
use uuid::Uuid;

use crate::state::TasksState;

/// Raw legacy `session_id` carried by `x-session-id` or a `session_id=` cookie.
///
/// Returns `None` when neither transport carries a value, so callers fall
/// through to the canonical opaque `gb-access-token` session instead of
/// treating an unrelated `Cookie` header as a malformed session id.
fn session_value(headers: &HeaderMap) -> Option<&str> {
    if let Some(value) = headers
        .get("x-session-id")
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        return Some(value);
    }
    for header in headers.get_all("cookie") {
        let Ok(raw) = header.to_str() else { continue };
        for part in raw.split(';') {
            let Some((name, value)) = part.trim().split_once('=') else {
                continue;
            };
            if name.trim() == "session_id" {
                let value = value.trim();
                if !value.is_empty() {
                    return Some(value);
                }
            }
        }
    }
    None
}

fn session_uuid(headers: &HeaderMap) -> Option<Uuid> {
    session_value(headers).and_then(|raw| Uuid::parse_str(raw).ok())
}

/// Bearer credential from the canonical `Authorization` header.
fn bearer_token(headers: &HeaderMap) -> Option<String> {
    let raw = headers
        .get("authorization")
        .or_else(|| headers.get("Authorization"))
        .and_then(|value| value.to_str().ok())?
        .trim();
    let (scheme, value) = raw.split_once(char::is_whitespace)?;
    if !scheme.eq_ignore_ascii_case("bearer") {
        return None;
    }
    let token = value.trim();
    (!token.is_empty()).then(|| token.to_string())
}

/// Opaque suite credential carried by the HttpOnly `gb-access-token` cookie.
fn cookie_token(headers: &HeaderMap) -> Option<String> {
    for header in headers.get_all("cookie") {
        let Ok(raw) = header.to_str() else { continue };
        for part in raw.split(';') {
            let Some((name, value)) = part.trim().split_once('=') else {
                continue;
            };
            if name.trim() == "gb-access-token" {
                let value = value.trim();
                if !value.is_empty() {
                    return Some(value.to_string());
                }
            }
        }
    }
    None
}

/// Opaque suite credentials (`gb_*`) as a Bearer header or `gb-access-token`
/// cookie.
///
/// Every other suite API authenticates these; Tasks only read a legacy
/// `session_id`, so a valid suite session got a 200 with
/// `{"error":"Session lookup error: Record not found"}`.
fn opaque_token(headers: &HeaderMap) -> Option<String> {
    bearer_token(headers).or_else(|| cookie_token(headers))
}

fn cached_user_id(headers: &HeaderMap) -> Option<Uuid> {
    let token = opaque_token(headers)?;
    let entry = botsecurity_core::lookup_session_cache(&token)?;
    // Numeric Zitadel subjects are mapped by the shared UUIDv5 derivation.
    botsecurity_core::canonical_identity::canonical_user_id(&entry.user_id)
}

/// `user_sessions.user_id` for the session carried by the request headers.
///
/// The legacy `session_id` transport is checked first and the opaque suite
/// session (`gb-access-token` cookie or Bearer header) is always a fallback —
/// including when the browser carries unrelated cookies but no `session_id`.
/// Connection-based so both the REST handlers and the HTMX list fragment can
/// resolve "the caller" without owning the shared state (issue #3211).
pub fn session_user_id(conn: &mut diesel::PgConnection, headers: &HeaderMap) -> Option<Uuid> {
    use crate::schema::user_sessions::dsl::*;

    let resolved = session_uuid(headers).and_then(|sid| {
        user_sessions
            .find(sid)
            .select(user_id)
            .first::<String>(conn)
            .ok()
            .and_then(|raw| Uuid::parse_str(raw.trim()).ok())
    });
    resolved.or_else(|| cached_user_id(headers))
}

pub fn get_user_id_from_headers(state: &TasksState, headers: &HeaderMap) -> Result<Uuid, String> {
    let resolved = session_uuid(headers).and_then(|sid| {
        use crate::schema::user_sessions::dsl::*;

        let mut conn = state.pool.get().ok()?;
        let user_id_str: String = user_sessions
            .find(sid)
            .select(user_id)
            .first::<String>(&mut conn)
            .ok()?;
        Uuid::parse_str(user_id_str.trim()).ok()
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

#[cfg(test)]
mod tests {
    use super::{bearer_token, cookie_token, opaque_token, session_uuid, session_value};
    use axum::http::{HeaderMap, HeaderValue};
    use uuid::Uuid;

    fn header_with(name: &str, value: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(
            axum::http::HeaderName::from_bytes(name.as_bytes()).expect("header name"),
            HeaderValue::from_str(value).expect("header value"),
        );
        headers
    }

    #[test]
    fn an_unrelated_cookie_jar_never_shadows_the_opaque_session_token() {
        let headers = header_with("cookie", "theme=dark; gb-access-token=gb_suite_token; lang=en");
        assert_eq!(session_value(&headers), None);
        assert_eq!(session_uuid(&headers), None);
        assert_eq!(cookie_token(&headers).as_deref(), Some("gb_suite_token"));
        assert_eq!(opaque_token(&headers).as_deref(), Some("gb_suite_token"));
    }

    #[test]
    fn malformed_legacy_session_id_still_falls_through_to_the_opaque_token() {
        let headers = header_with(
            "cookie",
            "session_id=not-a-uuid; gb-access-token=gb_cookie_token",
        );
        assert_eq!(session_value(&headers), Some("not-a-uuid"));
        assert_eq!(session_uuid(&headers), None);
        assert_eq!(opaque_token(&headers).as_deref(), Some("gb_cookie_token"));
    }

    #[test]
    fn bearer_header_wins_over_cookie_and_is_case_insensitive() {
        let mut headers = header_with("cookie", "gb-access-token=gb_cookie_token");
        headers.insert("authorization", HeaderValue::from_static("bearer gb_header_token"));
        assert_eq!(bearer_token(&headers).as_deref(), Some("gb_header_token"));
        assert_eq!(opaque_token(&headers).as_deref(), Some("gb_header_token"));
    }

    #[test]
    fn legacy_session_id_is_read_from_header_or_cookie() {
        let header_id = Uuid::new_v4();
        let headers = header_with("x-session-id", &format!(" {} ", header_id));
        assert_eq!(session_uuid(&headers), Some(header_id));

        let cookie_id = Uuid::new_v4();
        let headers = header_with("cookie", &format!("session_id={cookie_id}; other=1"));
        assert_eq!(session_uuid(&headers), Some(cookie_id));
    }

    #[test]
    fn blank_credentials_are_ignored() {
        let headers = header_with("cookie", "gb-access-token=; session_id=");
        assert_eq!(session_value(&headers), None);
        assert_eq!(opaque_token(&headers), None);
    }
}
