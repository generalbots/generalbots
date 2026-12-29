//! Campaign send / fan-out for the XRM campaign routes (#3078 split).
//!
//! Extracted from `campaigns.rs` so each file owns one responsibility: the
//! campaign CRUD stays in `campaigns`, the delivery path (recipients, consent
//! gate, counters) lives here. `campaigns::send_campaign` re-exports it so the
//! registered route path is unchanged.

use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use chrono::Utc;
use diesel::prelude::*;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use uuid::Uuid;

use crate::campaign_audience::{conflict, db_error, resolve, targeted};
use crate::campaigns::{authorize_campaign, XrmCampaign};
use crate::email_bulk::{plain_param, render_personalized, render_plain};
use crate::schema::{marketing_campaigns, marketing_contacts, marketing_list_contacts, marketing_recipients, marketing_templates};
use crate::state::{is_configured_receipt, is_transport_unavailable, AppState};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SendTerminalState {
    row_status: &'static str,
    metrics_status: &'static str,
    response_status: &'static str,
    sent_at: bool,
}

/// #4416 — only an accepted recipient makes a campaign "sent". When nothing
/// was accepted the campaign is never stamped as sent; a campaign that was
/// still a draft stays a draft (with its audience) so it can be retried once
/// the delivery transport is configured.
fn terminal_send_state(sent: i32, original_status: Option<&str>) -> SendTerminalState {
    if sent > 0 {
        SendTerminalState {
            row_status: "sent",
            metrics_status: "sent",
            response_status: "completed",
            sent_at: true,
        }
    } else {
        SendTerminalState {
            row_status: if original_status == Some("draft") {
                "draft"
            } else {
                "failed"
            },
            metrics_status: "failed",
            response_status: "failed",
            sent_at: false,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct SendCampaignRequest {
    pub fingerprint: Option<String>,
    pub list_id: Option<Uuid>,
    pub contact_ids: Option<Vec<Uuid>>,
    pub template_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CampaignSendResult {
    pub campaign_id: Uuid,
    pub total_recipients: i32,
    pub sent: i32,
    pub failed: i32,
    pub pending: i32,
}

pub async fn send_campaign(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(campaign_id): Path<Uuid>,
    body: Option<Json<SendCampaignRequest>>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let req = body.map(|Json(r)| r).unwrap_or(SendCampaignRequest {
        fingerprint: None,
        list_id: None,
        contact_ids: None,
        template_id: None,
    });
    let mut conn = state.conn.get().map_err(|e| {
        (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}"))
    })?;

    let campaign: XrmCampaign = marketing_campaigns::table
        .filter(marketing_campaigns::id.eq(campaign_id))
        .first(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "Campaign not found".to_string()))?;
    authorize_campaign(&campaign, &mut conn, &headers)?;
    if campaign.metrics.as_ref()
        .and_then(|m| m.get("experiment"))
        .and_then(|e| e.get("enabled"))
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false)
    {
        return Err((
            StatusCode::CONFLICT,
            "experiment campaigns must be published with their reviewed A/B plan".to_string(),
        ));
    }

    // #3074 — a campaign is sent at most once. The check happens before any
    // recipient work so a retry cannot double-send or double-count.
    let already_sent = campaign.sent_at.is_some()
        || campaign
            .metrics
            .as_ref()
            .and_then(|m| m.get("status"))
            .and_then(|s| s.as_str())
            == Some("sent");
    if already_sent {
        return Err((StatusCode::CONFLICT, "campaign already sent".to_string()));
    }

    // #3073 — a draft must be explicitly approved before any send path runs.
    // The record must be a real decision (named requester + reviewer + time),
    // not a client-supplied `{"state":"approved"}` payload.
    if !crate::campaign_approval::approval_is_backed(campaign.metrics.as_ref()) {
        return Err((
            StatusCode::FORBIDDEN,
            "campaign approval required".to_string(),
        ));
    }

    let campaign_type = campaign.campaign_type.clone();
    let category_campaign = targeted(&campaign);
    let bot_id = if category_campaign {
        use crate::schema::bots;
        bots::table.filter(bots::branch_id.eq(campaign.branch_id))
            .filter(bots::is_active.eq(true))
            .order((bots::is_default_for_branch.desc(), bots::created_at.asc()))
            .select(bots::id).first::<Uuid>(&mut conn).optional().map_err(db_error)?
            .ok_or_else(|| (StatusCode::UNPROCESSABLE_ENTITY, "No active sender in this branch".to_string()))?
    } else {
        state.get_scope().2
    };

    // Resolve recipients: explicit contact ids, then an explicit list id,
    // then whatever is already linked to this campaign. #2537: consent and
    // XRM suppression are applied even if list membership is stale.
    let suppressed = if category_campaign {
        Default::default()
    } else {
        crate::segment::suppressed_xrm_emails(&mut conn, campaign.branch_id).map_err(db_error)?
    };
    // #4659 — send paths may pass a contact id while `email_tracking`
    // expects the campaign `marketing_recipients` row id. `send_campaign_email`
    // resolves the reference before inserting tracking or snapshot rows.
    let contacts: Vec<(Uuid, String, String)> = if category_campaign {
        let audience = resolve(&mut conn, &campaign)?;
        if req.list_id.is_some() || req.contact_ids.is_some() || req.template_id.is_some()
            || req.fingerprint.as_ref() != Some(&audience.fingerprint)
            || !crate::campaign_approval::approved_for(
                campaign.metrics.as_ref(),
                &audience.fingerprint,
            )
            || audience.contacts.is_empty() {
            return Err(conflict());
        }
        // Claim before the first external effect. A second confirmation, or a
        // campaign edited after the preview, cannot begin a concurrent send.
        let claimed = diesel::update(marketing_campaigns::table
            .filter(marketing_campaigns::id.eq(campaign_id))
            .filter(marketing_campaigns::status.eq("draft"))
            .filter(marketing_campaigns::sent_at.is_null())
            .filter(marketing_campaigns::updated_at.is_not_distinct_from(campaign.updated_at)))
            .set((marketing_campaigns::status.eq("sending"), marketing_campaigns::updated_at.eq(Utc::now())))
            .execute(&mut conn).map_err(db_error)?;
        if claimed != 1 { return Err(conflict()); }
        audience.contacts
    } else if let Some(ids) = &req.contact_ids {
        let query = marketing_contacts::table
            .filter(marketing_contacts::branch_id.eq(campaign.branch_id))
            .filter(marketing_contacts::id.eq_any(ids))
            .select((marketing_contacts::id, marketing_contacts::email, marketing_contacts::name, marketing_contacts::subscribed, marketing_contacts::metadata))
            .load::<(Uuid, String, Option<String>, Option<bool>, Option<serde_json::Value>)>(&mut conn)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Query error: {e}")))?;
        crate::segment::resolve_send_contacts(query, &suppressed)
    } else if let Some(list_id) = req.list_id {
        let query = marketing_contacts::table
            .inner_join(
                marketing_list_contacts::table
                    .on(marketing_list_contacts::contact_id.eq(marketing_contacts::id)),
            )
            .filter(marketing_list_contacts::list_id.eq(list_id))
            .filter(marketing_contacts::branch_id.eq(campaign.branch_id))
            .select((marketing_contacts::id, marketing_contacts::email, marketing_contacts::name, marketing_contacts::subscribed, marketing_contacts::metadata))
            .load::<(Uuid, String, Option<String>, Option<bool>, Option<serde_json::Value>)>(&mut conn)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Query error: {e}")))?;
        crate::segment::resolve_send_contacts(query, &suppressed)
    } else {
        let query = marketing_recipients::table
            .filter(marketing_recipients::campaign_id.eq(campaign_id))
            .select((
                marketing_recipients::id,
                marketing_recipients::email,
                marketing_recipients::name,
            ))
            .load::<(Uuid, Option<String>, Option<String>)>(&mut conn)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Query error: {e}")))?;
        let linked: Vec<(Uuid, String, String)> = query
            .into_iter()
            .map(|(rid, email, name)| (rid, email.unwrap_or_else(String::new), name.unwrap_or_else(String::new)))
            .collect();
        crate::segment::drop_suppressed(linked, &suppressed)
    };

    if contacts.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "No recipients resolved for campaign".to_string(),
        ));
    }

    // Resolve a template (subject + body) when requested; otherwise use the
    // campaign's stored settings payload.
    let (subject, body_html) = if let Some(template_id) = req.template_id {
        let row: Option<(Option<String>, Option<String>)> = marketing_templates::table
            .filter(marketing_templates::id.eq(template_id))
            .select((marketing_templates::subject, marketing_templates::body))
            .first(&mut conn)
            .optional()
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Query error: {e}")))?;
        row.map(|(s, b)| (s.unwrap_or_else(String::new), b))
            .unwrap_or_else(|| ("Newsletter".to_string(), None))
    } else {
        let default_metrics = serde_json::json!({});
        let template_data = campaign.metrics.as_ref().unwrap_or(&default_metrics);
        let subject = template_data
            .get("subject")
            .and_then(|s| s.as_str())
            .unwrap_or("Newsletter")
            .to_string();
        let body_html = template_data.get("body").and_then(|b| b.as_str()).map(String::from);
        (subject, body_html)
    };

    let mut sent = 0i32;
    let mut failed = 0i32;
    let mut transport_unavailable = false;

    let is_whatsapp = campaign_type == "whatsapp";

    for (contact_id, email, name) in contacts {
        if is_whatsapp {
            let message = render_plain(body_html.as_deref().unwrap_or(""), &name, &email);
            let safe_name = plain_param(&name);
            match (state.send_whatsapp)(bot_id, &email, &message, Some(safe_name.as_str()), None) {
                Ok(receipt) if is_configured_receipt(&receipt) => {
                    if let Err(e) =
                        set_recipient_status(&mut conn, campaign_id, contact_id, "sent", None)
                    {
                        log::warn!("Failed to record sent status for campaign recipient: {e}");
                    }
                    sent += 1;
                }
                Ok(_) => {
                    let error = "WhatsApp transport did not acknowledge delivery".to_string();
                    if let Err(status_err) = set_recipient_status(
                        &mut conn,
                        campaign_id,
                        contact_id,
                        "failed",
                        Some(error),
                    ) {
                        log::warn!("Failed to record failed status: {status_err}");
                    }
                    failed += 1;
                }
                Err(e) => {
                    if is_transport_unavailable(&e) {
                        transport_unavailable = true;
                    }
                    if let Err(status_err) =
                        set_recipient_status(&mut conn, campaign_id, contact_id, "failed", Some(e))
                    {
                        log::warn!("Failed to record failed status: {status_err}");
                    }
                    failed += 1;
                }
            }
        } else {
            if category_campaign && crate::compliance::suppression::SuppressionStore::global()
                .is_suppressed(&crate::compliance::suppression::SuppressionKey::new(
                    campaign.branch_id, crate::compliance::MarketingChannel::Email, &email)) {
                failed += 1;
                continue;
            }
            let personalized_body =
                body_html.as_ref().map(|html| render_personalized(html, &name, &email));
            let payload = crate::email::EmailCampaignPayload {
                to: email.clone(),
                subject: subject.clone(),
                body_html: personalized_body,
                body_text: None,
                campaign_id: Some(campaign_id),
                recipient_id: (!category_campaign).then_some(contact_id),
            };
            let result = crate::email::send_campaign_email(&state, bot_id, payload).await;
            let delivered = match &result {
                Ok(response) if response.success => true,
                Ok(response) => {
                    if matches!(response.error.as_deref(), Some(e) if is_transport_unavailable(e)) {
                        transport_unavailable = true;
                    }
                    false
                }
                Err(error) => {
                    if is_transport_unavailable(error) {
                        transport_unavailable = true;
                    }
                    if !category_campaign {
                        return Err((StatusCode::INTERNAL_SERVER_ERROR, error.clone()));
                    }
                    false
                }
            };
            if delivered {
                sent += 1;
            } else {
                failed += 1;
            }
        }
    }

    // #3074 — keep the approval decision, segment and template metadata in
    // the metrics jsonb; only the counters change when a send completes.
    let terminal = terminal_send_state(sent, campaign.status.as_deref());
    let completed_at = Utc::now();
    let mut metrics = campaign
        .metrics
        .clone()
        .and_then(|m| m.as_object().cloned())
        .unwrap_or_else(Default::default);
    metrics.insert("sent".to_string(), serde_json::json!(sent));
    metrics.insert("failed".to_string(), serde_json::json!(failed));
    metrics.insert("status".to_string(), serde_json::json!(terminal.metrics_status));
    if terminal.sent_at {
        metrics.insert(
            "sent_at".to_string(),
            serde_json::json!(completed_at.to_rfc3339()),
        );
    } else {
        metrics.remove("sent_at");
    }
    if let Err(e) = diesel::update(
        marketing_campaigns::table.filter(marketing_campaigns::id.eq(campaign_id)),
    )
    .set((
        marketing_campaigns::metrics.eq(Some(serde_json::Value::Object(metrics))),
        marketing_campaigns::status.eq(Some(terminal.row_status.to_string())),
        marketing_campaigns::sent_at.eq(terminal.sent_at.then_some(completed_at)),
        marketing_campaigns::updated_at.eq(Some(completed_at)),
    ))
    .execute(&mut conn)
    {
        return Err(db_error(e));
    }

    let mut response = serde_json::json!({
        "campaign_id": campaign_id,
        "total": sent + failed,
        "sent": sent,
        "failed": failed,
        "status": terminal.response_status
    });
    if transport_unavailable && sent == 0 {
        response["error"] = serde_json::json!("transport_unavailable");
    }
    Ok(Json(response))
}

