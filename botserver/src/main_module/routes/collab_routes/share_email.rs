//! #3370 — the email half of a share notification.
//!
//! Compiled only when the build carries a notification transport
//! (`mail`/`digest`). Recipient and sender come from the existing helpers:
//! `notification_recipient` picks the mailbox the user configured, and
//! `NotificationSender` is the platform mailbox from Vault. No credential is
//! read, stored or returned here.

use super::*;

/// Prepared email for the recipient. Availability is decided before the send
/// so the caller can report `disabled`, `not-configured` or `no-address`
/// separately from a real transport failure.
pub(crate) struct ShareEmail {
    pub(crate) sender: super::notification_email::NotificationSender,
    pub(crate) to: String,
    pub(crate) subject: String,
    pub(crate) body: String,
}

/// Compose the notification email. Returns the status token to report and,
/// when every input is present, the message to send.
pub(crate) fn plan_share_email(
    conn: &mut PgConnection,
    recipient: &ShareRecipient,
    notice: &ShareNotice<'_>,
) -> (&'static str, Option<ShareEmail>) {
    match email_shares_enabled(conn, recipient.user_id) {
        Ok(true) => {}
        Ok(false) => return ("disabled", None),
        Err(error) => {
            warn!("share notification: email preference lookup failed: {error}");
            return ("failed", None);
        }
    }
    let Some(to) =
        super::notification_email::notification_recipient(conn, &recipient.user_id.to_string())
    else {
        return ("no-address", None);
    };
    let Some(sender) = super::notification_email::NotificationSender::configured() else {
        warn!("share notification: no platform notification sender configured");
        return ("not-configured", None);
    };
    let locale = botcore::i18n::locale_for_user(conn, recipient.user_id);
    let subject = botlib::i18n::translate(
        &locale,
        "email-share-invite-subject",
        &[("sender", notice.actor_name)],
    );
    let role_label = localized_role(&locale, notice.role);
    let mut body = botlib::i18n::translate(
        &locale,
        "email-share-invite-body",
        &[
            ("sender", notice.actor_name),
            ("role", role_label.as_str()),
        ],
    );
    if let Some(url) = share_url(notice.resource_type, notice.resource_id) {
        let open = botlib::i18n::translate(&locale, "email-share-invite-open", &[]);
        body.push_str(&format!("\n\n{open}: {url}"));
    }
    (
        "pending",
        Some(ShareEmail {
            sender,
            to,
            subject,
            body,
        }),
    )
}

/// Authenticated suite deep link for the shared item. A bare public link is
/// never minted here: the recipient signs in and the grant decides access.
fn share_url(resource_type: &str, resource_id: &str) -> Option<String> {
    let base = botcore::product::get_public_base_url()?;
    let (app, _) = resource_deep_target(resource_type);
    let key = resource_query_param(resource_type);
    Some(format!("{base}/{app}?{key}={resource_id}"))
}

/// Send the prepared email and persist the delivery state. Runs on the
/// blocking pool (lettre is synchronous) with the pool clone, so the request
/// connection is released before the network call.
pub(crate) async fn deliver_share_email(
    pool: botcore::shared::utils::DbPool,
    email: ShareEmail,
    user_id: uuid::Uuid,
    resource_type: String,
    resource_id: String,
) -> bool {
    let joined = tokio::task::spawn_blocking(move || {
        let sent = email.sender.send(&email.to, &email.subject, &email.body);
        if let Err(error) = &sent {
            warn!("share notification email failed: {error}");
        }
        match pool.get() {
            Ok(mut conn) => {
                let update = if sent.is_ok() {
                    diesel::sql_query(
                        "UPDATE user_notifications SET emailed_at = NOW(), email_error = NULL \
                         WHERE user_id = $1 AND kind = $2 AND resource_type = $3 AND resource_id = $4",
                    )
                    .bind::<SqlUuid, _>(user_id)
                    .bind::<Text, _>(SHARE_KIND)
                    .bind::<Text, _>(&resource_type)
                    .bind::<Text, _>(&resource_id)
                    .execute(&mut conn)
                } else {
                    diesel::sql_query(
                        "UPDATE user_notifications SET email_error = $5 \
                         WHERE user_id = $1 AND kind = $2 AND resource_type = $3 AND resource_id = $4",
                    )
                    .bind::<SqlUuid, _>(user_id)
                    .bind::<Text, _>(SHARE_KIND)
                    .bind::<Text, _>(&resource_type)
                    .bind::<Text, _>(&resource_id)
                    .bind::<Text, _>("smtp-send-failed")
                    .execute(&mut conn)
                };
                if let Err(error) = update {
                    warn!("share notification: email state update failed: {error}");
                }
            }
            Err(error) => warn!("share notification: db pool unavailable for email state: {error}"),
        }
        sent.is_ok()
    })
    .await;
    match joined {
        Ok(sent) => sent,
        Err(error) => {
            warn!("share notification: email task failed: {error}");
            false
        }
    }
}

/// Deliver the prepared email (when there is one) and return the status token
/// the caller must report. `fallback` is the plan's own verdict (`disabled`,
/// `no-address`, `not-configured`), which is preserved when no send happened.
pub(crate) async fn finish_share_email(
    pool: botcore::shared::utils::DbPool,
    pending: Option<PendingEmail>,
    user_id: uuid::Uuid,
    resource_type: String,
    resource_id: String,
    fallback: &'static str,
) -> &'static str {
    match pending {
        Some(email) => {
            if deliver_share_email(pool, email, user_id, resource_type, resource_id).await {
                "sent"
            } else {
                "failed"
            }
        }
        None => fallback,
    }
}
