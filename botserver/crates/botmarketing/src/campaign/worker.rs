//! Durable multi-channel campaign sender (#731).
//!
//! A background loop processes campaigns whose `status` is `scheduled` or
//! `running`. Per-campaign run control (pause/resume/stop) is persisted in
//! `marketing_campaigns` columns so a restart resumes from the last sent
//! offset (`run_offset`). Every send attempt is recorded in
//! `marketing_campaign_events` for the realtime monitor. Global pause/stop
//! is kept in memory only (it never needs to survive a restart).

use crate::campaign::send::{send_one, SendContext};
use crate::compliance::suppression::hydrate_suppressions;
use crate::compliance::MarketingChannel;
use crate::schema::{
    xrm_contacts, marketing_campaign_events, marketing_campaigns, marketing_contacts,
    marketing_recipients, marketing_templates,
};
use crate::segment::SUPPRESSED_STATUSES;
use crate::state::AppState;
use chrono::Utc;
use diesel::prelude::*;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use uuid::Uuid;

/// Default inter-send delay (seconds) used to throttle campaign sends.
const DEFAULT_EMAIL_INTERVAL_SECS: u64 = 43;

fn stays_open_after_drain(
    ends_at: Option<chrono::DateTime<Utc>>,
    now: chrono::DateTime<Utc>,
) -> bool {
    ends_at.map(|end| end > now).unwrap_or(true)
}

pub struct CampaignWorker {
    state: Arc<AppState>,
    global_pause: Arc<AtomicBool>,
    global_stop: Arc<AtomicBool>,
}

impl CampaignWorker {
    pub fn new(state: Arc<AppState>) -> Self {
        Self {
            state,
            global_pause: Arc::new(AtomicBool::new(false)),
            global_stop: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn set_global_pause(&self, paused: bool) {
        self.global_pause.store(paused, Ordering::SeqCst);
        log::info!("Campaign worker global pause set to {paused}");
    }

    pub fn is_global_paused(&self) -> bool {
        self.global_pause.load(Ordering::SeqCst)
    }

    pub fn set_global_stop(&self, stopped: bool) {
        self.global_stop.store(stopped, Ordering::SeqCst);
        log::info!("Campaign worker global stop set to {stopped}");
    }

    pub fn is_global_stopped(&self) -> bool {
        self.global_stop.load(Ordering::SeqCst)
    }

    /// Spawns the durable background loop. The loop runs forever; a global
    /// stop transitions every active campaign to `stopped` and idles.
    pub fn start(self: Arc<Self>) {
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(Duration::from_secs(5));
            ticker.tick().await;
            loop {
                ticker.tick().await;
                if let Err(e) = self.run_pass().await {
                    log::error!("Campaign worker pass failed: {e}");
                }
            }
        });
        log::info!("Campaign worker started");
    }

