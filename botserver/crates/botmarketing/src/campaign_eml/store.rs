//! Persistence, correlation lookup and retention operations for `.eml`
//! snapshots (#4659).
//!
//! The scaffold column `marketing_campaigns.email_eml` keeps the latest
//! campaign-level snapshot for backward compatibility. Per-recipient history is
//! stored in the existing `marketing_recipients.response` jsonb under
//! `eml_snapshots`, so no shared schema migration is needed.

use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::PgConnection;
use serde_json::{Map, Value};
use uuid::Uuid;

use crate::campaign_eml::outbound::PreparedOutbound;
use crate::campaign_eml::snapshot::CampaignEmailSnapshot;
use crate::schema::{marketing_campaigns, marketing_recipients};

#[derive(Debug, Clone, Default)]
pub struct SnapshotFilter {
    pub recipient_id: Option<Uuid>,
    pub contact_id: Option<Uuid>,
    pub email: Option<String>,
    pub message_id: Option<String>,
    pub run_id: Option<String>,
}

impl SnapshotFilter {
    pub fn is_empty(&self) -> bool {
        self.recipient_id.is_none()
            && self.contact_id.is_none()
            && self.email.as_deref().map(str::trim).unwrap_or("").is_empty()
            && self
                .message_id
                .as_deref()
                .map(str::trim)
                .unwrap_or("")
                .is_empty()
            && self.run_id.as_deref().map(str::trim).unwrap_or("").is_empty()
    }

    pub fn matches(&self, snapshot: &CampaignEmailSnapshot) -> bool {
        if let Some(recipient_id) = self.recipient_id {
            if snapshot.recipient_id != Some(recipient_id)
                && snapshot.contact_id != Some(recipient_id)
            {
                return false;
            }
        }
        if let Some(contact_id) = self.contact_id {
            if snapshot.contact_id != Some(contact_id) {
                return false;
            }
        }
        if let Some(email) = self.email.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
            if !snapshot.recipient_email.trim().eq_ignore_ascii_case(email) {
                return false;
            }
        }
        if let Some(message_id) = self
            .message_id
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty())
        {
            let matches_provider = snapshot
                .provider_message_id
                .as_deref()
                .is_some_and(|value| value == message_id);
            let matches_header = snapshot.message_id_header.contains(message_id);
            if !matches_provider && !matches_header {
                return false;
            }
        }
        if let Some(run_id) = self.run_id.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
            if snapshot.run_id != run_id {
                return false;
            }
        }
        true
    }
}

pub fn snapshots_in_value(response: Option<&Value>) -> Vec<CampaignEmailSnapshot> {
    let Some(list) = response
        .and_then(|value| value.get("eml_snapshots"))
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };
    list.iter()
        .filter_map(|entry| serde_json::from_value::<CampaignEmailSnapshot>(entry.clone()).ok())
        .collect()
}

pub fn snapshot_from_responses<'a>(
    responses: impl IntoIterator<Item = &'a Value>,
) -> Vec<CampaignEmailSnapshot> {
    let mut snapshots = Vec::new();
    for response in responses {
        snapshots.extend(snapshots_in_value(Some(response)));
    }
    snapshots.sort_by(|left, right| {
        left.timestamp
            .cmp(&right.timestamp)
            .then_with(|| left.run_id.cmp(&right.run_id))
    });
    snapshots
}

pub fn merge_snapshot_response(
    existing: Option<Value>,
    snapshot: &CampaignEmailSnapshot,
) -> Result<Value, String> {
    let mut object = existing
        .and_then(|value| match value {
            Value::Object(map) => Some(map),
            _ => None,
        })
        .unwrap_or_default();
    let mut list = object
        .get("eml_snapshots")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let value = serde_json::to_value(snapshot)
        .map_err(|error| format!("snapshot serialization failed: {error}"))?;
    let duplicate = list.iter().any(|entry| {
        entry.get("run_id").and_then(Value::as_str) == Some(snapshot.run_id.as_str())
            && entry.get("timestamp").and_then(Value::as_str) == Some(snapshot.timestamp.as_str())
            && entry.get("eml_sha256").and_then(Value::as_str)
                == Some(snapshot.eml_sha256.as_str())
    });
    if !duplicate {
        list.push(value);
    }
    object.insert("eml_snapshots".to_string(), Value::Array(list));
    Ok(Value::Object(object))
}

pub fn load_campaign_snapshots(
    conn: &mut PgConnection,
    campaign_id: Uuid,
) -> Result<Vec<CampaignEmailSnapshot>, String> {
    let rows: Vec<Option<Value>> = marketing_recipients::table
        .filter(marketing_recipients::campaign_id.eq(campaign_id))
        .select(marketing_recipients::response)
        .load(conn)
        .map_err(|error| format!("snapshot query failed: {error}"))?;
    let responses: Vec<Value> = rows.into_iter().flatten().collect();
    Ok(snapshot_from_responses(responses.iter()))
}

