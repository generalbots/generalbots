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
use diesel::PgConnection;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{HashMap, HashSet};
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

pub(crate) fn split_email_entries(raw: &str) -> Vec<String> {
    raw.split(|ch: char| ch.is_whitespace() || ch == ',' || ch == ';')
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .map(str::to_string)
        .collect()
}

pub(crate) fn is_valid_email(raw: &str) -> bool {
    let value = raw.trim();
    if value.is_empty() || value.len() > 255
        || value.chars().any(|ch| ch.is_whitespace() || ch.is_control())
    {
        return false;
    }
    let Some((local, domain)) = value.split_once('@') else {
        return false;
    };
    if local.is_empty() || domain.is_empty() || domain.contains('@') || local.len() > 64 {
        return false;
    }
    if local.starts_with('.') || local.ends_with('.') || local.contains("..") {
        return false;
    }
    if !local.chars().all(|ch| ch.is_ascii_alphanumeric() || "._%+-'".contains(ch)) {
        return false;
    }
    if !domain.contains('.') || domain.starts_with('.') || domain.ends_with('.') || domain.contains("..") {
        return false;
    }
    if !domain.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '.') {
        return false;
    }
    domain.split('.').all(|label| {
        !label.is_empty() && !label.starts_with('-') && !label.ends_with('-')
    })
}

