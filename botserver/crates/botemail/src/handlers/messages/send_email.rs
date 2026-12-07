//! Outbound send from the Mail composer (`POST /api/email/send`) (#3075/#3083).
//!
//! Split out of `decrypt_password.rs` to keep both files inside the 450-line
//! limit. The handler still reads the account's SMTP row (`smtp_server`,
//! `smtp_port`, `username`, `password_encrypted`) and reports a configuration
//! gap by field name instead of the old generic connection message.

use super::reply_headers::{reply_headers, resolve_thread};
use super::*;
use lettre::message::header::ContentType;
use lettre::message::{Attachment, Mailbox, MultiPart, SinglePart};

/// Domain used to mint the `Message-ID` of an outbound message (#3075).
fn mail_domain(from_email: &str) -> String {
    from_email
        .rsplit_once('@')
        .map(|(_, domain)| domain.trim().to_string())
        .filter(|domain| !domain.is_empty())
        .unwrap_or_else(|| "generalbots.local".to_string())
}

// SMTP submission is occasionally transient (the mail server restarts or
// rate-limits a burst). Retrying a bounded number of times keeps a single
// hiccup from becoming an HTTP 500 the user has to notice and retype.
// NOTE: not gated on `mail` — `send_email` itself is always compiled and
// calls this helper, so gating it broke the default-feature build.
//
// #3163 — the outcome is a classified failure, not a string: a `5xx` refusal is
// final (retrying it hammers a server that already said no) while a `4xx`, a
// refused connection or a timeout is what the spool waits out.
async fn deliver_with_retry(
    mailer: &SmtpTransport,
    email: &Message,
) -> Result<(), crate::delivery::DeliveryFailure> {
    use crate::delivery::DeliveryFailure;

    let mut last = DeliveryFailure::Transient("the SMTP relay did not answer".to_string());
    for attempt in 0..3 {
        match mailer.send(email) {
            Ok(_) => return Ok(()),
            Err(error) => {
                last = DeliveryFailure::classify_lettre(&error);
                log::warn!(
                    "SMTP attempt {} failed ({}): {}",
                    attempt + 1,
                    if last.is_permanent() {
                        "permanent"
                    } else {
                        "transient"
                    },
                    last.reason()
                );
                if last.is_permanent() {
                    return Err(last);
                }
                if attempt < 2 {
                    // Stalwart closes the submission socket when a burst trips
                    // its rate limit (10 senders/60 s); a sub-second retry just
                    // burns the next slot, so back off past the window instead.
                    let delay_ms = if attempt == 0 { 2_000 } else { 8_000 };
                    tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
                }
            }
        }
    }
    Err(last)
}

