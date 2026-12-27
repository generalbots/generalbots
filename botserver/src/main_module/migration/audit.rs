//! The append-only audit record of an import.
//!
//! One immutable Drive object per audit *event*: the dry run and the apply are
//! two events, and a re-apply adds a third instead of rewriting the second.
//! Nothing in this module updates or deletes an object, so the audit trail is a
//! history of what the importer did rather than a mutable log, and it lives
//! inside the tenant's own Drive tree — an auditor of another org never even
//! lists it.
//!
//! The durable PostgreSQL ledger (a `migration_imports` row per run and a
//! `migration_import_items` row per item) is modelled in
//! `botserver/migrations/6.9.10-migration-import/up.sql`; until
//! `diesel migration run` + `diesel print-schema` + the `botschema` update land,
//! this Drive record is the durable trail.

use botcore::shared::state::AppState;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::Arc;
use uuid::Uuid;

use super::plan::{ItemReport, Totals};
use super::scope::TenantScope;

/// The audit events an import produces, in order.
pub const EVENT_DRY_RUN: &str = "dry-run";
pub const EVENT_APPLIED: &str = "applied";

/// Newest audit events the history listing reads back.
const MAX_LISTED_EVENTS: usize = 50;

/// One durable record of one import event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditRecord {
    pub import_id: Uuid,
    pub event: String,
    pub requested_by: Uuid,
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub bot_id: Uuid,
    pub bot_name: String,
    pub bundle_sha256: String,
    pub bundle_bytes: u64,
    pub source: String,
    pub totals: Totals,
    pub items: Vec<ItemReport>,
    pub recorded_at: DateTime<Utc>,
}

/// Key of one audit event, inside this tenant's own `migration-import/audit/`
/// area. The timestamp is part of the key, so a second event never overwrites
/// the first.
pub fn audit_key(scope: &TenantScope, import_id: &Uuid, event: &str, at: &DateTime<Utc>) -> String {
    scope.key(&format!(
        "audit/{}/{}-{}.json",
        import_id,
        at.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        event
    ))
}

/// Writes one audit event. Returns the key it landed at.
pub async fn write_record(
    state: &Arc<AppState>,
    scope: &TenantScope,
    record: &AuditRecord,
) -> Result<String, String> {
    let drive = drive_of(state)?;
    let key = audit_key(scope, &record.import_id, &record.event, &record.recorded_at);
    let body =
        serde_json::to_string_pretty(record).map_err(|error| format!("audit json: {error}"))?;
    drive
        .put_object(
            scope.bucket(),
            &key,
            body.into_bytes(),
            Some("application/json"),
        )
        .await?;
    Ok(key)
}

/// Every audit event of one import, oldest first.
pub async fn read_audit_record(
    state: &Arc<AppState>,
    scope: &TenantScope,
    import_id: &Uuid,
) -> Result<Vec<Value>, String> {
    let drive = drive_of(state)?;
    let prefix = scope.key(&format!("audit/{import_id}/"));
    let mut keys = drive
        .list_objects(scope.bucket(), Some(&prefix))
        .await
        .map_err(|error| format!("audit list: {error}"))?;
    keys.sort();
    let mut out = Vec::new();
    for key in keys {
        let bytes = match drive.get_object(scope.bucket(), &key).await {
            Ok(bytes) => bytes,
            Err(error) => {
                log::warn!("audit event {key} could not be read: {error}");
                continue;
            }
        };
        match serde_json::from_slice::<Value>(&bytes) {
            Ok(value) => out.push(value),
            Err(error) => log::warn!("audit event {key} is not valid JSON: {error}"),
        }
    }
    Ok(out)
}

/// This tenant's audit history, newest first, bounded.
pub async fn list_audit_records(
    state: &Arc<AppState>,
    scope: &TenantScope,
) -> Result<Vec<Value>, String> {
    let drive = drive_of(state)?;
    let prefix = scope.list_prefix() + "audit/";
    let keys = drive
        .list_objects(scope.bucket(), Some(&prefix))
        .await
        .map_err(|error| format!("audit list: {error}"))?;
    let mut keys = keys;
    keys.sort();
    keys.reverse();
    keys.truncate(MAX_LISTED_EVENTS);
    let mut out = Vec::new();
    for key in keys {
        let bytes = match drive.get_object(scope.bucket(), &key).await {
            Ok(bytes) => bytes,
            Err(error) => {
                log::warn!("audit event {key} could not be read: {error}");
                continue;
            }
        };
        if let Ok(value) = serde_json::from_slice::<Value>(&bytes) {
            out.push(value);
        }
    }
    Ok(out)
}

fn drive_of(state: &Arc<AppState>) -> Result<Arc<dyn botlib::traits::DriveRepository>, String> {
    state
        .drive
        .clone()
        .ok_or_else(|| "drive storage unavailable".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scope() -> TenantScope {
        TenantScope {
            org_id: Uuid::nil(),
            branch_id: Uuid::nil(),
            bot_id: Uuid::nil(),
            bot_name: "beiner".to_string(),
            user_id: Uuid::nil(),
            location: botbasic_core::utils::resolve_bot_drive_location(
                "beiner",
                Some("beiner"),
                Some("beiner"),
            ),
        }
    }

    #[test]
    fn the_event_key_lives_inside_the_tenants_own_tree() {
        let scope = scope();
        let import = Uuid::new_v4();
        let at = DateTime::parse_from_rfc3339("2026-11-30T10:00:00Z")
            .map(|parsed| parsed.with_timezone(&Utc))
            .unwrap_or_else(|_| Utc::now());
        let key = audit_key(&scope, &import, EVENT_APPLIED, &at);
        assert!(key.starts_with("beiner.gbai/beiner.gbdrive/migration-import/audit/"));
        assert!(key.ends_with(&format!("-{EVENT_APPLIED}.json")));
    }

    #[test]
    fn a_second_event_never_overwrites_the_first() {
        let scope = scope();
        let import = Uuid::new_v4();
        let first = DateTime::parse_from_rfc3339("2026-11-30T10:00:00Z")
            .map(|parsed| parsed.with_timezone(&Utc))
            .unwrap_or_else(|_| Utc::now());
        let second = DateTime::parse_from_rfc3339("2026-11-30T10:00:01Z")
            .map(|parsed| parsed.with_timezone(&Utc))
            .unwrap_or_else(|_| Utc::now());
        assert_ne!(
            audit_key(&scope, &import, EVENT_DRY_RUN, &first),
            audit_key(&scope, &import, EVENT_DRY_RUN, &second),
            "the same event recorded twice must be two objects"
        );
        assert_ne!(
            audit_key(&scope, &import, EVENT_DRY_RUN, &first),
            audit_key(&scope, &import, EVENT_APPLIED, &first),
            "two different events must be two objects"
        );
    }
}
