//! #3073 — campaign draft approval gate and honest recipient counts.
//!
//! The Campaign Studio can compose a draft and ask a second user to review
//! it. Approval state lives in the campaign's `metrics` JSON so no migration
//! is needed, and the send endpoint refuses a draft that has not been
//! explicitly approved. Recipient counts reuse the same structured segment
//! evaluator as the list preview, so a number shown to a reviewer is the
//! number the sender will actually address after consent suppression.

use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use chrono::Utc;
use diesel::prelude::*;
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;
use uuid::Uuid;

use crate::campaign_audience::{resolve, targeted};
use crate::campaigns::XrmCampaign;
use crate::schema::marketing_campaigns;
use crate::segment::{preview_wire_segment, suppressed_xrm_emails, WireSegment};
use crate::state::AppState;
use crate::template_impact::content_version;

#[derive(Debug, Deserialize)]
pub struct ApprovalRequest {
    pub action: String,
    pub note: Option<String>,
    pub fingerprint: Option<String>,
}

type ApiResult<T> = Result<T, (StatusCode, String)>;

pub(crate) fn load_campaign(
    conn: &mut diesel::PgConnection,
    headers: &HeaderMap,
    id: Uuid,
) -> ApiResult<XrmCampaign> {
    let campaign: XrmCampaign = marketing_campaigns::table
        .filter(marketing_campaigns::id.eq(id))
        .first(conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "Campaign not found".to_string()))?;
    crate::campaigns::authorize_campaign(&campaign, conn, headers)?;
    Ok(campaign)
}

fn metrics_object(value: Option<Value>) -> serde_json::Map<String, Value> {
    value
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_else(Default::default)
}

/// An approval is real only when the server recorded a named requester, a
/// named reviewer and the decision timestamp. Legacy metrics that carry a bare
/// `{"state":"approved"}` are not a decision and must never unlock a send.
pub(crate) fn approval_is_backed(metrics: Option<&Value>) -> bool {
    let Some(approval) = metrics.and_then(|value| value.get("approval")) else {
        return false;
    };
    approval.get("state").and_then(Value::as_str) == Some("approved")
        && approval
            .get("requested_by")
            .and_then(Value::as_str)
            .is_some_and(|value| !value.trim().is_empty())
        && approval
            .get("decided_by")
            .and_then(Value::as_str)
            .is_some_and(|value| !value.trim().is_empty())
        && approval
            .get("decided_at")
            .and_then(Value::as_str)
            .is_some_and(|value| !value.trim().is_empty())
}

/// The reviewed audience fingerprint must still match the approval record.
pub(crate) fn approved_for(metrics: Option<&Value>, fingerprint: &str) -> bool {
    approval_is_backed(metrics)
        && metrics
            .and_then(|value| value.get("approval"))
            .and_then(|approval| approval.get("fingerprint"))
            .and_then(Value::as_str)
            == Some(fingerprint)
}

fn note_of(note: Option<&str>) -> Option<String> {
    note.map(|value| value.chars().take(2000).collect())
}

type ApprovalError = (StatusCode, Json<Value>);

fn approval_conflict(reason: &str) -> ApprovalError {
    (StatusCode::CONFLICT, Json(json!({"error": "approval_conflict", "reason": reason})))
}

fn approval_error((status, message): (StatusCode, String)) -> ApprovalError {
    if status == StatusCode::CONFLICT {
        return approval_conflict("stale_review");
    }
    if status.is_server_error() {
        log::error!("Campaign approval failed: {message}");
        return (status, Json(json!({"error": "approval_unavailable"})));
    }
    (status, Json(json!({"error": message})))
}