/// Marks a campaign recipient as sent or failed, recording the error message
/// and timestamp when relevant.
fn set_recipient_status(
    conn: &mut diesel::PgConnection,
    campaign_id: Uuid,
    recipient_id: Uuid,
    status: &str,
    error_message: Option<String>,
) -> diesel::QueryResult<usize> {
    diesel::update(
        marketing_recipients::table
            .filter(marketing_recipients::campaign_id.eq(campaign_id))
            .filter(marketing_recipients::id.eq(recipient_id)),
    )
    .set((
        marketing_recipients::status.eq(status),
        marketing_recipients::failed_at.eq(if status == "failed" {
            Some(chrono::Utc::now())
        } else {
            None
        }),
        marketing_recipients::error_message.eq(error_message),
    ))
    .execute(conn)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_accepted_recipients_never_stamp_campaign_as_sent() {
        let draft = terminal_send_state(0, Some("draft"));
        assert_eq!(draft.row_status, "draft");
        assert_eq!(draft.metrics_status, "failed");
        assert_eq!(draft.response_status, "failed");
        assert!(!draft.sent_at);

        let other = terminal_send_state(0, Some("approved"));
        assert_eq!(other.row_status, "failed");
        assert!(!other.sent_at);
        assert_eq!(other.response_status, "failed");
    }

    #[test]
    fn send_audience_reads_membership_table_not_legacy_list_id() {
        let source = include_str!("campaign_send.rs");
        let prod = source.split("#[cfg(test)]").next().unwrap_or(source);
        assert!(prod.contains("marketing_list_contacts::list_id.eq(list_id)"));
        assert!(prod.contains("marketing_list_contacts::contact_id.eq(marketing_contacts::id)"));
        assert!(!prod.contains("marketing_contacts::list_id"));
    }

    #[test]
    fn accepted_recipients_complete_the_campaign() {
        let partial = terminal_send_state(1, Some("draft"));
        assert_eq!(partial.row_status, "sent");
        assert_eq!(partial.metrics_status, "sent");
        assert_eq!(partial.response_status, "completed");
        assert!(partial.sent_at);
    }
}