pub fn find_snapshot(
    conn: &mut PgConnection,
    campaign_id: Uuid,
    filter: &SnapshotFilter,
) -> Result<Option<CampaignEmailSnapshot>, String> {
    let snapshots = load_campaign_snapshots(conn, campaign_id)?;
    Ok(snapshots
        .into_iter()
        .filter(|snapshot| filter.matches(snapshot))
        .next_back())
}

fn recipient_rows(
    conn: &mut PgConnection,
    campaign_id: Uuid,
) -> Result<Vec<(Uuid, Option<Uuid>, Option<Value>, Option<String>)>, String> {
    marketing_recipients::table
        .filter(marketing_recipients::campaign_id.eq(campaign_id))
        .select((
            marketing_recipients::id,
            marketing_recipients::contact_id,
            marketing_recipients::response,
            marketing_recipients::email,
        ))
        .load(conn)
        .map_err(|error| format!("recipient lookup failed: {error}"))
}

fn resolve_recipient(
    rows: &[(Uuid, Option<Uuid>, Option<Value>, Option<String>)],
    recipient_ref: Option<Uuid>,
    email: &str,
) -> Option<(Uuid, Option<Uuid>, Option<Value>)> {
    if let Some(reference) = recipient_ref {
        if let Some(row) = rows.iter().find(|row| row.0 == reference) {
            return Some((row.0, row.1, row.2.clone()));
        }
        if let Some(row) = rows.iter().find(|row| row.1 == Some(reference)) {
            return Some((row.0, row.1, row.2.clone()));
        }
    }
    let normalized = email.trim();
    if !normalized.is_empty() {
        if let Some(row) = rows.iter().find(|row| {
            row.3
                .as_deref()
                .map(str::trim)
                .is_some_and(|value| value.eq_ignore_ascii_case(normalized))
        }) {
            return Some((row.0, row.1, row.2.clone()));
        }
    }
    None
}

/// Persists one snapshot for a campaign attempt and returns the correlated
/// snapshot (with the resolved `marketing_recipients` id/contact id).
pub fn save_snapshot(
    conn: &mut PgConnection,
    snapshot: &CampaignEmailSnapshot,
    recipient_ref: Option<Uuid>,
    campaign_id: Option<Uuid>,
    email: &str,
) -> Result<Option<CampaignEmailSnapshot>, String> {
    let Some(campaign_id) = campaign_id else {
        return Ok(None);
    };
    let mut stored = snapshot.clone();
    if stored.recipient_email.trim().is_empty() {
        stored.recipient_email = email.to_string();
    }
    let rows = recipient_rows(conn, campaign_id)?;
    if let Some((recipient_id, contact_id, existing_response)) =
        resolve_recipient(&rows, recipient_ref, email)
    {
        stored.recipient_id = Some(recipient_id);
        if stored.contact_id.is_none() {
            stored.contact_id = contact_id;
            if stored.contact_id.is_none() {
                stored.contact_id = recipient_ref;
            }
        }
        let merged = merge_snapshot_response(existing_response, &stored)?;
        diesel::update(
            marketing_recipients::table.filter(marketing_recipients::id.eq(recipient_id)),
        )
        .set(marketing_recipients::response.eq(Some(merged)))
        .execute(conn)
        .map_err(|error| format!("snapshot response update failed: {error}"))?;
    }
    diesel::update(marketing_campaigns::table.filter(marketing_campaigns::id.eq(campaign_id)))
        .set(marketing_campaigns::email_eml.eq(Some(stored.eml.clone())))
        .execute(conn)
        .map_err(|error| format!("campaign email_eml update failed: {error}"))?;
    Ok(Some(stored))
}

pub fn record_attempt_snapshot(
    conn: &mut PgConnection,
    prepared: &PreparedOutbound,
    recipient_ref: Option<Uuid>,
    campaign_id: Option<Uuid>,
    email: &str,
    provider_message_id: Option<String>,
    delivery_status: &str,
    timestamp: DateTime<Utc>,
) -> Result<(), String> {
    let Some(campaign_id) = campaign_id else {
        return Ok(());
    };
    let snapshot = prepared.finalize(provider_message_id, delivery_status, timestamp);
    save_snapshot(conn, &snapshot, recipient_ref, Some(campaign_id), email).map(|_| ())
}

fn strip_snapshots(conn: &mut PgConnection, recipient_id: Uuid, existing: Option<Value>) -> Result<bool, String> {
    let Some(mut object) = existing.and_then(|value| match value {
        Value::Object(map) => Some(map),
        _ => None,
    }) else {
        return Ok(false);
    };
    if object.remove("eml_snapshots").is_none() {
        return Ok(false);
    }
    let next = if object.is_empty() {
        None
    } else {
        Some(Value::Object(object))
    };
    diesel::update(
        marketing_recipients::table.filter(marketing_recipients::id.eq(recipient_id)),
    )
    .set(marketing_recipients::response.eq(next))
    .execute(conn)
    .map_err(|error| format!("snapshot purge failed: {error}"))?;
    Ok(true)
}

