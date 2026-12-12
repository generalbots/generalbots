//! #3118 — People export audit trail.
//!
//! A download leaves the tenant, so it is recorded like every other XRM
//! mutation: one row in the shared `xrm_audit_logs` table carrying the actor,
//! the entity and the row count. Writes are best-effort — an audit failure is
//! logged and never replaces the response the user asked for.

use super::*;
use botschema::xrm_audit_logs;

#[derive(Debug, Insertable)]
#[diesel(table_name = xrm_audit_logs)]
struct NewAuditRow {
    id: Uuid,
    branch_id: Uuid,
    entity: String,
    entity_id: Option<Uuid>,
    action: String,
    actor_email: Option<String>,
    before: Option<serde_json::Value>,
    after: Option<serde_json::Value>,
    detail: Option<serde_json::Value>,
    created_at: DateTime<Utc>,
}

/// Actor identity from the request token; anonymous callers are recorded as an
/// absent actor rather than a fabricated one.
fn actor_from_headers(headers: &HeaderMap) -> Option<String> {
    crate::scope::email_from_jwt(headers).or_else(|| crate::scope::email_from_session(headers))
}

/// Inserts one audit row for a directory export. Errors are logged only.
pub(crate) fn record(
    state: &PeopleState,
    headers: &HeaderMap,
    branch_id: Uuid,
    action: &str,
    detail: serde_json::Value,
) {
    let Ok(mut conn) = state.pool.get() else {
        log::warn!("[people-audit] pool unavailable; audit row for person/{action} dropped");
        return;
    };

    let row = NewAuditRow {
        id: Uuid::new_v4(),
        branch_id,
        entity: "person".to_string(),
        entity_id: None,
        action: action.to_string(),
        actor_email: actor_from_headers(headers),
        before: None,
        after: None,
        detail: Some(detail),
        created_at: Utc::now(),
    };

    if let Err(e) = diesel::insert_into(xrm_audit_logs::table)
        .values(&row)
        .execute(&mut conn)
    {
        log::warn!("[people-audit] insert failed for person/{action}: {e}");
    }
}