pub(crate) fn normalized_email(raw: &str) -> Option<String> {
    let value = raw.trim();
    if !is_valid_email(value) {
        return None;
    }
    Some(value.to_lowercase())
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct RecipientSummary {
    pub total: i64,
    pub queued: i64,
    pub pending: i64,
    pub sent: i64,
    pub delivered: i64,
    pub failed: i64,
    pub suppressed: i64,
    pub skipped: i64,
}

pub(crate) fn is_failed_status(status: Option<&str>) -> bool {
    status.is_some_and(|raw| {
        matches!(
            raw.trim().to_ascii_lowercase().as_str(),
            "failed" | "dead_letter" | "error" | "unsupported_channel"
        )
    })
}

pub(crate) fn is_suppressed_status(status: Option<&str>) -> bool {
    status.is_some_and(|raw| {
        matches!(
            raw.trim().to_ascii_lowercase().as_str(),
            "suppressed"
                | "consent_skipped"
                | "unsubscribed"
                | "opted_out"
                | "bounced"
                | "complaint"
                | "complained"
        )
    })
}

pub(crate) fn summarize_statuses(
    statuses: impl IntoIterator<Item = Option<String>>,
) -> RecipientSummary {
    let mut summary = RecipientSummary::default();
    for status in statuses {
        summary.total += 1;
        let normalized = status
            .as_deref()
            .map(str::trim)
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        if normalized == "queued" {
            summary.queued += 1;
        } else if normalized == "sent" {
            summary.sent += 1;
        } else if normalized == "delivered" || normalized == "read" {
            summary.delivered += 1;
        } else if normalized == "skipped" {
            summary.skipped += 1;
        } else if is_failed_status(Some(&normalized)) {
            summary.failed += 1;
        } else if is_suppressed_status(Some(&normalized)) {
            summary.suppressed += 1;
        } else {
            summary.pending += 1;
        }
    }
    summary
}

pub(crate) fn campaign_recipient_summary(
    conn: &mut PgConnection,
    campaign_id: Uuid,
) -> diesel::QueryResult<RecipientSummary> {
    let statuses: Vec<Option<String>> = marketing_recipients::table
        .filter(marketing_recipients::campaign_id.eq(campaign_id))
        .select(marketing_recipients::status)
        .load(conn)?;
    Ok(summarize_statuses(statuses))
}

pub(crate) fn campaign_recipient_summaries(
    conn: &mut PgConnection,
    campaign_ids: &[Uuid],
) -> diesel::QueryResult<HashMap<Uuid, RecipientSummary>> {
    if campaign_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows: Vec<(Option<Uuid>, Option<String>)> = marketing_recipients::table
        .filter(marketing_recipients::campaign_id.eq_any(campaign_ids))
        .select((marketing_recipients::campaign_id, marketing_recipients::status))
        .load(conn)?;
    let mut grouped: HashMap<Uuid, Vec<Option<String>>> = HashMap::new();
    for (campaign_id, status) in rows {
        if let Some(campaign_id) = campaign_id {
            grouped.entry(campaign_id).or_default().push(status);
        }
    }
    Ok(grouped
        .into_iter()
        .map(|(campaign_id, statuses)| (campaign_id, summarize_statuses(statuses)))
        .collect())
}

pub(crate) fn metrics_with_summary(
    metrics: Option<&serde_json::Value>,
    summary: &RecipientSummary,
) -> serde_json::Value {
    let mut map = metrics
        .and_then(|value| value.as_object().cloned())
        .unwrap_or_default();
    if summary.total > 0 {
        map.insert("queued".to_string(), json!(summary.queued));
        map.insert("pending".to_string(), json!(summary.pending));
        map.insert("suppressed".to_string(), json!(summary.suppressed));
        map.insert("failed".to_string(), json!(summary.failed));
        map.insert("sent".to_string(), json!(summary.sent));
        map.insert("delivered".to_string(), json!(summary.delivered + summary.sent));
    } else {
        for key in ["queued", "pending", "suppressed", "failed"] {
            map.entry(key.to_string()).or_insert_with(|| json!(0));
        }
    }
    serde_json::Value::Object(map)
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
    let mut invalid: Vec<String> = Vec::new();
    if let Some(emails) = req.emails.as_ref() {
        for raw in emails {
            for token in split_email_entries(raw) {
                match normalized_email(&token) {
                    Some(email) => candidates.push((None, None, None, email)),
                    None => invalid.push(token),
                }
            }
        }
    }
    if !invalid.is_empty() {
        invalid.truncate(5);
        return Err((
            StatusCode::BAD_REQUEST,
            format!("invalid_email: {}", invalid.join(", ")),
        ));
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
    use super::{
        is_failed_status, metrics_with_summary, normalized_email, split_email_entries,
        summarize_statuses, RecipientSummary,
    };
    use serde_json::json;

    #[test]
    fn normalized_email_deduplicates_case_and_whitespace() {
        assert_eq!(normalized_email("  Investor@Example.COM "), Some("investor@example.com".to_string()));
        assert_eq!(
            normalized_email("investor@example.com"),
            normalized_email(" INVESTOR@example.com ")
        );
        assert_eq!(normalized_email("   "), None);
        assert_eq!(normalized_email("missing-at"), None);
        assert_eq!(normalized_email(&format!("{}@example.com", "a".repeat(250))), None);
    }

    #[test]
    fn malformed_or_concatenated_emails_are_rejected() {
        for bad in [
            "a@example.comb@example.com", "a@example.comb@example.com ", "a b@example.com",
            "a@example", ".a@example.com", "a@-example.com", "a@example.com\nb@example.com",
        ] {
            assert_eq!(normalized_email(bad), None, "{bad}");
        }
        assert_eq!(normalized_email("a@example.com"), Some("a@example.com".to_string()));
    }

    #[test]
    fn splits_explicit_email_inputs_on_newlines_commas_semicolons_and_space() {
        let parsed = split_email_entries(
            "one@example.com\nTwo@example.com, three@example.com; four@example.com  five@example.com",
        );
        assert_eq!(
            parsed,
            vec!["one@example.com", "Two@example.com", "three@example.com", "four@example.com", "five@example.com"]
        );
    }

    #[test]
    fn summary_counts_queued_pending_suppressed_and_dead_letter_failures() {
        let summary = summarize_statuses(vec![
            Some("queued".to_string()), Some("pending".to_string()), None,
            Some("sent".to_string()), Some("delivered".to_string()), Some("failed".to_string()),
            Some("dead_letter".to_string()), Some("suppressed".to_string()),
            Some("consent_skipped".to_string()), Some("skipped".to_string()),
        ]);
        assert_eq!(
            summary,
            RecipientSummary {
                total: 10, queued: 1, pending: 2, sent: 1,
                delivered: 1, failed: 2, suppressed: 2, skipped: 1,
            }
        );
        assert!(is_failed_status(Some("dead_letter")));
        assert!(is_failed_status(Some(" FAILED ")));
        assert!(!is_failed_status(Some("sent")));
    }

    #[test]
    fn live_metrics_merge_rows_and_count_dead_letter_as_failed() {
        let summary = summarize_statuses(vec![
            Some("dead_letter".to_string()), Some("queued".to_string()), Some("suppressed".to_string()),
        ]);
        let merged = metrics_with_summary(
            Some(&json!({"failed": 0, "opened": 4, "approval": {"state": "approved"}})),
            &summary,
        );
        assert_eq!(merged["failed"], json!(1));
        assert_eq!(merged["queued"], json!(1));
        assert_eq!(merged["pending"], json!(0));
        assert_eq!(merged["suppressed"], json!(1));
        assert_eq!(merged["opened"], json!(4));
        assert_eq!(merged["approval"]["state"], json!("approved"));
    }
}
