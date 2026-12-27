//! Outbound send from the Mail composer (`POST /api/email/send`) (#3075/#3083).
//!
//! Split out of `decrypt_password.rs` to keep both files inside the 450-line
//! limit. The handler still reads the account's SMTP row (`smtp_server`,
//! `smtp_port`, `username`, `password_encrypted`) and reports a configuration
//! gap by field name instead of the old generic connection message.

use super::reply_headers::{reply_headers, resolve_thread};
use super::send_delivery::{deliver_with_retry, mail_domain};
use super::*;
use lettre::message::header::ContentType;
use lettre::message::{Attachment, Mailbox, MultiPart, SinglePart};

/// Build and deliver one message after identity and locale are resolved.
///
/// Shared by the composer (`POST /api/email/send`) and the scheduled-send
/// worker (#3805): a message accepted for a future instant is delivered by the
/// exact same code path as an immediate one.
pub(crate) async fn deliver_request(
    state: &Arc<AppState>,
    user_id: Uuid,
    locale: &botlib::i18n::Locale,
    headers: &axum::http::HeaderMap,
    request: SendEmailRequest,
) -> Result<String, EmailError> {
    let account_uuid = Uuid::parse_str(&request.account_id)
        .map_err(|_| EmailError("Invalid account ID".to_string()))?;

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
        super::smtp_settings::not_configured(locale, &["email", "smtp_server", "smtp_port", "username", "password"])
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
            "Mail send failed for account {account_uuid}: missing {}",
            missing.join(", ")
        );
        return Err(super::smtp_settings::not_configured(locale, &missing));
    }

    // Password accounts authenticate with the stored password. OAuth2 accounts
    // (Microsoft 365, Outlook.com, Gmail) carry a bearer token, and the
    // mechanism must be declared explicitly or the server rejects the AUTH.
    let (credentials, oauth2) = if auth_mode == "oauth2" {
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
            super::smtp_settings::oauth_not_connected(locale)
        })?;
        (Credentials::new(username.clone(), token), true)
    } else {
        let password = decrypt_password(&encrypted_password).map_err(|error| {
            // The stored password cannot be decoded: a password-setting problem,
            // never echoed back.
            log::warn!(
                "Mail send: stored password for account {account_uuid} is unreadable: {error}"
            );
            super::smtp_settings::not_configured(locale, &["password"])
        })?;
        (Credentials::new(username.clone(), password), false)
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
    // #3468 — tracking is off unless the deployment allows it, the public
    // origin is a usable HTTPS origin, the message is HTML and the sender
    // explicitly opted in and acknowledged the uncertainty.
    let mut pixel_enabled = tracking::tracking_allowed(
        state,
        None,
        request.track_opens,
        request.tracking_disclosure,
        request.is_html,
        &request.body,
    );
    let final_body = if pixel_enabled {
        match tracking::inject_tracking_pixel(&request.body, &tracking_id.to_string(), state) {
            Some(html) => html,
            None => {
                pixel_enabled = false;
                request.body.clone()
            }
        }
    } else {
        request.body.clone()
    };
    // #3484 — the delivered signature is appended once and travels as an
    // inline JPEG; the editable vector is never sent.
    let signature = crate::signature_delivery::for_send(
        state,
        user_id,
        account_uuid,
        request.in_reply_to.is_some(),
        &final_body,
    );
    let final_body = match &signature {
        Some(signature) if request.is_html => {
            crate::signature_delivery::append_once(&final_body, signature)
        }
        Some(signature) => crate::signature_delivery::append_plain_once(&final_body, signature),
        None => final_body,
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

    let body_part = |body: &str| {
        if request.is_html {
            SinglePart::html(body.to_string())
        } else {
            SinglePart::plain(body.to_string())
        }
    };
    // The inline part is only useful when the body actually references its
    // Content-ID. A composer-inserted signature (or a replaced one) may carry
    // a different cid, so the image must not be attached blindly.
    let has_inline = request.is_html
        && signature
            .as_ref()
            .map(|signature| {
                !signature.jpeg.is_empty()
                    && final_body.contains(&format!("cid:{}", signature.content_id))
            })
            .unwrap_or(false);
    let email = if request.attachments.is_empty() && !has_inline {
        email_builder
            .body(final_body)
            .map_err(|e| EmailError(format!("Failed to build email: {e}")))?
    } else {
        let content = if has_inline {
            let mut related = MultiPart::related().singlepart(body_part(&final_body));
            if let Some(signature) = signature.as_ref() {
                if let Some(part) = crate::signature_delivery::inline_attachment(signature) {
                    related = related.singlepart(part);
                }
            }
            related
        } else {
            MultiPart::mixed().singlepart(body_part(&final_body))
        };
        let mut mixed = MultiPart::mixed().multipart(content);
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
            let inline_id = attachment
                .content_id
                .as_deref()
                .map(str::trim)
                .filter(|cid| {
                    !cid.is_empty() && attachment.disposition.as_deref() == Some("inline")
                });
            mixed = match inline_id {
                Some(cid) => mixed
                    .singlepart(Attachment::new_inline(cid.to_string()).body(bytes, content_type)),
                None => mixed.singlepart(
                    Attachment::new(attachment.filename.clone()).body(bytes, content_type),
                ),
            };
        }
        email_builder
            .multipart(mixed)
            .map_err(|e| EmailError(format!("Failed to build email: {e}")))?
    };

    // #4752 — the seeded demo mailbox has no external SMTP relay. Accept the
    // message into Sent locally without opening a network connection, and make
    // the answer say so; every real mailbox keeps the delivery path below.
    let local_demo = crate::models::is_local_demo_mailbox(&from_email, &smtp_server);
    let mut queued_for_delivery = false;
    if local_demo {
        botlog::safe_info!(
            "Mail {message_id} accepted by the local demo mailbox (no external SMTP delivery)"
        );
    } else {
        // #3298 — the composer and the spool drain build the transport the same
        // way, so a queued message is retried against the settings it was accepted
        // with.
        let mailer = crate::smtp_transport::build(&smtp_server, smtp_port, credentials, oauth2)
            .map_err(|error| {
                log::warn!("Mail send: {error}");
                super::smtp_settings::delivery_failed(locale, &smtp_server, smtp_port, &error)
            })?;

        // #3163 — a relay that is not reachable must not lose the message and must
        // not fail the turn. A transient failure stores the exact bytes in the
        // outbound spool and answers as accepted; a permanent refusal is reported by
        // setting name, as before.
        match deliver_with_retry(&mailer, &email).await {
            Ok(()) => {}
            Err(failure) if failure.is_permanent() || !crate::spool_drain::is_scheduled() => {
                let reason = failure.reason().to_string();
                log::warn!(
                    "Mail send refused for account {account_uuid} via {smtp_server}:{smtp_port}: {reason}"
                );
                return Err(super::smtp_settings::delivery_failed(
                    locale,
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
                    account_id: account_uuid.to_string(),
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
                            locale,
                            &smtp_server,
                            smtp_port,
                            &reason,
                        ));
                    }
                    Err(error) => {
                        log::error!("Mail {message_id} spool task failed: {error}");
                        return Err(super::smtp_settings::delivery_failed(
                            locale,
                            &smtp_server,
                            smtp_port,
                            &reason,
                        ));
                    }
                }
            }
        }
    }

    // #3298 — the records that follow the hand-off (tracking pixel, XRM
    // timeline, local Sent copy) live in `after_send`, which also keeps this
    // handler inside the 450-line limit.
    after_send::record(
        state,
        headers,
        &request,
        &after_send::SentSummary {
            account_id: account_uuid,
            tracking_id,
            from_email: &from_email,
            subject: &subject,
            message_id: &message_id,
            in_reply_to: reply.in_reply_to.as_deref(),
            body: &stored_body,
            raw: &email.formatted(),
            pixel_enabled,
            to: &to,
            cc: &cc,
        },
    )
    .await;

    botlog::safe_info!(
        "Email accepted from account {account_uuid} with tracking_id {tracking_id} (queued: \
         {queued_for_delivery})"
    );

    // #3163 — a spooled message is accepted, not failed: the composer keeps it
    // and the user is told it will go out on its own. #4752 — the local demo
    // mailbox reports that only the Sent copy was written.
    let message = if local_demo {
        botlib::i18n::translate(locale, "mail-sent-local-demo", &[])
    } else if queued_for_delivery {
        botlib::i18n::translate(locale, "mail-ui-queued", &[])
    } else {
        botlib::i18n::translate(locale, "mail-sent-success", &[])
    };

    Ok(message)
}