    async fn run_pass(&self) -> Result<(), String> {
        /// Selected `marketing_campaigns` columns of a campaign due for a pass.
        type ActiveCampaignRow = (
            Uuid,
            String,
            Option<chrono::DateTime<Utc>>,
            Option<i32>,
            Option<bool>,
            Option<bool>,
            Option<String>,
            Option<chrono::DateTime<Utc>>,
        );

        let mut conn = self
            .state
            .conn
            .get()
            .map_err(|e| format!("DB pool error: {e}"))?;

        // #2536 — reload the durable do-not-contact list before any send in
        // this pass. A restart must not resurrect a suppressed recipient.
        if let Err(error) = hydrate_suppressions(&mut conn) {
            log::error!("campaign worker could not hydrate suppressions: {error}");
        }

        let active: Vec<ActiveCampaignRow> = marketing_campaigns::table
                .filter(
                    marketing_campaigns::status
                        .eq(Some("scheduled".to_string()))
                        .or(marketing_campaigns::status.eq(Some("running".to_string()))),
                )
                .select((
                    marketing_campaigns::id,
                    marketing_campaigns::campaign_type,
                    marketing_campaigns::starts_at,
                    marketing_campaigns::run_offset,
                    marketing_campaigns::pause_requested,
                    marketing_campaigns::stop_requested,
                    marketing_campaigns::status,
                    marketing_campaigns::ends_at,
                ))
                .load(&mut conn)
                .map_err(|e| format!("Query error: {e}"))?;

        drop(conn);

        for (id, campaign_type, starts_at, offset, paused, stop, current_status, ends_at) in active {
            if self.is_global_stopped() || stop.unwrap_or(false) {
                self.set_campaign_status(id, "stopped").await?;
                self.log_event(id, &campaign_type, "stop", None, Some("stopped"), None)
                    .await?;
                continue;
            }

            if self.is_global_paused() || paused.unwrap_or(false) {
                continue;
            }

            if let Some(start) = starts_at {
                if start > Utc::now() {
                    continue;
                }
            }

            self.set_campaign_status(id, "running").await?;
            self.log_event(id, &campaign_type, "send", None, Some("running"), None)
                .await?;

            let result = self.send_remaining(id, &campaign_type, offset.unwrap_or(0)).await;
            match result {
                Ok(true) => {
                    // #4640 — an open-ended campaign (no ends_at or future
                    // ends_at) stays active after the current queue drains so
                    // newly appended recipients are picked up on later passes.
                    let open_ended = stays_open_after_drain(ends_at, Utc::now());
                    if open_ended {
                        if current_status.as_deref() != Some("running") {
                            self.set_campaign_status(id, "running").await?;
                            self.log_event(id, &campaign_type, "send", None, Some("running"), None)
                                .await?;
                        }
                    } else {
                        self.set_campaign_status(id, "completed").await?;
                        self.log_event(id, &campaign_type, "send", None, Some("completed"), None)
                            .await?;
                    }
                }
                Ok(false) => {
                    // #3614 — the pinned content no longer matches the approved
                    // fingerprint. `send_remaining` already persisted the
                    // `needs_review` state and the audit event.
                }
                Err(e) => {
                    log::error!("Campaign {id} sending failed: {e}");
                }
            }
        }
        Ok(())
    }

