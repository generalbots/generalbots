//! The records written after an outbound message leaves the composer
//! (#3075 D1, #3083).
//!
//! Split out of `send_email.rs` to keep the handler inside the 450-line limit.
//! None of it can fail the send: the message is already on the wire, or safely
//! in the outbound spool (#3298), so each task only logs its own failure.

use super::*;
use lettre::message::Mailbox;

/// What the send path produced, for the records written afterwards.
pub(super) struct SentSummary<'a> {
    /// `user_email_accounts.id` the message was composed from.
    pub account_id: Uuid,
    /// Tracking id of this send (the pixel URL and the XRM id carry it).
    pub tracking_id: Uuid,
    /// The mailbox the message was signed by.
    pub from_email: &'a str,
    /// Subject as it went out (already prefixed by the reply headers).
    pub subject: &'a str,
    /// `Message-ID` the recipient deduplicates on.
    pub message_id: &'a str,
    /// `In-Reply-To` when the message answers a thread.
    pub in_reply_to: Option<&'a str>,
    /// Body without the tracking pixel, as the Sent view shows it.
    pub body: &'a str,
    /// The exact bytes that were handed (or spooled) for delivery.
    pub raw: &'a [u8],
    /// Whether the read receipt pixel was injected.
    pub pixel_enabled: bool,
    /// Parsed recipients, in the order the composer listed them.
    pub to: &'a [Mailbox],
    /// Parsed copies, deduplicated against `to`.
    pub cc: &'a [Mailbox],
}

/// Write the tracking record, the XRM timeline entry and the local Sent copy.
pub(super) async fn record(
    state: &Arc<AppState>,
    headers: &axum::http::HeaderMap,
    request: &SendEmailRequest,
    sent: &SentSummary<'_>,
) {
    if sent.pixel_enabled {
        let pool = state.pool.clone();
        let to_email = request.to.clone();
        let subject = sent.subject.to_string();
        let cc = request.cc.clone();
        let from_email = sent.from_email.to_string();
        let tracking_id = sent.tracking_id;
        let account_id = sent.account_id;
        let public_origin = tracking::configured_origin(state);
        let notify_opens = request.notify_opens;

        if let Err(error) = tokio::task::spawn_blocking(move || {
            tracking::save_email_tracking_record(
                pool,
                EmailTrackingParams {
                    tracking_id,
                    account_id,
                    bot_id: Uuid::nil(),
                    from_email: &from_email,
                    to_email: &to_email,
                    cc: cc.as_deref(),
                    subject: &subject,
                    notify_opens,
                    public_origin: public_origin.as_deref(),
                },
            )
        })
        .await
        {
            log::warn!("Email tracking record task failed for {tracking_id}: {error}");
        }
    }

    // #3083 — record the outbound send on the XRM timeline (best-effort).
    // #3486 — Bcc stays out of the timeline: the sender's hidden recipients are
    // not part of the thread's shared context.
    {
        let pool = state.pool.clone();
        let headers = headers.clone();
        let recipients =
            crate::xrm_activity::recipient_addresses(&request.to, request.cc.as_deref(), None);
        let subject = sent.subject.to_string();
        let from_email = sent.from_email.to_string();
        let xrm_message_id = sent.tracking_id.to_string();
        if let Err(error) = tokio::task::spawn_blocking(move || {
            crate::xrm_activity::record_outbound(
                &pool,
                &headers,
                &crate::xrm_activity::OutboundEmail {
                    from_email: &from_email,
                    recipients: &recipients,
                    subject: &subject,
                    message_id: &xrm_message_id,
                },
            );
        })
        .await
        {
            log::warn!(
                "XRM activity task failed for message {}: {error}",
                sent.tracking_id
            );
        }
    }

    // #3075 D1 — SMTP delivery does not put the message in the sender's Sent
    // mailbox. Store the copy in the local Sent folder (the store the Sent view
    // reads) and mirror it into the IMAP Sent Items mailbox.
    {
        let pool = state.pool.clone();
        let forward_to = sent
            .to
            .iter()
            .map(|mailbox| mailbox.email.to_string())
            .collect::<Vec<_>>()
            .join(", ");
        let forward_cc = if sent.cc.is_empty() {
            None
        } else {
            Some(
                sent.cc
                    .iter()
                    .map(|mailbox| mailbox.email.to_string())
                    .collect::<Vec<_>>()
                    .join(", "),
            )
        };
        let copy = crate::sent_store::OutgoingCopy {
            account_id: sent.account_id,
            from_email: sent.from_email.to_string(),
            to: forward_to,
            cc: forward_cc,
            subject: sent.subject.to_string(),
            body: sent.body.to_string(),
            is_html: request.is_html,
            has_attachments: !request.attachments.is_empty(),
            message_id: sent.message_id.to_string(),
            in_reply_to: sent.in_reply_to.map(str::to_string),
        };
        let raw_message = sent.raw.to_vec();
        let message_id = sent.message_id.to_string();
        if let Err(error) = tokio::task::spawn_blocking(move || {
            crate::sent_store::record_sent(&pool, &copy, &raw_message);
        })
        .await
        {
            log::warn!("Sent copy task failed for {message_id}: {error}");
        }
    }
}