/// Deletes archived EML and manifests for a campaign. Campaign deletion calls
/// this before removing the row; legal-hold checks happen before the call.
pub fn purge_campaign_archive(
    conn: &mut PgConnection,
    campaign_id: Uuid,
) -> Result<usize, String> {
    let rows = recipient_rows(conn, campaign_id)?;
    let mut removed = 0usize;
    for (recipient_id, _, response, _) in rows {
        if strip_snapshots(conn, recipient_id, response)? {
            removed += 1;
        }
    }
    diesel::update(marketing_campaigns::table.filter(marketing_campaigns::id.eq(campaign_id)))
        .set(marketing_campaigns::email_eml.eq(None::<String>))
        .execute(conn)
        .map_err(|error| format!("campaign archive clear failed: {error}"))?;
    Ok(removed)
}

/// Deletes archived EML for one contact/recipient (contact deletion hook).
pub fn purge_contact_archive(
    conn: &mut PgConnection,
    contact_id: Uuid,
    email: Option<&str>,
) -> Result<usize, String> {
    let rows: Vec<(Uuid, Option<Value>)> = marketing_recipients::table
        .filter(marketing_recipients::contact_id.eq(contact_id))
        .select((marketing_recipients::id, marketing_recipients::response))
        .load(conn)
        .map_err(|error| format!("contact archive query failed: {error}"))?;
    let mut removed = 0usize;
    for (recipient_id, response) in rows {
        if strip_snapshots(conn, recipient_id, response)? {
            removed += 1;
        }
    }
    if let Some(email) = email.map(str::trim).filter(|value| !value.is_empty()) {
        let email_rows: Vec<(Uuid, Option<Value>)> = marketing_recipients::table
            .filter(marketing_recipients::email.eq(email))
            .select((marketing_recipients::id, marketing_recipients::response))
            .load(conn)
            .map_err(|error| format!("contact email archive query failed: {error}"))?;
        for (recipient_id, response) in email_rows {
            if strip_snapshots(conn, recipient_id, response)? {
                removed += 1;
            }
        }
    }
    Ok(removed)
}

/// Removes snapshots whose configured retention expired, keeping legal holds.
pub fn purge_expired_snapshots(
    conn: &mut PgConnection,
    campaign_id: Uuid,
    now: DateTime<Utc>,
) -> Result<usize, String> {
    let rows = recipient_rows(conn, campaign_id)?;
    let mut removed = 0usize;
    for (recipient_id, _, response, _) in rows {
        let Some(mut object) = response.and_then(|value| match value {
            Value::Object(map) => Some(map),
            _ => None,
        }) else {
            continue;
        };
        let Some(list) = object
            .get("eml_snapshots")
            .and_then(Value::as_array)
            .cloned()
        else {
            continue;
        };
        let original_len = list.len();
        let retained: Vec<Value> = list
            .into_iter()
            .filter(|entry| {
                serde_json::from_value::<CampaignEmailSnapshot>(entry.clone())
                    .map(|snapshot| !snapshot.retention.is_expired(now))
                    .unwrap_or(true)
            })
            .collect();
        if retained.len() == original_len {
            continue;
        }
        removed += original_len.saturating_sub(retained.len());
        if retained.is_empty() {
            object.remove("eml_snapshots");
        } else {
            object.insert("eml_snapshots".to_string(), Value::Array(retained));
        }
        let next = if object.is_empty() {
            None
        } else {
            Some(Value::Object(object))
        };
        diesel::update(
            marketing_recipients::table.filter(marketing_recipients::id.eq(recipient_id)),
        )
        .set(marketing_recipients::response.eq(next))
        .execute(conn)
        .map_err(|error| format!("expired snapshot purge failed: {error}"))?;
    }
    if removed > 0 {
        let remaining = load_campaign_snapshots(conn, campaign_id)?;
        let latest = remaining
            .last()
            .map(|snapshot| snapshot.eml.clone());
        diesel::update(marketing_campaigns::table.filter(marketing_campaigns::id.eq(campaign_id)))
            .set(marketing_campaigns::email_eml.eq(latest))
            .execute(conn)
            .map_err(|error| format!("expired campaign archive sync failed: {error}"))?;
    }
    Ok(removed)
}

/// Used by fixture/tests to build a response object from a snapshot without a
/// database connection.
pub fn response_with_snapshot(
    existing: Option<Value>,
    snapshot: &CampaignEmailSnapshot,
) -> Result<Map<String, Value>, String> {
    match merge_snapshot_response(existing, snapshot)? {
        Value::Object(map) => Ok(map),
        _ => Ok(Map::new()),
    }
}