    async fn send_remaining(
        &self,
        campaign_id: Uuid,
        campaign_type: &str,
        start_offset: i32,
    ) -> Result<bool, String> {
        let mut conn = self
            .state
            .conn
            .get()
            .map_err(|e| format!("DB pool error: {e}"))?;

        let campaign: Option<(
            Option<serde_json::Value>,
            Option<bigdecimal::BigDecimal>,
            Uuid,
        )> = marketing_campaigns::table
            .filter(marketing_campaigns::id.eq(campaign_id))
            .select((
                marketing_campaigns::metrics,
                marketing_campaigns::budget,
                marketing_campaigns::branch_id,
            ))
            .first(&mut conn)
            .optional()
            .map_err(|e| format!("Query error: {e}"))?;

        // #3614 — a scheduled campaign that references a template sends the
        // template's current content, not a stale copy. That is exactly why the
        // template editor previews and confirms the impact list before saving.
        let campaign_branch_id = campaign
            .as_ref()
            .map(|(_, _, branch_id)| *branch_id)
            .unwrap_or_else(|| self.state.get_scope().1);
        let template_id = campaign
            .as_ref()
            .and_then(|(metrics, _, _)| metrics.as_ref())
            .and_then(|metrics| metrics.get("template_id"))
            .and_then(serde_json::Value::as_str)
            .and_then(|raw| Uuid::parse_str(raw).ok());
        let template_content: Option<(Option<String>, Option<String>)> = match template_id {
            Some(template_id) => marketing_templates::table
                .filter(marketing_templates::id.eq(template_id))
                .filter(marketing_templates::branch_id.eq(campaign_branch_id))
                .select((marketing_templates::subject, marketing_templates::body))
                .first(&mut conn)
                .optional()
                .map_err(|e| format!("Template query error: {e}"))?,
            None => None,
        };

        // #2536 — load the persisted status, attempt counter and the consent
        // record behind `contact_id` so every send can be gated without a
        // separate query per recipient.
        // #4640 — process pending rows only, in stable (created_at, id) order.
        // Appending recipients mid-run no longer shifts a positional offset or
        // re-sends rows that are already terminal.
        type RecipientRow = (
            Uuid,
            Option<String>,
            Option<String>,
            Option<Uuid>,
            Option<String>,
            Option<serde_json::Value>,
        );
        let recipients: Vec<RecipientRow> = marketing_recipients::table
            .filter(marketing_recipients::campaign_id.eq(campaign_id))
            .filter(
                marketing_recipients::status
                    .eq("queued")
                    .or(marketing_recipients::status.is_null()),
            )
            .select((
                marketing_recipients::id,
                marketing_recipients::email,
                marketing_recipients::name,
                marketing_recipients::contact_id,
                marketing_recipients::status,
                marketing_recipients::response,
            ))
            .order((
                marketing_recipients::created_at.asc(),
                marketing_recipients::id.asc(),
            ))
            .load::<RecipientRow>(&mut conn)
            .map_err(|e| format!("Query error: {e}"))?;

        let contact_ids: Vec<Uuid> = recipients.iter().filter_map(|row| row.3).collect();
        let consent_rows: Vec<(Uuid, Option<bool>, Option<serde_json::Value>)> =
            marketing_contacts::table
                .filter(marketing_contacts::id.eq_any(&contact_ids))
                .select((
                    marketing_contacts::id,
                    marketing_contacts::subscribed,
                    marketing_contacts::metadata,
                ))
                .load(&mut conn)
                .map_err(|e| format!("Consent query error: {e}"))?;
        // `marketing_recipients.contact_id` may point at either a
        // `marketing_contacts` row (new publish flow) or a legacy
        // `xrm_contacts` row, so both consent sources are merged.
        let xrm_rows: Vec<(Uuid, String, Option<serde_json::Value>)> = xrm_contacts::table
            .filter(xrm_contacts::id.eq_any(&contact_ids))
            .select((
                xrm_contacts::id,
                xrm_contacts::status,
                xrm_contacts::custom_fields,
            ))
            .load(&mut conn)
            .map_err(|e| format!("XRM consent query error: {e}"))?;
        let mut consent_by_contact: HashMap<Uuid, (Option<bool>, Option<serde_json::Value>)> =
            xrm_rows
                .into_iter()
                .map(|(id, status, custom_fields)| {
                    let opted_out = SUPPRESSED_STATUSES.contains(&status.as_str());
                    (
                        id,
                        (if opted_out { Some(false) } else { None }, custom_fields),
                    )
                })
                .collect();
        for (id, subscribed, metadata) in consent_rows {
            let entry = consent_by_contact.entry(id).or_insert((None, None));
            if subscribed.is_some() {
                entry.0 = subscribed;
            }
            if metadata.is_some() || entry.1.is_none() {
                entry.1 = metadata;
            }
        }

        let default_metrics = serde_json::json!({});
        let metrics = campaign
            .as_ref()
            .map(|(m, _, _)| m.as_ref().unwrap_or(&default_metrics))
            .unwrap_or(&default_metrics);

        // #3614 — the pin is only safe while it is still the content the
        // reviewer approved. A template edit (or any path that rewrites the
        // snapshot without a new decision) leaves the old approval in place, so
        // compare the pinned fingerprint with the approved one before the first
        // send. A mismatch never sends: the campaign goes back to review with
        // the reason on the approval record and in the event log.
        let pinned_version = crate::template_impact::content_version(
            metrics.get("subject").and_then(|value| value.as_str()),
            metrics.get("body").and_then(|value| value.as_str()),
        );
        let review_reason = crate::campaign_content_gate::pinned_review_reason(
            Some(metrics),
            pinned_version.as_deref(),
        );

        drop(conn);

        if let Some(reason) = review_reason {
            self.mark_needs_review(campaign_id, campaign_type, metrics, &reason)
                .await?;
            return Ok(false);
        }

        let stored_subject = metrics
            .get("subject")
            .and_then(|s| s.as_str())
            .unwrap_or("Newsletter")
            .to_string();
        let stored_body = metrics
            .get("body")
            .and_then(|b| b.as_str())
            .unwrap_or("Newsletter")
            .to_string();
        // #3614 — a scheduled message sends the content snapshot the campaign
        // was scheduled with (`metrics.subject`/`metrics.body`). That snapshot
        // is the pin, so an unconfirmed template edit can never change it. The
        // live template is only the fallback for a campaign that references a
        // template but never stored a snapshot. An explicit confirmation
        // re-pins the snapshot through `repin_affected`.
        let (subject, raw_body) = match template_content {
            Some((template_subject, template_body)) => (
                metrics
                    .get("subject")
                    .and_then(|value| value.as_str())
                    .map(str::to_string)
                    .or(template_subject)
                    .unwrap_or(stored_subject),
                metrics
                    .get("body")
                    .and_then(|value| value.as_str())
                    .map(str::to_string)
                    .or(template_body)
                    .unwrap_or(stored_body),
            ),
            None => (stored_subject, stored_body),
        };

        let total = recipients.len() as i32;
        let mut sent = 0;
        let mut failed = 0;
        let mut skipped = 0;
        let mut processed = 0i32;

        let (_, _, bot_id) = self.state.get_scope();
        let channel = MarketingChannel::parse(campaign_type).unwrap_or(MarketingChannel::Email);

        let _ = start_offset;
        for (
            recipient_id,
            recipient_email,
            recipient_name,
            contact_id,
            recipient_status,
            response,
        ) in recipients.iter()
        {
            if self.is_global_stopped() || self.is_global_paused() {
                break;
            }

            let (subscribed, metadata) = contact_id
                .as_ref()
                .and_then(|id| consent_by_contact.get(id))
                .map(|(subscribed, metadata)| (*subscribed, metadata.as_ref()))
                .unwrap_or((None, None));
            let email = recipient_email.as_deref().unwrap_or("");
            let context = SendContext {
                branch_id: campaign_branch_id,
                bot_id,
                campaign_id,
                channel,
                subject: &subject,
                body: raw_body.as_str(),
                recipient_id: *recipient_id,
                address: email,
                name: recipient_name.as_deref().unwrap_or(""),
                recipient_status: recipient_status.as_deref(),
                subscribed,
                metadata,
                response: response.as_ref(),
            };
            let outcome = send_one(&self.state, &context).await?;

            let terminal_status = if let Some(decision) = outcome.skipped {
                skipped += 1;
                self.log_event(
                    campaign_id,
                    campaign_type,
                    "skip",
                    Some(email),
                    Some(decision.status()),
                    None,
                )
                .await?;
                decision.status().to_string()
            } else if outcome.delivered {
                sent += 1;
                self.log_event(
                    campaign_id,
                    campaign_type,
                    "send",
                    Some(email),
                    Some("sent"),
                    None,
                )
                .await?;
                "sent".to_string()
            } else {
                failed += 1;
                self.log_event(
                    campaign_id,
                    campaign_type,
                    "fail",
                    Some(email),
                    Some(outcome.status),
                    outcome.error.clone(),
                )
                .await?;
                outcome.status.to_string()
            };
            self.mark_recipient_status(campaign_id, *recipient_id, &terminal_status)
                .await?;

            // Keep the legacy counter as a processed count for monitors, but
            // never use it to skip appended rows.
            processed += 1;
            self.update_run_offset(campaign_id, processed).await?;

            let interval = self.email_interval();
            tokio::time::sleep(Duration::from_secs(interval)).await;
        }

        log::info!(
            "Campaign {campaign_id} worker sent {sent} ok, {failed} failed, {skipped} skipped, {total} total"
        );
        Ok(true)
    }

