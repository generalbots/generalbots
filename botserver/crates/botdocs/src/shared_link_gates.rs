//! The gates a Docs share link must pass before any body is released.
//!
//! Split from `shared_link` so the read endpoint stays a thin handler: every
//! decision here fails closed, and each one is pure (or nearly) so the
//! deadline and role boundaries are unit-testable without a database.

use axum::Json;
use axum::http::StatusCode;
use std::net::SocketAddr;

/// The minted length of a capability token: 64 hex characters.
pub(super) const TOKEN_LEN: usize = 64;

/// A token is usable only when it has the minted shape: a 64-character
/// lowercase hex string. Anything else is rejected before the database is
/// touched.
pub(super) fn is_valid_token(token: &str) -> bool {
    token.len() == TOKEN_LEN && token.chars().all(|c| c.is_ascii_hexdigit())
}

/// Roles whose link grants the document body for a read-only view. The Share
/// dialog mints `viewer`, `commenter` and `editor`; `owner` is accepted for
/// legacy rows. Reading is the capability every one of those roles carries —
/// the read-only enforcement is the response flag plus the reader page's
/// sanitizer and disabled contenteditable (#2253, #2840). An unrecognised
/// role fails closed and gets no body (#3011).
pub(super) fn role_allows_source(role: &str) -> bool {
    matches!(
        role.trim().to_ascii_lowercase().as_str(),
        "viewer" | "commenter" | "editor" | "owner"
    )
}

/// The single decision for releasing source bytes across the capability
/// boundary. Every gate fails closed: a bad token, an expired link, a disabled
/// download policy or a role without source capability denies the body, and
/// this function feeds the body field so no gate can be bypassed later.
pub(super) fn body_for_link<'a>(
    token: &str,
    role: &str,
    allow_download: Option<bool>,
    expires_at: Option<chrono::DateTime<chrono::Utc>>,
    now: chrono::DateTime<chrono::Utc>,
    source: &'a str,
) -> &'a str {
    let allowed = is_valid_token(token)
        && !link_is_expired(expires_at, now)
        && allow_download.unwrap_or(true)
        && role_allows_source(role);
    if allowed { source } else { "" }
}

/// Unknown, expired, revoked and wrong-type links are indistinguishable: the
/// caller learns `404`, never whether a token ever existed.
pub(super) fn not_found() -> (StatusCode, Json<serde_json::Value>) {
    (
        StatusCode::NOT_FOUND,
        Json(serde_json::json!({ "error": "Link not found" })),
    )
}

/// #2452 — the single redemption decision for link expiry.
///
/// Kept pure so the deadline boundary is unit-testable without a database:
/// `None` means a link that never expires (the backward-compatible default),
/// and an equality at the deadline is already expired. The caller turns every
/// `true` into the same generic `not_found()` as an unknown token, so an
/// expired link cannot be distinguished from one that never existed and the
/// token/document are never disclosed.
pub(super) fn link_is_expired(
    expires_at: Option<chrono::DateTime<chrono::Utc>>,
    now: chrono::DateTime<chrono::Utc>,
) -> bool {
    expires_at.is_some_and(|deadline| now >= deadline)
}

pub(super) fn internal<E: std::fmt::Display>(
    error: &E,
    context: &str,
) -> (StatusCode, Json<serde_json::Value>) {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(serde_json::json!({
            "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(error, context, None)
        })),
    )
}

/// #2452 — resolve the caller's address for the audit row from the socket the
/// listener accepted. No header or body field can reach this function, and a
/// missing address stays `None` so the audit layer stores SQL NULL instead of
/// inventing one. Only the IP is kept; the port is transport detail.
pub(super) fn client_ip(addr: Option<&SocketAddr>) -> Option<String> {
    addr.map(|socket| socket.ip().to_string())
}