pub async fn send_email(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Json(request): Json<SendEmailRequest>,
) -> Result<Json<ApiResponse<()>>, EmailError> {
    let account_uuid = Uuid::parse_str(&request.account_id)
        .map_err(|_| EmailError("Invalid account ID".to_string()))?;

    // #3083 — the whole send path reports by setting name instead of the old
    // generic "Check your connection".
    let locale = botlib::i18n::locale_from_request(
        headers
            .get(botlib::i18n::LOCALE_HEADER)
            .and_then(|value| value.to_str().ok()),
        headers
            .get("accept-language")
            .and_then(|value| value.to_str().ok()),
    );

    // #3206 — send only from a mailbox the caller owns; the account id used to
    // be trusted on its own.
    let user_id = extract_user_from_session(&headers)
        .map_err(|_| EmailError("Authentication required".to_string()))?;

    let pool = state.pool.clone();
    let account_info = tokio::task::spawn_blocking(move || {
        let mut db_conn = pool.get().map_err(|e| format!("DB connection error: {e}"))?;

        let result: SmtpCredentialsRow = diesel::sql_query(
            "SELECT email, display_name, smtp_port, smtp_server, username, password_encrypted, auth_mode
             FROM user_email_accounts
             WHERE id = $1 AND user_id = $2 AND is_active = true"
        )
            .bind::<diesel::sql_types::Uuid, _>(account_uuid)
            .bind::<diesel::sql_types::Uuid, _>(user_id)
            .get_result(&mut db_conn)
            .map_err(|e| format!("Account not found: {e}"))?;

        Ok::<_, String>(result)
    })
    .await
    .map_err(|e| EmailError(format!("Task join error: {e}")))?
    .map_err(|error| {
        log::warn!("Mail send: account {account_uuid} could not be loaded: {error}");
        super::smtp_settings::not_configured(&locale, &["email", "smtp_server", "smtp_port", "username", "password"])
    })?;

    let (from_email, display_name, smtp_port, smtp_server, username, encrypted_password, auth_mode) = (
        account_info.email,
        account_info.display_name,
        account_info.smtp_port,
        account_info.smtp_server,
        account_info.username,
        account_info.password_encrypted,
        account_info.auth_mode,
    );

    // #3083 — diagnose a half-filled account BEFORE attempting anything, so the
    // composer can name the settings instead of "Check your connection".
    let missing = super::smtp_settings::missing_account_fields(
        &smtp_server,
        smtp_port,
        &username,
        auth_mode == "oauth2" || !encrypted_password.trim().is_empty(),
    );
    if !missing.is_empty() {
        log::warn!(
            "Mail send refused for account {account_uuid}: missing {}",
            missing.join(", ")
        );
        return Err(super::smtp_settings::not_configured(&locale, &missing));
    }

    // Password accounts authenticate with the stored password. OAuth2 accounts
    // (Microsoft 365, Outlook.com, Gmail) carry a bearer token, and the
    // mechanism must be declared explicitly or the server rejects the AUTH.
    let (credentials, oauth_mechanism) = if auth_mode == "oauth2" {
        let credentials_pool = state.pool.clone();
        let token = tokio::task::spawn_blocking(move || {
            let mut db_conn = credentials_pool
                .get()
                .map_err(|e| format!("DB connection error: {e}"))?;
            crate::oauth::resolve_credentials(&mut db_conn, account_uuid).map(|c| c.secret)
        })
        .await
        .map_err(|e| EmailError(format!("Task join error: {e}")))?
        .map_err(|error| {
            // A missing/expired token is a reconnect, not a delivery failure;
            // the provider detail stays in the log.
            log::warn!("Mail send: OAuth2 token unavailable for account {account_uuid}: {error}");
            super::smtp_settings::oauth_not_connected(&locale)
        })?;
        (
            Credentials::new(username.clone(), token),
            Some(Mechanism::Xoauth2),
        )
    } else {
        let password = decrypt_password(&encrypted_password).map_err(|error| {
            // The stored password cannot be decoded: a password-setting problem,
            // never echoed back.
            log::warn!(
                "Mail send: stored password for account {account_uuid} is unreadable: {error}"
            );
            super::smtp_settings::not_configured(&locale, &["password"])
        })?;
        (Credentials::new(username.clone(), password), None)
    };

    let from_addr = if display_name.is_empty() {
        from_email.clone()
    } else {
        format!("{display_name} <{from_email}>")
    };

    // #3075 D2 — the compose form and "Reply all" hand over a comma-separated
    // list that may carry display names. Parsing the whole value as one
    // `Mailbox` answered 500 `Invalid to address`; each entry is parsed alone.
    let to = crate::address_list::parse_address_list(&request.to, "to")?;
    if to.is_empty() {
        return Err(EmailError("At least one recipient is required".to_string()));
    }
    let mut seen: Vec<String> = to.iter().map(|mailbox| mailbox.email.to_string()).collect();
    let cc = match request
        .cc
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(value) => crate::address_list::parse_address_list(value, "cc")?
            .into_iter()
            .filter(|mailbox| {
                let email = mailbox.email.to_string();
                if seen.iter().any(|known| known.eq_ignore_ascii_case(&email)) {
                    return false;
                }
                seen.push(email);
                true
            })
            .collect(),
        None => Vec::new(),
    };
    let bcc = match request
        .bcc
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(value) => crate::address_list::parse_address_list(value, "bcc")?
            .into_iter()
            .filter(|mailbox| {
                let email = mailbox.email.to_string();
                if seen.iter().any(|known| known.eq_ignore_ascii_case(&email)) {
                    return false;
                }
                seen.push(email);
                true
            })
            .collect(),
        None => Vec::new(),
    };

    let tracking_id = Uuid::new_v4();
    // #3206 — a reply must answer the original Message-ID and keep its
    // conversation. The composer sends `in_reply_to`; when it does not, the
    // original is looked up from the `Re:` subject within this account.
    let thread = resolve_thread(
        &state.pool,
        account_uuid,
        request.in_reply_to.clone(),
        &request.subject,
    )
    .await;
    let reply = reply_headers(
        &request.subject,
        thread.in_reply_to.as_deref(),
        request.references.as_deref(),
        thread.parent_in_reply_to.as_deref(),
    );
    let subject = reply.subject;
    // A stable Message-ID makes the local Sent copy and the IMAP append the
    // same message, and lets the recipient thread the reply (#3075 D1).
    let message_id = format!("<{tracking_id}@{}>", mail_domain(&from_email));
    let pixel_enabled = (state.secrets_provider)("email-read-pixel")
        .map(|v| v.to_lowercase() == "true")
        .unwrap_or(false);

    let final_body = if pixel_enabled && request.is_html {
        tracking::inject_tracking_pixel(&request.body, &tracking_id.to_string(), &state)
    } else {
        request.body.clone()
    };
    let stored_body = final_body.clone();

    let from_mailbox = from_addr
        .parse::<Mailbox>()
        .map_err(|e| EmailError(format!("Invalid from address: {e}")))?;
    let mut email_builder = Message::builder()
        .from(from_mailbox.clone())
        // #3206 — an answer goes to the signed-in user's own address, never to
        // the shared relay identity that may still sit in an older message.
        .reply_to(from_mailbox)
        .subject(subject.clone())
        .message_id(Some(message_id.clone()));

    for recipient in &to {
        email_builder = email_builder.to(recipient.clone());
    }
    for recipient in &cc {
        email_builder = email_builder.cc(recipient.clone());
    }
    for recipient in &bcc {
        email_builder = email_builder.bcc(recipient.clone());
    }
    // #3075/#3206 — reply headers keep the reply in the original conversation.
    if let Some(reply_to) = reply.in_reply_to.as_deref() {
        email_builder = email_builder.in_reply_to(reply_to.to_string());
    }
    if let Some(references) = reply.references.as_deref() {
        email_builder = email_builder.references(references.to_string());
    }

    let email = if request.attachments.is_empty() {
        email_builder
            .body(final_body)
            .map_err(|e| EmailError(format!("Failed to build email: {e}")))?
    } else {
        let body_part = if request.is_html {
            SinglePart::html(final_body.clone())
        } else {
            SinglePart::plain(final_body.clone())
        };
        let mut mixed = MultiPart::mixed().singlepart(body_part);
        for attachment in &request.attachments {
            let bytes = general_purpose::STANDARD
                .decode(attachment.content_base64.trim())
                .map_err(|e| {
                    EmailError(format!("Invalid attachment '{}': {e}", attachment.filename))
                })?;
            let mime = attachment
                .mime
                .as_deref()
                .unwrap_or("application/octet-stream");
            let content_type = ContentType::parse(mime).unwrap_or(ContentType::TEXT_PLAIN);
            mixed = mixed
                .singlepart(Attachment::new(attachment.filename.clone()).body(bytes, content_type));
        }
        email_builder
            .multipart(mixed)
            .map_err(|e| EmailError(format!("Failed to build email: {e}")))?
    };

    // SmtpTransport::relay is implicit TLS (SMTPS/465). Using it for a
    // submission port (587) makes rustls speak TLS to a plaintext socket and
    // fails with "corrupt message of type InvalidContentType". Select the
    // STARTTLS builder for submission ports, keeping implicit TLS on 465.
    let transport_builder = if smtp_port == 465 {
        SmtpTransport::relay(&smtp_server)
    } else {
        SmtpTransport::starttls_relay(&smtp_server)
    }
    .map_err(|error| {
        log::warn!("Mail send: SMTP transport for {smtp_server}:{smtp_port} rejected: {error}");
        super::smtp_settings::delivery_failed(&locale, &smtp_server, smtp_port, &error.to_string())
    })?;

    let mut transport = transport_builder
        .port(u16::try_from(smtp_port).unwrap_or(587))
        .credentials(credentials);
    if let Some(mechanism) = oauth_mechanism {
        transport = transport.authentication(vec![mechanism]);
    }
    let mailer = transport.build();

    // #3163 — a relay that is not reachable must not lose the message and must
    // not fail the turn. A transient failure stores the exact bytes in the
    // outbound spool and answers as accepted; a permanent refusal is reported by
    // setting name, as before.
    let mut queued_for_delivery = false;
    match deliver_with_retry(&mailer, &email).await {
        Ok(()) => {}
        Err(failure) if failure.is_permanent() => {
            let reason = failure.reason().to_string();
            log::warn!(
                "Mail send refused for account {account_uuid} via {smtp_server}:{smtp_port}: {reason}"
            );
            return Err(super::smtp_settings::delivery_failed(
                &locale,
                &smtp_server,
                smtp_port,
                &reason,
            ));
        }
        Err(failure) => {
            let reason = failure.reason().to_string();
            let envelope = crate::delivery::OutboundEnvelope {
                message_id: message_id.clone(),
                from: from_email.clone(),
                recipients: to
                    .iter()
                    .chain(cc.iter())
                    .chain(bcc.iter())
                    .map(|mailbox| mailbox.email.to_string())
                    .collect(),
            };
            let raw = email.formatted();
            let spool = crate::delivery::MailSpool::new(crate::delivery::spool_dir());
            let spooled = tokio::task::spawn_blocking(move || {
                spool.enqueue(&envelope, &raw, crate::delivery::now_epoch())
            })
            .await;
            match spooled {
                Ok(Ok(_)) => {
                    queued_for_delivery = true;
                    botlog::safe_info!(
                        "Mail {message_id} queued in the outbound spool because the relay is \
                         unavailable: {reason}"
                    );
                }
                Ok(Err(error)) => {
                    log::error!("Mail {message_id} could not be spooled: {error}");
                    return Err(super::smtp_settings::delivery_failed(
                        &locale,
                        &smtp_server,
                        smtp_port,
                        &reason,
                    ));
                }
                Err(error) => {
                    log::error!("Mail {message_id} spool task failed: {error}");
                    return Err(super::smtp_settings::delivery_failed(
                        &locale,
                        &smtp_server,
                        smtp_port,
                        &reason,
                    ));
                }
            }
        }
    }

    if pixel_enabled {
        let pool = state.pool.clone();
        let to_email = request.to.clone();
        let subject = subject.clone();
        let cc_clone = request.cc.clone();
        let bcc_clone = request.bcc.clone();
        let from_email_clone = from_email.clone();

        if let Err(e) = tokio::task::spawn_blocking(move || {
            tracking::save_email_tracking_record(
                pool,
                EmailTrackingParams {
                    tracking_id,
                    account_id: account_uuid,
                    bot_id: Uuid::nil(),
                    from_email: &from_email_clone,
                    to_email: &to_email,
                    cc: cc_clone.as_deref(),
                    bcc: bcc_clone.as_deref(),
                    subject: &subject,
                },
            )
        })
        .await
        {
            log::warn!("Email tracking record task failed for {tracking_id}: {e}");
        }
    }

    // #3083 — record the outbound send on the CRM timeline (best-effort).
    {
        let pool = state.pool.clone();
        let headers = headers.clone();
        let recipients = crate::crm_activity::recipient_addresses(
            &request.to,
            request.cc.as_deref(),
            request.bcc.as_deref(),
        );
        let subject = subject.clone();
        let from_email = from_email.clone();
        let crm_message_id = tracking_id.to_string();
        if let Err(error) = tokio::task::spawn_blocking(move || {
            crate::crm_activity::record_outbound(
                &pool,
                &headers,
                &crate::crm_activity::OutboundEmail {
                    from_email: &from_email,
                    recipients: &recipients,
                    subject: &subject,
                    message_id: &crm_message_id,
                },
            );
        })
        .await
        {
            log::warn!("CRM activity task failed for message {tracking_id}: {error}");
        }
    }

    // #3075 D1 — SMTP delivery does not put the message in the sender's Sent
    // mailbox. Store the copy in the local Sent folder (the store the Sent view
    // reads) and mirror it into the IMAP Sent Items mailbox.
    {
        let pool = state.pool.clone();
        let forward_to = to
            .iter()
            .map(|mailbox| mailbox.email.to_string())
            .collect::<Vec<_>>()
            .join(", ");
        let forward_cc = if cc.is_empty() {
            None
        } else {
            Some(
                cc.iter()
                    .map(|mailbox| mailbox.email.to_string())
                    .collect::<Vec<_>>()
                    .join(", "),
            )
        };
        let copy = crate::sent_store::OutgoingCopy {
            account_id: account_uuid,
            from_email: from_email.clone(),
            to: forward_to,
            cc: forward_cc,
            subject: subject.clone(),
            body: stored_body,
            is_html: request.is_html,
            has_attachments: !request.attachments.is_empty(),
            message_id: message_id.clone(),
            in_reply_to: reply.in_reply_to.clone(),
        };
        let raw_message = email.formatted();
        if let Err(error) = tokio::task::spawn_blocking(move || {
            crate::sent_store::record_sent(&pool, &copy, &raw_message);
        })
        .await
        {
            log::warn!("Sent copy task failed for {message_id}: {error}");
        }
    }

    botlog::safe_info!(
        "Email accepted from account {account_uuid} with tracking_id {tracking_id} (queued: \
         {queued_for_delivery})"
    );

    // #3163 — a spooled message is accepted, not failed: the composer keeps it
    // and the user is told it will go out on its own.
    let message = if queued_for_delivery {
        botlib::i18n::translate(&locale, "mail-ui-queued", &[])
    } else {
        "Email sent successfully".to_string()
    };

    Ok(Json(ApiResponse {
        success: true,
        data: Some(()),
        message: Some(message),
    }))
}