    fn email_interval(&self) -> u64 {
        DEFAULT_EMAIL_INTERVAL_SECS
    }

    async fn mark_recipient_status(
        &self,
        campaign_id: Uuid,
        recipient_id: Uuid,
        status: &str,
    ) -> Result<(), String> {
        let mut conn = self
            .state
            .conn
            .get()
            .map_err(|e| format!("DB pool error: {e}"))?;
        diesel::update(
            marketing_recipients::table
                .filter(marketing_recipients::id.eq(recipient_id))
                .filter(marketing_recipients::campaign_id.eq(campaign_id)),
        )
        .set(marketing_recipients::status.eq(Some(status.to_string())))
        .execute(&mut conn)
        .map_err(|e| format!("Recipient status update error: {e}"))?;
        Ok(())
    }

    async fn update_run_offset(&self, campaign_id: Uuid, offset: i32) -> Result<(), String> {
        let mut conn = self
            .state
            .conn
            .get()
            .map_err(|e| format!("DB pool error: {e}"))?;
        diesel::update(marketing_campaigns::table.filter(marketing_campaigns::id.eq(campaign_id)))
            .set(marketing_campaigns::run_offset.eq(Some(offset)))
            .execute(&mut conn)
            .map_err(|e| format!("Update error: {e}"))?;
        Ok(())
    }

