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

use crate::campaign_audience::{conflict, resolve, targeted};
use crate::campaigns::XrmCampaign;
use crate::schema::marketing_campaigns;
use crate::segment::{preview_wire_segment, suppressed_xrm_emails, WireSegment};
use crate::state::AppState;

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

/// `POST /api/xrm/campaigns/:id/approval` — request, approve or reject a draft.
pub async fn set_campaign_approval(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(req): Json<ApprovalRequest>,
) -> ApiResult<Json<Value>> {
    let mut conn = state
        .conn
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}")))?;
    let campaign = load_campaign(&mut conn, &headers, id)?;
    let actor = crate::scope::email_from_jwt(&headers)
        .or_else(|| crate::scope::email_from_session(&headers))
        .unwrap_or_else(|| "unknown".to_string());
    let now = Utc::now().to_rfc3339();
    let mut metrics = metrics_object(campaign.metrics.clone());
    let previous = metrics
        .get("approval")
        .and_then(|a| a.get("state"))
        .and_then(Value::as_str)
        .unwrap_or("none")
        .to_string();

    if targeted(&campaign) {
        if campaign.status.as_deref() != Some("draft") || campaign.sent_at.is_some() {
            return Err(conflict());
        }
        if req.action != "reject" {
            let audience = resolve(&mut conn, &campaign)?;
            let reviewed = metrics.get("approval").and_then(|value| value["fingerprint"].as_str());
            if audience.contacts.is_empty() || req.fingerprint.as_ref() != Some(&audience.fingerprint)
                || (req.action == "approve" && reviewed != Some(audience.fingerprint.as_str()))
                || ["subject", "body"].iter().any(|key| metrics.get(*key).and_then(Value::as_str).unwrap_or("").trim().is_empty()) {
                return Err(conflict());
            }
        }
    }
    let mut approval = match req.action.as_str() {
        "request" => {
            if previous == "approved" {
                return Err((StatusCode::CONFLICT, "already approved".to_string()));
            }
            json!({
                "state": "pending",
                "requested_by": actor,
                "requested_at": now,
                "note": req.note,
            })
        }
        "approve" | "reject" => {
            if previous != "pending" {
                return Err((
                    StatusCode::CONFLICT,
                    "approval not pending".to_string(),
                ));
            }
            let state = if req.action == "approve" {
                "approved"
            } else {
                "rejected"
            };
            json!({
                "state": state,
                "requested_by": metrics.get("approval").and_then(|a| a.get("requested_by")).cloned().unwrap_or(json!(null)),
                "requested_at": metrics.get("approval").and_then(|a| a.get("requested_at")).cloned().unwrap_or(json!(null)),
                "decided_by": actor,
                "decided_at": now,
                "note": req.note,
            })
        }
        _ => return Err((StatusCode::BAD_REQUEST, "unknown approval action".to_string())),
    };
    if targeted(&campaign) {
        approval["fingerprint"] = json!(req.fingerprint);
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
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Update error: {e}")))?;
    if changed != 1 { return Err(conflict()); }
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
    let metrics = metrics_object(campaign.metrics.clone());
    let approval = metrics.get("approval").cloned().unwrap_or(json!({"state":"none"}));
    if targeted(&campaign) {
        let audience = resolve(&mut conn, &campaign)?;
        let items: Vec<_> = audience.contacts.iter().take(10)
            .map(|(id, email, name)| json!({"id":id, "email":email, "name":name})).collect();
        return Ok(Json(json!({
            "campaign_id": id, "recipients": audience.contacts.len(), "excluded": audience.excluded,
            "items": items, "approval": approval, "fingerprint": audience.fingerprint,
            "updated_at": campaign.updated_at
        })));
    }
    // The wizard stores a bare WireSegment under `metrics.segment` (the same
    // shape the list builder posts), not a wrapped preview request.
    let wire: Option<WireSegment> = metrics
        .get("segment")
        .and_then(|value| serde_json::from_value(value.clone()).ok());

    let (recipients, excluded, items) = match wire {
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
    };

    Ok(Json(json!({
        "campaign_id": id,
        "recipients": recipients,
        "excluded": excluded,
        "items": items,
        "approval": approval,
        "branch_id": campaign.branch_id,
    })))
}
