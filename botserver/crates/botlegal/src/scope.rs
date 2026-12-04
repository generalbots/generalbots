//! Tenant scope for the legal endpoints (#3201).
//!
//! Consent rows and legal documents are branch-scoped: a document written by
//! one workspace must never be listed, read, updated or deleted by another.
//! The branch is resolved from a **verified** credential only — the
//! server-minted `branch_id` claim, the session-cache email behind an opaque
//! suite token, or the user→org→branch binding — never from client input.
//!
//! The one legitimate nil scope is the anonymous cookie banner: a visitor with
//! no account records consent into the nil branch, which is why
//! [`consent_branch`] falls back to nil while every document path uses
//! [`tenant_branch`] and refuses an unauthenticated caller.

use super::*;

use axum::http::HeaderMap;

/// Message returned when a tenant-scoped legal endpoint is called without an
/// authenticated caller. Constant: no header or token content is echoed.
pub(crate) const SCOPE_REQUIRED: &str = "an authenticated workspace is required";

/// The opaque suite session token carried by the `gb-access-token` cookie.
///
/// The server-rendered `/suite/legal` pages call the JSON API with `fetch`, so
/// the browser attaches this cookie but no `Authorization` header.
fn suite_cookie_token(headers: &HeaderMap) -> Option<String> {
    let cookies = headers
        .get(axum::http::header::COOKIE)?
        .to_str()
        .ok()?;
    cookies.split(';').find_map(|pair| {
        let (name, value) = pair.trim().split_once('=')?;
        (name == "gb-access-token" && !value.is_empty()).then(|| value.to_string())
    })
}

/// The caller's workspace branch, or `None` for an anonymous request.
pub(crate) fn caller_branch(
    headers: &HeaderMap,
    conn: &mut diesel::PgConnection,
) -> Option<Uuid> {
    if let Some(branch) = botsecurity_core::scope::branch_from_jwt(headers, conn) {
        return Some(branch);
    }
    let token = suite_cookie_token(headers)?;
    let email = botsecurity_core::lookup_session_cache(&token)?.email;
    botsecurity_core::tenant::branch_from_user_binding(conn, &email)
}

/// Branch for consent and document reads/writes. Anonymous callers are refused
/// so a nil-scope row can never be served across tenants.
pub(crate) fn tenant_branch(
    headers: &HeaderMap,
    conn: &mut diesel::PgConnection,
) -> Result<Uuid, LegalError> {
    caller_branch(headers, conn).ok_or_else(|| LegalError::Validation(SCOPE_REQUIRED.to_string()))
}

/// Branch for the anonymous cookie banner. Only this path keeps nil.
pub(crate) fn consent_branch(
    headers: &HeaderMap,
    conn: &mut diesel::PgConnection,
) -> Uuid {
    caller_branch(headers, conn).unwrap_or_else(Uuid::nil)
}

/// Defence in depth over the SQL predicate: a row from another branch is never
/// handed to the caller even if a query lost its `branch_id = ?` filter.
pub(crate) fn documents_in_branch(
    rows: Vec<DbLegalDocument>,
    branch_id: Uuid,
) -> Vec<DbLegalDocument> {
    rows.into_iter()
        .filter(|row| row.branch_id == branch_id)
        .collect()
}

/// Whether one document row belongs to the caller's branch.
pub(crate) fn document_in_scope(row: &DbLegalDocument, branch_id: Uuid) -> bool {
    row.branch_id == branch_id
}

/// Whether one consent row belongs to the caller's branch.
pub(crate) fn consent_in_scope(row: &DbCookieConsent, branch_id: Uuid) -> bool {
    row.branch_id == branch_id
}

/// `(org, bot)` for a branch, or `(nil, nil)` when the branch has no bot yet.
pub(crate) fn org_and_bot(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
) -> (Uuid, Uuid) {
    botschema::bots::table
        .filter(botschema::bots::branch_id.eq(branch_id))
        .select((botschema::bots::org_id, botschema::bots::id))
        .first(conn)
        .unwrap_or((Uuid::nil(), Uuid::nil()))
}

/// The status the pages display. Stored in `metadata.status`; a document with
/// no metadata keeps the pre-#3201 reading of `is_active`.
pub(crate) fn document_status(metadata: &serde_json::Value, is_active: bool) -> String {
    metadata
        .get("status")
        .and_then(|value| value.as_str())
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| {
            if is_active {
                "active".to_string()
            } else {
                "draft".to_string()
            }
        })
}

/// Optional free-text description kept next to the document body.
pub(crate) fn document_description(metadata: &serde_json::Value) -> Option<String> {
    metadata
        .get("description")
        .and_then(|value| value.as_str())
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

/// Optional expiry instant kept in the document metadata.
pub(crate) fn document_expiry(metadata: &serde_json::Value) -> Option<DateTime<Utc>> {
    metadata
        .get("expiry_date")
        .and_then(|value| value.as_str())
        .and_then(parse_instant)
}

/// Parses an `<input type="date">` day (`2026-12-04`) or a full RFC 3339
/// instant into UTC midnight/that instant.
pub(crate) fn parse_instant(raw: &str) -> Option<DateTime<Utc>> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    if let Ok(instant) = DateTime::parse_from_rfc3339(raw) {
        return Some(instant.with_timezone(&Utc));
    }
    let day = chrono::NaiveDate::parse_from_str(raw, "%Y-%m-%d").ok()?;
    let midnight = day.and_hms_opt(0, 0, 0)?;
    Some(DateTime::<Utc>::from_naive_utc_and_offset(midnight, Utc))
}

/// Statuses the pages may set. Unknown values are rejected instead of stored.
pub(crate) fn validate_status(status: &str) -> Result<(), LegalError> {
    match status {
        "draft" | "review" | "active" | "expired" => Ok(()),
        _ => Err(LegalError::Validation(format!(
            "Unknown document status: {status}"
        ))),
    }
}

#[cfg(test)]
#[path = "scope_tests.rs"]
mod scope_tests;
