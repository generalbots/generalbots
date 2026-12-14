use chrono::Utc;
use diesel::RunQueryDsl;
use std::sync::Arc;
use uuid::Uuid;

use botcore::shared::state::AppState;

use crate::audit_log_redaction::redact_details;

/// One administrative action to record.
///
/// The fields are named because several are the same shape (`actor_id` and
/// `target_id` are both a `Uuid`, `target_type` and `details` both optional
/// text), so positional arguments at the call sites were easy to transpose.
pub struct AuditEvent<'a> {
    pub state: &'a Arc<AppState>,
    pub event_type: &'a str,
    pub actor_id: Uuid,
    pub action: &'a str,
    pub target_type: Option<&'a str>,
    pub target_id: Option<Uuid>,
    pub success: bool,
    pub details: Option<&'a str>,
}

/// Writes one durable audit event to the `audit_log` table. Every RBAC and
/// settings mutation should call this so administrative actions leave a
/// persistent, queryable compliance trail.
pub fn record_audit_event(event: AuditEvent<'_>) {
    let AuditEvent {
        state,
        event_type,
        actor_id,
        action,
        target_type,
        target_id,
        success,
        details,
    } = event;

    // #3577 — the trail records the action, never a copy of the protected
    // value it touched. Redaction happens here so every call site is covered
    // and a new caller cannot bypass it by accident.
    let risk_level = if success { "info" } else { "high" };
    if let Err(e) = persist_event(
        state,
        AuditRow {
            event_type,
            actor_type: "user",
            actor_id,
            action,
            target_type,
            target_id,
            success,
            details,
            risk_level,
        },
    ) {
        log::error!("audit: failed to persist event ({action}): {e}");
    }
}

/// One row to append to `audit_log`, already classified and redacted.
pub(crate) struct AuditRow<'a> {
    pub event_type: &'a str,
    pub actor_type: &'a str,
    pub actor_id: Uuid,
    pub action: &'a str,
    pub target_type: Option<&'a str>,
    pub target_id: Option<Uuid>,
    pub success: bool,
    pub details: Option<&'a str>,
    pub risk_level: &'a str,
}

/// Inserts one already-redacted audit row.
///
/// `details` is stored as supplied: callers that accept free-form text must
/// pass it through [`redact_details`] first, while the versioned contract
/// ([`crate::audit_contract`]) builds a structured, field-name-only payload.
pub(crate) fn persist_event(state: &Arc<AppState>, row: AuditRow<'_>) -> Result<(), String> {
    let Some(mut conn) = state.conn.get().ok() else {
        return Err("database unavailable".to_string());
    };

    let details_owned = row.details.map(safe_details);
    let event_type_owned = row.event_type.to_string();
    let actor_type_owned = row.actor_type.to_string();
    let action_owned = row.action.to_string();
    let target_type_owned = row.target_type.map(|t| t.to_string());
    let risk_level_owned = row.risk_level.to_string();

    diesel::sql_query(
        "INSERT INTO audit_log \
         (event_type, actor_type, actor_id, action, target_type, target_id, \
          outcome_success, details, bot_id, risk_level) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
    )
    .bind::<diesel::sql_types::Text, _>(&event_type_owned)
    .bind::<diesel::sql_types::Text, _>(&actor_type_owned)
    .bind::<diesel::sql_types::Uuid, _>(row.actor_id)
    .bind::<diesel::sql_types::Text, _>(&action_owned)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(target_type_owned)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(row.target_id)
    .bind::<diesel::sql_types::Bool, _>(row.success)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(details_owned)
    .bind::<diesel::sql_types::Uuid, _>(Uuid::nil())
    .bind::<diesel::sql_types::Text, _>(&risk_level_owned)
    .execute(&mut conn)
    .map(|_rows| ())
    .map_err(|e| e.to_string())
}

/// Returns the stored form of a `details` value.
///
/// A versioned contract envelope is already field-name-only and is kept
/// verbatim; legacy prose is redacted again on read so an old row cannot
/// re-expose a token.
fn safe_details(details: &str) -> String {
    if crate::audit_contract::event_version(details).is_some() {
        details.to_string()
    } else {
        redact_details(details)
    }
}

/// Reads the most recent audit events from the `audit_log` table.
pub fn list_audit_events(state: &Arc<AppState>, limit: i64) -> Vec<serde_json::Value> {
    let Some(mut conn) = state.conn.get().ok() else {
        return Vec::new();
    };

    #[derive(Debug, diesel::QueryableByName)]
    #[diesel(check_for_backend(diesel::pg::Pg))]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)]
        timestamp: chrono::DateTime<Utc>,
        #[diesel(sql_type = diesel::sql_types::Text)]
        event_type: String,
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        actor_id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)]
        action: String,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        target_type: Option<String>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
        target_id: Option<Uuid>,
        #[diesel(sql_type = diesel::sql_types::Bool)]
        outcome_success: bool,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        details: Option<String>,
    }

    let rows: Vec<Row> = diesel::sql_query(
        "SELECT id, timestamp, event_type, actor_id, action, target_type, target_id, \
                outcome_success, details \
         FROM audit_log ORDER BY timestamp DESC LIMIT $1",
    )
    .bind::<diesel::sql_types::BigInt, _>(limit)
    .load::<Row>(&mut conn)
    .unwrap_or_else(|err| {
        log::warn!("failed to load audit log rows: {err}");
        Vec::new()
    });

    rows.into_iter()
        .map(|r| {
            let details = r.details.as_deref().map(safe_details);
            let version = details
                .as_deref()
                .and_then(crate::audit_contract::event_version);
            serde_json::json!({
                "id": r.id,
                "timestamp": r.timestamp,
                "event_type": r.event_type,
                "actor_id": r.actor_id,
                "action": r.action,
                "target_type": r.target_type,
                "target_id": r.target_id,
                "success": r.outcome_success,
                // Legacy rows written before #3577 may still carry a token;
                // redact on read as well so the trail never re-exposes it.
                "details": details,
                "event_version": version,
            })
        })
        .collect()
}