/// `POST /api/xrm/campaigns/:id/approval` — request, approve or reject a draft.
pub async fn set_campaign_approval(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(req): Json<ApprovalRequest>,
) -> Result<Json<Value>, ApprovalError> {
    let mut conn = state
        .conn
        .get()
        .map_err(|e| approval_error((StatusCode::INTERNAL_SERVER_ERROR, e.to_string())))?;
    let campaign = load_campaign(&mut conn, &headers, id).map_err(approval_error)?;
    // A campaign that is already delivering or delivered can no longer change
    // its review decision; otherwise a late request could overwrite the
    // approval that authorised the send.
    if campaign.sent_at.is_some()
        || matches!(
            campaign.status.as_deref(),
            Some("sending" | "sent" | "completed")
        )
    {
        return Err(approval_conflict("delivery_started"));
    }
    let actor = crate::scope::email_from_jwt(&headers)
        .or_else(|| crate::scope::email_from_session(&headers))
        .unwrap_or_else(|| "unknown".to_string());
    // A decision must belong to a verified principal. Recording "unknown" as
    // the approver would be a fake approval and must never unlock a send.
    if matches!(req.action.as_str(), "approve" | "reject") && actor == "unknown" {
        return Err((
            StatusCode::FORBIDDEN,
            Json(json!({"error": "verified_reviewer_required"})),
        ));
    }
    let note = note_of(req.note.as_deref());
    let now = Utc::now().to_rfc3339();
    let mut metrics = metrics_object(campaign.metrics.clone());
    let previous = metrics
        .get("approval")
        .and_then(|a| a.get("state"))
        .and_then(Value::as_str)
        .unwrap_or("none")
        .to_string();
    let previous_fingerprint = metrics
        .get("approval")
        .and_then(|a| a.get("fingerprint"))
        .and_then(Value::as_str)
        .map(str::to_owned);

    if targeted(&campaign) {
        if campaign.status.as_deref() != Some("draft") || campaign.sent_at.is_some() {
            return Err(approval_conflict("not_draft"));
        }
        if req.action != "reject" {
            let audience = resolve(&mut conn, &campaign).map_err(approval_error)?;
            let reviewed = metrics.get("approval").and_then(|value| value["fingerprint"].as_str());
            if audience.contacts.is_empty() {
                return Err(approval_conflict("empty_audience"));
            }
            if req.fingerprint.as_ref() != Some(&audience.fingerprint)
                || (req.action == "approve" && reviewed != Some(audience.fingerprint.as_str()))
                || ["subject", "body"].iter().any(|key| metrics.get(*key).and_then(Value::as_str).unwrap_or("").trim().is_empty()) {
                return Err(approval_conflict("stale_review"));
            }
        }
    }
    let mut approval = match req.action.as_str() {
        "request" => {
            if previous == "approved" {
                return Err(approval_conflict("already_approved"));
            }
            json!({
                "state": "pending",
                "requested_by": actor,
                "requested_at": now,
                "note": note,
            })
        }
        "approve" | "reject" => {
            if previous != "pending" {
                return Err(approval_conflict("not_pending"));
            }
            let requested_by = metrics
                .get("approval")
                .and_then(|a| a.get("requested_by"))
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            if requested_by.is_empty() {
                return Err(approval_conflict("stale_review"));
            }
            let state = if req.action == "approve" {
                "approved"
            } else {
                "rejected"
            };
            json!({
                "state": state,
                "requested_by": requested_by,
                "requested_at": metrics.get("approval").and_then(|a| a.get("requested_at")).cloned().unwrap_or(json!(null)),
                "decided_by": actor,
                "decided_at": now,
                "note": note,
            })
        }
        _ => return Err((StatusCode::BAD_REQUEST, Json(json!({"error": "unknown_approval_action"})))),
    };
    if req.action == "approve" {
        // #3614 — bind the decision to the pinned content the reviewer saw.
        // The durable worker compares this fingerprint with the snapshot before
        // it sends, so a later content rewrite cannot inherit the approval.
        approval["content_version"] = content_version(
            metrics.get("subject").and_then(Value::as_str),
            metrics.get("body").and_then(Value::as_str),
        )
        .map(Value::String)
        .unwrap_or(Value::Null);
    }
    if targeted(&campaign) {
        let fingerprint: Option<Value> = match req.action.as_str() {
            // On reject keep the previously reviewed fingerprint unless the
            // caller supplied one; both sides are JSON strings.
            "reject" => req
                .fingerprint
                .clone()
                .map(Value::String)
                .or(previous_fingerprint.clone().map(Value::String)),
            _ => req.fingerprint.clone().map(Value::String),
        };
        approval["fingerprint"] = fingerprint.unwrap_or(Value::Null);
    }
    metrics.insert("approval".to_string(), approval.clone());
    let changed = diesel::update(
        marketing_campaigns::table.filter(marketing_campaigns::id.eq(id))
            .filter(marketing_campaigns::updated_at.is_not_distinct_from(campaign.updated_at)),
    )
    .set((
        marketing_campaigns::metrics.eq(Some(Value::Object(metrics))),
        marketing_campaigns::updated_at.eq(Some(Utc::now())),
    ))
    .execute(&mut conn)
    .map_err(|e| approval_error((StatusCode::INTERNAL_SERVER_ERROR, e.to_string())))?;
    if changed != 1 { return Err(approval_conflict("concurrent_update")); }
    Ok(Json(json!({ "approval": approval, "previous": previous })))
}

