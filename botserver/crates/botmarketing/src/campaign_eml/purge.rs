//! Archive purge, retention and legal-hold checks for campaign EML snapshots
//! (#4659). Kept separate from `store.rs` so each module stays under the file
//! size limit while purge rules live in one place.

use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::PgConnection;
use serde_json::{Map, Value};
use std::collections::HashSet;
use uuid::Uuid;

use crate::campaign_eml::snapshot::{archive_blocks_deletion, CampaignEmailSnapshot};
use crate::campaign_eml::store::{
    load_campaign_snapshots, recipient_rows, snapshots_in_value,
};
use crate::schema::{marketing_campaigns, marketing_recipients};

type CampaignRecipientRow = (Uuid, Option<Uuid>, Option<Value>);

fn response_object(existing: Option<Value>) -> Option<Map<String, Value>> {
    existing.and_then(|value| match value {
        Value::Object(map) => Some(map),
        _ => None,
    })
}

fn update_recipient_response(
    conn: &mut PgConnection,
    recipient_id: Uuid,
    object: Option<Map<String, Value>>,
) -> Result<(), String> {
    let next = match object {
        Some(map) if !map.is_empty() => Some(Value::Object(map)),
        _ => None,
    };
    diesel::update(
        marketing_recipients::table.filter(marketing_recipients::id.eq(recipient_id)),
    )
    .set(marketing_recipients::response.eq(next))
    .execute(conn)
    .map_err(|error| format!("snapshot purge failed: {error}"))?;
    Ok(())
}

/// Drops every `eml_snapshots` array from one recipient response.
fn strip_snapshots(
    conn: &mut PgConnection,
    recipient_id: Uuid,
    existing: Option<Value>,
) -> Result<bool, String> {
    let Some(mut object) = response_object(existing) else {
        return Ok(false);
    };
    if object.remove("eml_snapshots").is_none() {
        return Ok(false);
    }
    update_recipient_response(conn, recipient_id, Some(object))?;
    Ok(true)
}

/// Filters snapshots with a predicate that returns true for removable entries.
fn remove_snapshots_matching<F>(
    conn: &mut PgConnection,
    recipient_id: Uuid,
    existing: Option<Value>,
    mut should_remove: F,
) -> Result<usize, String>
where
    F: FnMut(&CampaignEmailSnapshot) -> bool,
{
    let Some(mut object) = response_object(existing) else {
        return Ok(0);
    };
    let Some(list) = object
        .get("eml_snapshots")
        .and_then(Value::as_array)
        .cloned()
    else {
        return Ok(0);
    };
    let original_len = list.len();
    let retained: Vec<Value> = list
        .into_iter()
        .filter(|entry| {
            match serde_json::from_value::<CampaignEmailSnapshot>(entry.clone()) {
                Ok(snapshot) => !should_remove(&snapshot),
                Err(_) => true,
            }
        })
        .collect();
    let removed = original_len.saturating_sub(retained.len());
    if removed == 0 {
        return Ok(0);
    }
    if retained.is_empty() {
        object.remove("eml_snapshots");
    } else {
        object.insert("eml_snapshots".to_string(), Value::Array(retained));
    }
    update_recipient_response(conn, recipient_id, Some(object))?;
    Ok(removed)
}

fn sync_campaign_mirror(conn: &mut PgConnection, campaign_id: Uuid) -> Result<(), String> {
    let remaining = load_campaign_snapshots(conn, campaign_id)?;
    let latest = remaining.last().map(|snapshot| snapshot.eml.clone());
    diesel::update(marketing_campaigns::table.filter(marketing_campaigns::id.eq(campaign_id)))
        .set(marketing_campaigns::email_eml.eq(latest))
        .execute(conn)
        .map_err(|error| format!("campaign archive sync failed: {error}"))?;
    Ok(())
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

fn contact_recipient_rows(
    conn: &mut PgConnection,
    contact_id: Uuid,
    email: Option<&str>,
) -> Result<Vec<CampaignRecipientRow>, String> {
    let mut rows: Vec<CampaignRecipientRow> = marketing_recipients::table
        .filter(marketing_recipients::contact_id.eq(contact_id))
        .select((
            marketing_recipients::id,
            marketing_recipients::campaign_id,
            marketing_recipients::response,
        ))
        .load(conn)
        .map_err(|error| format!("contact archive query failed: {error}"))?;
    if let Some(email) = email.map(str::trim).filter(|value| !value.is_empty()) {
        let email_rows: Vec<CampaignRecipientRow> = marketing_recipients::table
            .filter(marketing_recipients::email.eq(email))
            .select((
                marketing_recipients::id,
                marketing_recipients::campaign_id,
                marketing_recipients::response,
            ))
            .load(conn)
            .map_err(|error| format!("contact email archive query failed: {error}"))?;
        rows.extend(email_rows);
    }
    Ok(rows)
}

/// True when deleting this contact would destroy an archived email under
/// legal hold. Retention expiry alone never blocks deletion.
pub fn contact_archive_legal_hold(
    conn: &mut PgConnection,
    contact_id: Uuid,
    email: Option<&str>,
) -> Result<bool, String> {
    let rows = contact_recipient_rows(conn, contact_id, email)?;
    let mut campaign_ids = Vec::new();
    for (_, campaign_id, response) in rows {
        if let Some(campaign_id) = campaign_id {
            campaign_ids.push(campaign_id);
        }
        if snapshots_in_value(response.as_ref())
            .iter()
            .any(|snapshot| !snapshot.retention.allows_deletion())
        {
            return Ok(true);
        }
    }
    campaign_ids.sort_unstable();
    campaign_ids.dedup();
    if campaign_ids.is_empty() {
        return Ok(false);
    }
    let metrics_rows: Vec<Option<Value>> = marketing_campaigns::table
        .filter(marketing_campaigns::id.eq_any(campaign_ids))
        .select(marketing_campaigns::metrics)
        .load(conn)
        .map_err(|error| format!("contact campaign metrics query failed: {error}"))?;
    if metrics_rows
        .iter()
        .any(|metrics| archive_blocks_deletion(metrics.as_ref()))
    {
        return Ok(true);
    }
    Ok(false)
}

/// Deletes archived EML for one contact/recipient (contact deletion hook).
/// Snapshots under legal hold are preserved. Returns the number of recipient
/// rows whose archive was changed.
pub fn purge_contact_archive(
    conn: &mut PgConnection,
    contact_id: Uuid,
    email: Option<&str>,
) -> Result<usize, String> {
    let rows = contact_recipient_rows(conn, contact_id, email)?;
    let mut processed = HashSet::new();
    let mut removed = 0usize;
    let mut affected_campaigns = HashSet::new();
    for (recipient_id, campaign_id, response) in rows {
        if !processed.insert(recipient_id) {
            continue;
        }
        let count = remove_snapshots_matching(conn, recipient_id, response, |snapshot| {
            snapshot.retention.allows_deletion()
        })?;
        if count > 0 {
            removed += 1;
            if let Some(campaign_id) = campaign_id {
                affected_campaigns.insert(campaign_id);
            }
        }
    }
    for campaign_id in affected_campaigns {
        sync_campaign_mirror(conn, campaign_id)?;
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
        removed += remove_snapshots_matching(conn, recipient_id, response, |snapshot| {
            snapshot.retention.is_expired(now)
        })?;
    }
    if removed > 0 {
        sync_campaign_mirror(conn, campaign_id)?;
    }
    Ok(removed)
}
