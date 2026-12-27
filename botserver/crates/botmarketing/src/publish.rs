//! Multi-channel campaign publish (Campaign Studio fan-out).
//!
//! One designed campaign (metrics.subject/body/images jsonb) distributes to
//! email, WhatsApp and Instagram recipients from a chosen list. Recipient
//! tracking rows are written first so the unified monitor reflects every
//! per-recipient status (sent/failed/delivered/opened/clicked).

use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use diesel::prelude::*;
use serde::Deserialize;
use std::collections::HashSet;
use std::sync::Arc;
use uuid::Uuid;

use crate::compliance::{
    all_channels_failed_body, audience_has_consent, evaluate_send_gate, ChannelError,
    MarketingChannel,
};
use crate::email::EmailCampaignPayload;
use crate::email_bulk::render_personalized;
use crate::publish_support::{
    abandon_publish, begin_publish, channel_failure, finish_publish, hydrate_gate,
    lookup_publish_result, merge_metrics, plain_text, publish_instagram, record_skip_event,
    resolve_recipients, set_recipient_state,
};
use crate::publish_outcome::{
    fail_recipient, mark_recipient_sent, record_transport_unavailable, skip_recipient,
};
use crate::schema::{marketing_campaigns, marketing_recipients};
use crate::state::AppState;

#[derive(Debug, Deserialize)]
pub struct PublishRequest {
    pub list_id: Option<Uuid>,
    pub channels: Option<Vec<String>>,
    /// #3363 — client-generated key for this logical publish. A retry with the
    /// same key replays the stored result instead of fanning out twice.
    pub idempotency_key: Option<String>,
}

