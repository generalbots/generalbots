//! Durable receipt/outbox bridge backed by the tenant-scoped append-only
//! `integration_connection_events` table.
//!
//! Until a dedicated publishing outbox table ships with a migration, each
//! receipt transition is appended as a `publishing.receipt` event carrying a
//! sanitized request snapshot (never credentials, never binary asset bytes).
//! Folding events by receipt id gives the latest state per destination and is
//! already scoped by org/branch/bot plus connection visibility.

use std::collections::BTreeMap;

use diesel::prelude::*;
use diesel::sql_types::{Jsonb, Nullable, Text, Uuid as SqlUuid};
use serde_json::{json, Value};
use uuid::Uuid;

use super::outbox::PublishOutboxEntry;
use super::types::{PublishAttempt, PublishReceipt, PublishRequest};
use crate::error::IntegrationError;
use crate::scope::ConnectionScope;

const RECEIPT_EVENT_TYPE: &str = "publishing.receipt";

// Limiting the oldest events before folding hides new receipts and retries.
// Select the latest visible transition for each receipt in PostgreSQL.
const LATEST_EVENTS_SQL: &str = "SELECT DISTINCT ON (metadata #>> '{receipt,id}') metadata \
     FROM integration_connection_events \
     WHERE event_type = 'publishing.receipt' \
       AND org_id = $1 AND branch_id = $2 AND bot_id = $3 \
       AND (owner_user_id = $4 OR connection_id IN ( \
           SELECT id FROM integration_connections \
           WHERE org_id = $1 AND branch_id = $2 AND bot_id = $3 AND visibility = 'branch')) \
     ORDER BY metadata #>> '{receipt,id}', created_at DESC, id DESC";

#[derive(diesel::QueryableByName)]
struct PublishEventRow {
    #[diesel(sql_type = Jsonb)]
    metadata: Value,
}

/// Sanitized event payload for one receipt transition. The binary asset is
/// intentionally omitted from the stored snapshot.
pub fn receipt_event_payload(entry: &PublishOutboxEntry) -> Result<Value, IntegrationError> {
    let mut snapshot = entry.request.clone();
    snapshot.asset_bytes = None;
    serde_json::to_value(json!({
        "source_id": entry.receipt.source_id,
        "destination": entry.receipt.destination.as_str(),
        "idempotency_key": entry.receipt.idempotency_key,
        "receipt": &entry.receipt,
        "request": snapshot,
        "attempt_history": &entry.attempt_history,
    }))
    .map_err(|error| IntegrationError::Storage(format!("receipt payload encode failed: {error}")))
}

pub fn append_receipt(
    conn: &mut PgConnection,
    scope: &ConnectionScope,
    entry: &PublishOutboxEntry,
) -> Result<(), IntegrationError> {
    let metadata = receipt_event_payload(entry)?;
    diesel::sql_query(
        "INSERT INTO integration_connection_events \
         (connection_id, org_id, branch_id, bot_id, owner_user_id, actor_user_id, \
          event_type, outcome, risk_level, metadata) \
         VALUES ($5, $1, $2, $3, $4, $6, $7, $8, 'low', $9)",
    )
    .bind::<SqlUuid, _>(scope.org_id)
    .bind::<SqlUuid, _>(scope.branch_id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<SqlUuid, _>(scope.owner_user_id())
    .bind::<Nullable<SqlUuid>, _>(entry.receipt.connection_id)
    .bind::<SqlUuid, _>(scope.user_id)
    .bind::<Text, _>(RECEIPT_EVENT_TYPE)
    .bind::<Text, _>(entry.receipt.status.as_str())
    .bind::<Jsonb, _>(metadata)
    .execute(conn)?;
    Ok(())
}

fn parse_event_entry(metadata: &Value) -> Option<PublishOutboxEntry> {
    let receipt_value = metadata.get("receipt")?;
    let receipt: PublishReceipt = serde_json::from_value(receipt_value.clone()).ok()?;
    let request: PublishRequest = serde_json::from_value(metadata.get("request")?.clone()).ok()?;
    let attempt_history: Vec<PublishAttempt> = metadata
        .get("attempt_history")
        .cloned()
        .and_then(|value| serde_json::from_value(value).ok())
        .unwrap_or_default();
    Some(PublishOutboxEntry {
        request,
        receipt,
        attempt_history,
    })
}

fn fold_events(rows: Vec<PublishEventRow>) -> Vec<PublishOutboxEntry> {
    let mut latest: BTreeMap<Uuid, PublishOutboxEntry> = BTreeMap::new();
    for row in rows {
        if let Some(entry) = parse_event_entry(&row.metadata) {
            latest.insert(entry.receipt.id, entry);
        }
    }
    let mut entries: Vec<PublishOutboxEntry> = latest.into_values().collect();
    entries.sort_by(|left, right| right.receipt.updated_at.cmp(&left.receipt.updated_at));
    entries
}

fn load_rows(
    conn: &mut PgConnection,
    scope: &ConnectionScope,
) -> Result<Vec<PublishEventRow>, IntegrationError> {
    diesel::sql_query(LATEST_EVENTS_SQL)
        .bind::<SqlUuid, _>(scope.org_id)
        .bind::<SqlUuid, _>(scope.branch_id)
        .bind::<SqlUuid, _>(scope.bot_id)
        .bind::<SqlUuid, _>(scope.owner_user_id())
        .load::<PublishEventRow>(conn)
        .map_err(IntegrationError::from)
}

/// Loads folded outbox entries for the workspace, optionally one source.
pub fn load_entries(
    conn: &mut PgConnection,
    scope: &ConnectionScope,
    source_id: Option<Uuid>,
) -> Result<Vec<PublishOutboxEntry>, IntegrationError> {
    let rows = load_rows(conn, scope)?;
    let entries = fold_events(rows);
    Ok(match source_id {
        Some(id) => entries
            .into_iter()
            .filter(|entry| entry.receipt.source_id == id)
            .collect(),
        None => entries,
    })
}

/// Loads receipts only, optionally filtered by source id and kind.
pub fn load_receipts(
    conn: &mut PgConnection,
    scope: &ConnectionScope,
    source_id: Option<Uuid>,
    source_kind: Option<&str>,
) -> Result<Vec<PublishReceipt>, IntegrationError> {
    let entries = load_entries(conn, scope, source_id)?;
    Ok(entries
        .into_iter()
        .map(|entry| entry.receipt)
        .filter(|receipt| {
            source_kind
                .map(|kind| receipt.source_kind == kind)
                .unwrap_or(true)
        })
        .collect())
}

/// Finds the stored request snapshot for a receipt id in the same scope.
pub fn load_entry(
    conn: &mut PgConnection,
    scope: &ConnectionScope,
    receipt_id: Uuid,
) -> Result<Option<PublishOutboxEntry>, IntegrationError> {
    let entries = load_entries(conn, scope, None)?;
    Ok(entries
        .into_iter()
        .find(|entry| entry.receipt.id == receipt_id))
}