    async fn set_campaign_status(&self, campaign_id: Uuid, status: &str) -> Result<(), String> {
        let mut conn = self
            .state
            .conn
            .get()
            .map_err(|e| format!("DB pool error: {e}"))?;
        let now = Utc::now();
        diesel::update(marketing_campaigns::table.filter(marketing_campaigns::id.eq(campaign_id)))
            .set((
                marketing_campaigns::status.eq(Some(status.to_string())),
                marketing_campaigns::started_at.eq(if status == "running" {
                    Some(now)
                } else {
                    None
                }),
                marketing_campaigns::completed_at.eq(if status == "completed" || status == "stopped" {
                    Some(now)
                } else {
                    None
                }),
            ))
            .execute(&mut conn)
            .map_err(|e| format!("Update error: {e}"))?;
        Ok(())
    }

    /// #3614 — stops a campaign whose pinned content no longer matches the
    /// approved fingerprint. The approval goes back to `pending` with the
    /// reason preserved, and the event log records the same reason so the
    /// decision is auditable instead of a silent skip.
    async fn mark_needs_review(
        &self,
        campaign_id: Uuid,
        channel: &str,
        metrics: &serde_json::Value,
        reason: &str,
    ) -> Result<(), String> {
        let mut conn = self
            .state
            .conn
            .get()
            .map_err(|e| format!("DB pool error: {e}"))?;
        let now = Utc::now();
        let reviewed = crate::campaign_content_gate::review_pending_metrics(
            Some(metrics),
            reason,
            &now.to_rfc3339(),
        );
        diesel::update(marketing_campaigns::table.filter(marketing_campaigns::id.eq(campaign_id)))
            .set((
                marketing_campaigns::status.eq(Some("needs_review".to_string())),
                marketing_campaigns::metrics.eq(Some(reviewed)),
                marketing_campaigns::started_at.eq(None::<chrono::DateTime<Utc>>),
                marketing_campaigns::updated_at.eq(Some(now)),
            ))
            .execute(&mut conn)
            .map_err(|e| format!("Update error: {e}"))?;
        drop(conn);
        self.log_event(
            campaign_id,
            channel,
            "review",
            None,
            Some("needs_review"),
            Some(reason.to_string()),
        )
        .await?;
        log::warn!("Campaign {campaign_id} needs review before sending: {reason}");
        Ok(())
    }

    pub async fn log_event(
        &self,
        campaign_id: Uuid,
        channel: &str,
        event_type: &str,
        recipient_email: Option<&str>,
        status: Option<&str>,
        error_message: Option<String>,
    ) -> Result<(), String> {
        let mut conn = self
            .state
            .conn
            .get()
            .map_err(|e| format!("DB pool error: {e}"))?;
        diesel::insert_into(marketing_campaign_events::table)
            .values((
                marketing_campaign_events::campaign_id.eq(campaign_id),
                marketing_campaign_events::channel.eq(Some(channel.to_string())),
                marketing_campaign_events::event_type.eq(event_type.to_string()),
                marketing_campaign_events::recipient_email.eq(recipient_email.map(str::to_string)),
                marketing_campaign_events::status.eq(status.map(str::to_string)),
                marketing_campaign_events::error_message.eq(error_message),
            ))
            .execute(&mut conn)
            .map_err(|e| format!("Insert error: {e}"))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::stays_open_after_drain;
    use chrono::{Duration, Utc};

    #[test]
    fn a_campaign_without_end_date_stays_active_after_queue_drain() {
        assert!(stays_open_after_drain(None, Utc::now()));
    }

    #[test]
    fn a_future_end_date_stays_active_but_an_expired_one_completes() {
        let now = Utc::now();
        assert!(stays_open_after_drain(Some(now + Duration::hours(1)), now));
        assert!(!stays_open_after_drain(Some(now - Duration::seconds(1)), now));
    }
}