/// `GET /api/xrm/campaigns/:id/recipients` — exact, pre-send recipient count.
pub async fn campaign_recipients(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let mut conn = state
        .conn
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}")))?;
    let campaign = load_campaign(&mut conn, &headers, id)?;
    let summary = crate::campaign_recipients::campaign_recipient_summary(&mut conn, id)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Recipient summary error: {e}")))?;
    let metrics = metrics_object(campaign.metrics.clone());
    let approval = metrics.get("approval").cloned().unwrap_or(json!({"state":"none"}));
    if targeted(&campaign) {
        let audience = resolve(&mut conn, &campaign)?;
        let items: Vec<_> = audience.contacts.iter().take(10)
            .map(|(id, email, name)| json!({"id":id, "email":email, "name":name})).collect();
        return Ok(Json(json!({
            "campaign_id": id, "recipients": audience.contacts.len(), "excluded": audience.excluded,
            "items": items, "approval": approval, "fingerprint": audience.fingerprint,
            "summary": summary, "updated_at": campaign.updated_at
        })));
    }
    // The wizard stores a bare WireSegment under `metrics.segment` (the same
    // shape the list builder posts), not a wrapped preview request.
    let wire: Option<WireSegment> = metrics
        .get("segment")
        .and_then(|value| serde_json::from_value(value.clone()).ok());

    let (recipients, excluded, items) = if summary.total > 0 {
        // #4640 — appended/mid-run recipients are rows in marketing_recipients;
        // they are the source of truth once the campaign owns a queue, so the
        // monitor refreshes after Add recipients instead of showing a stale
        // branch/segment preview count.
        (
            summary.total.saturating_sub(summary.suppressed),
            summary.suppressed,
            json!([]),
        )
    } else {
        match wire {
            Some(segment) => {
                let preview = preview_wire_segment(&mut conn, campaign.branch_id, &segment)
                    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Preview error: {e}")))?;
                (
                    preview.matched,
                    preview.suppressed,
                    serde_json::to_value(preview.matches).unwrap_or_else(|_| json!([])),
                )
            }
            None => {
                // No structured segment saved: every contact in the branch is a
                // candidate, minus the consent-suppressed addresses.
                let suppressed = suppressed_xrm_emails(&mut conn, campaign.branch_id)
                    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Suppression query: {e}")))?;
                let rows: Vec<(Uuid, Option<String>, Option<String>)> = crate::schema::xrm_contacts::table
                    .filter(crate::schema::xrm_contacts::branch_id.eq(campaign.branch_id))
                    .select((
                        crate::schema::xrm_contacts::id,
                        crate::schema::xrm_contacts::email,
                        crate::schema::xrm_contacts::first_name,
                    ))
                    .load(&mut conn)
                    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Query error: {e}")))?;
                let mut recipients = 0i64;
                let mut items = Vec::new();
                for (contact_id, email, first_name) in rows {
                    let address = email.unwrap_or_else(Default::default);
                    if suppressed.contains(&address.trim().to_lowercase()) {
                        continue;
                    }
                    recipients += 1;
                    if items.len() < 10 {
                        items.push(json!({
                            "id": contact_id,
                            "email": address,
                            "name": first_name.unwrap_or_else(Default::default),
                        }));
                    }
                }
                (recipients, suppressed.len() as i64, json!(items))
            }
        }
    };

    Ok(Json(json!({
        "campaign_id": id,
        "recipients": recipients,
        "excluded": excluded,
        "items": items,
        "approval": approval,
        "summary": summary,
        "branch_id": campaign.branch_id,
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bare_approved_state_is_not_a_decision() {
        let metrics = json!({"approval": {"state": "approved"}});
        assert!(!approval_is_backed(Some(&metrics)));
    }

    #[test]
    fn a_decision_needs_a_requester_reviewer_and_timestamp() {
        let complete = json!({"approval": {
            "state": "approved",
            "requested_by": "author@example.org",
            "decided_by": "reviewer@example.org",
            "decided_at": "2026-12-13T10:00:00Z",
            "fingerprint": "f1"
        }});
        assert!(approval_is_backed(Some(&complete)));
        assert!(approved_for(Some(&complete), "f1"));
        assert!(!approved_for(Some(&complete), "f2"));

        let missing_reviewer = json!({"approval": {
            "state": "approved",
            "requested_by": "author@example.org",
            "decided_by": "  ",
            "decided_at": "2026-12-13T10:00:00Z",
            "fingerprint": "f1"
        }});
        assert!(!approval_is_backed(Some(&missing_reviewer)));
        assert!(!approved_for(Some(&missing_reviewer), "f1"));
    }

    #[test]
    fn pending_or_rejected_never_counts_as_approved() {
        for state in ["pending", "rejected", "none"] {
            let metrics = json!({"approval": {
                "state": state,
                "requested_by": "author@example.org",
                "decided_by": "reviewer@example.org",
                "decided_at": "2026-12-13T10:00:00Z",
                "fingerprint": "f1"
            }});
            assert!(!approval_is_backed(Some(&metrics)), "{state}");
        }
        assert!(!approval_is_backed(None));
    }
}
