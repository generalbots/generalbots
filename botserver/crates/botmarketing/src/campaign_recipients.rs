//! #4640 — append-only campaign recipients and open-ended run support.
//!
//! Adding recipients to a running campaign inserts only new queued rows and
//! never deletes or rewrites sent/skipped/failed history. Dedupe is by
//! normalized e-mail within the campaign.

use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use chrono::Utc;
use diesel::prelude::*;
use serde::Deserialize;
use serde_json::json;
use std::collections::HashSet;
use std::sync::Arc;
use uuid::Uuid;

use crate::schema::{
    marketing_campaigns, marketing_contacts, marketing_list_contacts, marketing_lists,
    marketing_recipients,
};
use crate::state::AppState;

#[derive(Debug, Deserialize)]
pub struct AddRecipientsRequest {
    pub emails: Option<Vec<String>>,
    pub contact_ids: Option<Vec<Uuid>>,
    pub list_id: Option<Uuid>,
}

pub(crate) fn normalized_email(raw: &str) -> Option<String> {
    let value = raw.trim();
    if value.is_empty() || value.len() > 255 || !value.contains('@') {
        return None;
    }
    Some(value.to_lowercase())
}

/// `POST /api/xrm/campaigns/:id/recipients` — append recipients to an active
/// campaign without erasing delivery history or resetting progress.
pub async fn add_recipients(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(req): Json<AddRecipientsRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = state
        .conn
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}")))?;
    let campaign = crate::campaign_approval::load_campaign(&mut conn, &headers, id)?;
    if matches!(
        campaign.status.as_deref(),
        Some("completed" | "stopped" | "sent")
    ) || campaign.sent_at.is_some()
    {
        return Err((StatusCode::CONFLICT, "campaign_closed".to_string()));
    }

    let list_id = match req.list_id {
        Some(list_id) => {
            let belongs: Option<Uuid> = marketing_lists::table
                .filter(marketing_lists::id.eq(list_id))
                .filter(marketing_lists::branch_id.eq(campaign.branch_id))
                .select(marketing_lists::id)
                .first(&mut conn)
                .optional()
                .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Query error: {e}")))?;
            if belongs.is_none() {
                return Err((StatusCode::NOT_FOUND, "List not found".to_string()));
            }
            Some(list_id)
        }
        None => None,
    };

    let mut candidates: Vec<(Option<Uuid>, Option<Uuid>, Option<String>, String)> = Vec::new();
    if let Some(emails) = req.emails.as_ref() {
        for raw in emails {
            if let Some(email) = normalized_email(raw) {
                candidates.push((None, None, None, email));
            }
        }
    }
    if let Some(ids) = req.contact_ids.as_ref().filter(|ids| !ids.is_empty()) {
        let rows: Vec<(Uuid, String, Option<String>)> = marketing_contacts::table
            .filter(marketing_contacts::branch_id.eq(campaign.branch_id))
            .filter(marketing_contacts::id.eq_any(ids))
            .select((
                marketing_contacts::id,
                marketing_contacts::email,
                marketing_contacts::name,
            ))
            .load(&mut conn)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Query error: {e}")))?;
        for (contact_id, email, name) in rows {
            if let Some(email) = normalized_email(&email) {
                candidates.push((Some(contact_id), None, name, email));
            }
        }
    }
    if let Some(list_id) = list_id {
        let rows: Vec<(Uuid, String, Option<String>)> = marketing_contacts::table
            .inner_join(
                marketing_list_contacts::table
                    .on(marketing_list_contacts::contact_id.eq(marketing_contacts::id)),
            )
            .filter(marketing_list_contacts::list_id.eq(list_id))
            .filter(marketing_contacts::branch_id.eq(campaign.branch_id))
            .select((
                marketing_contacts::id,
                marketing_contacts::email,
                marketing_contacts::name,
            ))
            .load(&mut conn)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Query error: {e}")))?;
        for (contact_id, email, name) in rows {
            if let Some(email) = normalized_email(&email) {
                candidates.push((Some(contact_id), Some(list_id), name, email));
            }
        }
    }

    let existing_emails: Vec<Option<String>> = marketing_recipients::table
        .filter(marketing_recipients::campaign_id.eq(id))
        .select(marketing_recipients::email)
        .load(&mut conn)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Query error: {e}")))?;
    let mut seen: HashSet<String> = existing_emails
        .into_iter()
        .flatten()
        .filter_map(|email| normalized_email(&email))
        .collect();
    let total_before = marketing_recipients::table
        .filter(marketing_recipients::campaign_id.eq(id))
        .count()
        .get_result::<i64>(&mut conn)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Query error: {e}")))?;

    let now = Utc::now();
    let mut added = 0i64;
    let mut skipped = 0i64;
    for (contact_id, row_list_id, name, email) in candidates {
        if !seen.insert(email.clone()) {
            skipped += 1;
            continue;
        }
        diesel::insert_into(marketing_recipients::table)
            .values((
                marketing_recipients::id.eq(Uuid::new_v4()),
                marketing_recipients::branch_id.eq(campaign.branch_id),
                marketing_recipients::campaign_id.eq(id),
                marketing_recipients::list_id.eq(row_list_id),
                marketing_recipients::contact_id.eq(contact_id),
                marketing_recipients::email.eq(email),
                marketing_recipients::name.eq(name),
                marketing_recipients::status.eq("queued"),
                marketing_recipients::created_at.eq(now),
            ))
            .execute(&mut conn)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Queue recipients: {e}")))?;
        added += 1;
    }

    if added > 0 {
        if let Some(worker) = state.worker.as_ref() {
            if let Err(error) = worker
                .log_event(
                    id,
                    &campaign.campaign_type,
                    "recipients_added",
                    None,
                    Some("queued"),
                    Some(format!("added {added}; duplicates skipped {skipped}")),
                )
                .await
            {
                log::warn!("Campaign {id} recipients_added event failed: {error}");
            }
        }
    }

    Ok(Json(json!({
        "campaign_id": id,
        "added": added,
        "skipped": skipped,
        "recipients": total_before + added,
        "status": campaign.status,
    })))
}

#[cfg(test)]
mod tests {
    use super::normalized_email;

    #[test]
    fn normalized_email_deduplicates_case_and_whitespace() {
        assert_eq!(
            normalized_email("  Investor@Example.COM "),
            Some("investor@example.com".to_string())
        );
        assert_eq!(
            normalized_email("investor@example.com"),
            normalized_email(" INVESTOR@example.com ")
        );
    }

    #[test]
    fn normalized_email_rejects_empty_or_oversized_values() {
        assert_eq!(normalized_email("   "), None);
        assert_eq!(normalized_email("missing-at"), None);
        assert_eq!(normalized_email(&format!("{}@example.com", "a".repeat(250))), None);
    }
}