pub async fn publish_campaign(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(campaign_id): Path<Uuid>,
    Json(req): Json<PublishRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = state.conn.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}")))?;

    // #2536 — the durable list is the gate source of truth after a restart.
    hydrate_gate(&mut conn);

    let campaign: crate::campaigns::XrmCampaign = marketing_campaigns::table
        .filter(marketing_campaigns::id.eq(campaign_id))
        .first(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "Campaign not found".to_string()))?;
    crate::campaigns::authorize_campaign(&campaign, &mut conn, &headers)?;

    if crate::campaign_audience::targeted(&campaign) {
        return Err(crate::campaign_audience::conflict());
    }
    let (_, _, bot_id) = state.get_scope();
    let metrics = campaign.metrics.clone().unwrap_or_else(|| serde_json::json!({}));
    let subject = metrics
        .get("subject")
        .and_then(|s| s.as_str())
        .unwrap_or("Newsletter")
        .to_string();
    let body_html = metrics.get("body").and_then(|b| b.as_str()).unwrap_or("").to_string();
    let images = metrics.get("images").cloned().unwrap_or_else(|| serde_json::json!({}));

    let list_id = req.list_id.ok_or_else(|| {
        (StatusCode::BAD_REQUEST, "list_id is required — choose a marketing list".to_string())
    })?;

    // #4310 — replay a completed publish before resolving recipients again.
    let idempotency_key = req.idempotency_key.clone();
    if let Some(prior) = lookup_publish_result(&mut conn, campaign_id, idempotency_key.as_deref())? {
        return Ok(Json(prior));
    }
    // #4732 — a reviewed A/B plan must belong to this list and stay current.
    let plan = crate::campaign::experiment::prepare(&metrics, list_id).map_err(|e| e.http_error())?;
    // #2537/#3074 — consent and XRM suppression are applied at send time so a
    // stale membership row can never resurrect an opted-out recipient.
    let contacts = resolve_recipients(&mut conn, &campaign, list_id)?;
    let experiment = crate::campaign::experiment::bind(plan.as_ref(), &contacts).map_err(|e| e.http_error())?;

    let channels: Vec<String> = match req.channels {
        Some(c) if !c.is_empty() => c,
        _ => match campaign.campaign_type.as_str() {
            "multi" => vec!["email".into(), "whatsapp".into(), "instagram".into()],
            "whatsapp" => vec!["whatsapp".into()],
            "instagram" => vec!["instagram".into()],
            _ => vec!["email".into()],
        },
    };

    // #3363 — claim the client key before any mutation: a retry with the same
    // key gets the stored result, while a different key is a new publish.
    if let Some(prior) = begin_publish(&mut conn, campaign_id, idempotency_key.as_deref())? {
        return Ok(Json(prior));
    }

    // #4640 — publishing again is an append operation. Preserve terminal and
    // pending rows so a long-running campaign never loses delivery history or
    // re-sends an existing recipient.
    let existing_emails: Vec<Option<String>> = marketing_recipients::table
        .filter(marketing_recipients::campaign_id.eq(campaign_id))
        .select(marketing_recipients::email)
        .load(&mut conn)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Recipient query: {e}")))?;
    let mut existing = HashSet::new();
    for email in existing_emails.into_iter().flatten() {
        if let Some(normalized) = crate::campaign_recipients::normalized_email(&email) {
            existing.insert(normalized);
        }
    }

    let mut publish_contacts: Vec<crate::publish_support::RecipientRow> = Vec::new();
    let now = chrono::Utc::now();
    for (cid, email, name, phone, subscribed, metadata) in &contacts {
        let Some(normalized) = crate::campaign_recipients::normalized_email(email) else {
            continue;
        };
        if !existing.insert(normalized) {
            continue;
        }
        if crate::campaign::experiment::queue_holdout(&mut conn, experiment.as_ref(), &campaign, list_id, *cid, email, name.as_deref(), now).map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Queue holdout: {e}")))? { continue; }
        diesel::insert_into(marketing_recipients::table)
            .values((
                marketing_recipients::id.eq(Uuid::new_v4()),
                marketing_recipients::branch_id.eq(campaign.branch_id),
                marketing_recipients::campaign_id.eq(campaign_id),
                marketing_recipients::list_id.eq(list_id),
                marketing_recipients::contact_id.eq(*cid),
                marketing_recipients::email.eq(email.clone()),
                marketing_recipients::name.eq(name.clone()),
                marketing_recipients::status.eq("queued"),
                marketing_recipients::created_at.eq(now),
            ))
            .execute(&mut conn)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Queue recipients: {e}")))?;
        publish_contacts.push((
            *cid,
            email.clone(),
            name.clone(),
            phone.clone(),
            *subscribed,
            metadata.clone(),
        ));
    }

    let mut totals = serde_json::Map::new();
    // #2536 — typed per-channel failures. A channel with no provider must
    // never be reported as a successful send.
    let mut channel_errors = serde_json::Map::new();

    for channel in &channels {
        let mut sent = 0i64;
        let mut failed = 0i64;
        let mut skipped = 0i64;
        let mut transport_unavailable = false;
        match channel.as_str() {
            "email" => {
                for (cid, email, name, _phone, subscribed, metadata) in &publish_contacts {
                    if email.trim().is_empty() {
                        skipped += 1;
                        continue;
                    }
                    let decision = evaluate_send_gate(
                        campaign.branch_id,
                        MarketingChannel::Email,
                        email,
                        None,
                        *subscribed,
                        metadata.as_ref(),
                    );
                    if !decision.is_allowed() {
                        skipped += 1;
                        log::info!("email publish skipped for {email}: {}", decision.status());
                        skip_recipient(&mut conn, campaign.branch_id, campaign_id, "email",
                            Some(email.as_str()), *cid, decision.status());
                        continue;
                    }
                    let (subject_for, body_for) = crate::campaign::experiment::variant_content(
                        experiment.as_ref(), *cid, &subject, &body_html,
                    );
                    let personalized = render_personalized(&body_for, name.as_deref().unwrap_or(""), email);
                    let result = crate::email::send_campaign_email(
                        &state,
                        bot_id,
                        EmailCampaignPayload {
                            to: email.clone(),
                            subject: subject_for,
                            body_html: Some(personalized),
                            body_text: None,
                            campaign_id: Some(campaign_id),
                            recipient_id: Some(*cid),
                        },
                    )
                    .await;
                    match result {
                        Ok(r) if r.success => {
                            sent += 1;
                            mark_recipient_sent(&mut conn, campaign_id, *cid, "email");
                        }
                        Ok(r) => {
                            failed += 1;
                            if matches!(r.error.as_deref(), Some(err) if crate::state::is_transport_unavailable(err)) {
                                transport_unavailable = true;
                            }
                            fail_recipient(&mut conn, campaign_id, *cid, "email", r.error.as_deref());
                        }
                        Err(e) => {
                            failed += 1;
                            if crate::state::is_transport_unavailable(&e) {
                                transport_unavailable = true;
                            }
                            log::warn!("email send failed for {email}: {e}");
                            fail_recipient(&mut conn, campaign_id, *cid, "email", Some(&e));
                        }
                    }
                }
            }
            "whatsapp" => {
                for (cid, _email, name, phone, subscribed, metadata) in &publish_contacts {
                    let number = phone.as_deref().unwrap_or("").trim();
                    if number.is_empty() {
                        skipped += 1;
                        continue;
                    }
                    let decision = evaluate_send_gate(
                        campaign.branch_id,
                        MarketingChannel::Whatsapp,
                        number,
                        None,
                        *subscribed,
                        metadata.as_ref(),
                    );
                    if !decision.is_allowed() {
                        skipped += 1;
                        log::info!("whatsapp publish skipped for {number}: {}", decision.status());
                        skip_recipient(&mut conn, campaign.branch_id, campaign_id, "whatsapp",
                            Some(number), *cid, decision.status());
                        continue;
                    }
                    let (_, body_for) = crate::campaign::experiment::variant_content(
                        experiment.as_ref(), *cid, &subject, &body_html,
                    );
                    let message = plain_text(&body_for);
                    match (state.send_whatsapp)(bot_id, number, &message, name.as_deref(), None) {
                        Ok(receipt) if crate::state::is_configured_receipt(&receipt) => {
                            sent += 1;
                            mark_recipient_sent(&mut conn, campaign_id, *cid, "whatsapp");
                        }
                        Ok(_) => {
                            failed += 1;
                            log::warn!(
                                "whatsapp send failed for {number}: no provider acknowledgement"
                            );
                            fail_recipient(&mut conn, campaign_id, *cid, "whatsapp",
                                Some("WhatsApp transport did not acknowledge delivery"));
                        }
                        Err(e) => {
                            failed += 1;
                            if crate::state::is_transport_unavailable(&e) {
                                transport_unavailable = true;
                            }
                            log::warn!("whatsapp send failed for {number}: {e}");
                            fail_recipient(&mut conn, campaign_id, *cid, "whatsapp", Some(&e));
                        }
                    }
                }
            }
            "instagram" => {
                // #2536 — Instagram publishes to the brand account, not to
                // individual recipients. Gate the broadcast on its audience:
                // no consented contact on this branch/channel means no post.
                let eligible = audience_has_consent(
                    campaign.branch_id,
                    MarketingChannel::Instagram,
                    publish_contacts.iter().map(|(_, email, _, phone, subscribed, metadata)| {
                        (
                            email.as_str(),
                            phone.as_deref(),
                            *subscribed,
                            metadata.as_ref(),
                        )
                    }),
                );
                if !eligible {
                    let error = ChannelError::NoConsentedRecipients {
                        channel: "instagram".to_string(),
                    };
                    channel_errors.insert("instagram".to_string(), error.to_value());
                    record_skip_event(
                        &mut conn,
                        campaign.branch_id,
                        campaign_id,
                        "instagram",
                        None,
                        error.code(),
                    );
                }
                let image_url = if eligible {
                    images
                        .get("instagram")
                        .and_then(|v| v.as_array())
                        .and_then(|a| a.first())
                        .and_then(|v| v.as_str())
                        .or_else(|| {
                            images
                                .get("email")
                                .and_then(|v| v.as_array())
                                .and_then(|a| a.first())
                                .and_then(|v| v.as_str())
                        })
                        .map(String::from)
                } else {
                    None
                };
                let caption = plain_text(&body_html);
                match image_url {
                    Some(url) => {
                        let result = publish_instagram(&state, &bot_id, &url, &caption).await;
                        match result {
                            Ok(_) => {
                                sent += 1;
                                if let Err(error) = set_recipient_state(
                                    &mut conn,
                                    campaign_id,
                                    Uuid::nil(),
                                    "sent",
                                    None,
                                ) {
                                    log::error!("instagram recipient state not persisted: {error}");
                                }
                            }
                            Err(e) => {
                                failed += 1;
                                log::warn!("instagram publish failed: {e}");
                                if let Err(error) = set_recipient_state(
                                    &mut conn,
                                    campaign_id,
                                    Uuid::nil(),
                                    "failed",
                                    Some(&e),
                                ) {
                                    log::error!("instagram recipient state not persisted: {error}");
                                }
                            }
                        }
                    }
                    None => {
                        skipped += 1;
                        if eligible {
                            // Audience passed the gate but there is no image to
                            // post: record the skip so it is auditable too.
                            record_skip_event(
                                &mut conn,
                                campaign.branch_id,
                                campaign_id,
                                "instagram",
                                None,
                                "no_content",
                            );
                            log::warn!(
                                "instagram publish skipped: no generated image in metrics.images"
                            );
                        } else {
                            log::info!(
                                "instagram publish skipped: no consented recipients on list {list_id}"
                            );
                        }
                    }
                }
            }
            "sms" => {
                // #2536 — no SMS provider is wired. Return a typed error rather
                // than counting this as a successful delivery.
                channel_errors.insert(
                    "sms".to_string(),
                    channel_failure(&mut conn, campaign.branch_id, campaign_id, "sms"),
                );
                skipped += 1;
                log::warn!("sms publish rejected: no provider configured");
            }
            _ => {
                // #2536 — an unrecognised channel is never a silent skip.
                channel_errors.insert(
                    channel.clone(),
                    channel_failure(&mut conn, campaign.branch_id, campaign_id, channel),
                );
                skipped += 1;
                log::warn!("publish rejected unsupported channel {channel}: no provider configured");
            }
        }
        if transport_unavailable {
            record_transport_unavailable(
                &mut conn,
                campaign.branch_id,
                campaign_id,
                channel,
                &mut channel_errors,
            );
        }
        totals.insert(
            channel.clone(),
            serde_json::json!({ "sent": sent, "failed": failed, "skipped": skipped }),
        );
    }

    // Merge fan-out totals into the campaign metrics (counters preserved).
    merge_metrics(&mut conn, campaign_id, &totals).map_err(|e| {
        (StatusCode::INTERNAL_SERVER_ERROR, format!("Metrics update: {e}"))
    })?;

    let total_sent: i64 = totals.values().map(|v| v["sent"].as_i64().unwrap_or(0)).sum();
    let total_failed: i64 = totals.values().map(|v| v["failed"].as_i64().unwrap_or(0)).sum();

    // A request whose channels all failed the compliance gate or have no
    // provider is an error, never a successful publish. Mixed requests keep
    // their per-channel typed errors in the success payload below.
    if total_sent == 0 && !channel_errors.is_empty() {
        // Nothing was sent, so the key is free to be retried (for example
        // after the provider is configured) instead of staying "in progress".
        abandon_publish(&mut conn, campaign_id, idempotency_key.as_deref());
        return Err((
            StatusCode::BAD_REQUEST,
            all_channels_failed_body(&channel_errors),
        ));
    }

    let mut response = serde_json::json!({
        "success": channel_errors.is_empty(),
        "sent": total_sent,
        "failed": total_failed,
        "channels": totals,
        "channel_errors": channel_errors,
        "deduped": false,
    });
    crate::campaign::experiment::attach_summary(&mut response, experiment.as_ref());
    finish_publish(&mut conn, campaign_id, idempotency_key.as_deref(), &response);
    Ok(Json(response))
}
