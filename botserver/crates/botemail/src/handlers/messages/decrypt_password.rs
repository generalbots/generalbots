use super::*;
use lettre::message::Mailbox;
use lettre::message::{header::ContentType, Attachment, MultiPart, SinglePart};

pub(crate) fn decrypt_password(encrypted: &str) -> Result<String, String> {
    general_purpose::STANDARD
        .decode(encrypted)
        .map_err(|e| format!("Decryption failed: {e}"))
        .and_then(|bytes| String::from_utf8(bytes).map_err(|e| format!("UTF-8 conversion failed: {e}")))
}

/// Domain used to mint the `Message-ID` of an outbound message (#3075).
fn mail_domain(from_email: &str) -> String {
    from_email
        .rsplit_once('@')
        .map(|(_, domain)| domain.trim().to_string())
        .filter(|domain| !domain.is_empty())
        .unwrap_or_else(|| "generalbots.local".to_string())
}
#[cfg(feature = "mail")]
pub(crate) fn parse_from_field(from: &str) -> (String, String) {
    if let Some(start) = from.find('<') {
        if let Some(end) = from.find('>') {
            let name = from[..start].trim().trim_matches('"').to_string();
            let email = from[start + 1..end].to_string();
            return (name, email);
        }
    }
    (String::new(), from.to_string())
}
#[cfg(feature = "mail")]
pub(crate) fn format_email_time(date_str: &str) -> String {
    if date_str.is_empty() {
        return "Unknown".to_string();
    }
    date_str.split_whitespace().take(4).collect::<Vec<_>>().join(" ")
}
// SMTP submission is occasionally transient (the mail server restarts or
// rate-limits a burst). Retrying a bounded number of times keeps a single
// hiccup from becoming an HTTP 500 the user has to notice and retype.
// NOTE: not gated on `mail` — `send_email` itself is always compiled and
// calls this helper, so gating it broke the default-feature build.
async fn deliver_with_retry(mailer: &SmtpTransport, email: &Message) -> Result<(), String> {
    let mut last_error = String::new();
    for attempt in 0..3 {
        match mailer.send(email) {
            Ok(_) => return Ok(()),
            Err(error) => {
                last_error = error.to_string();
                log::warn!("SMTP attempt {} failed: {last_error}", attempt + 1);
                if attempt < 2 {
                    tokio::time::sleep(std::time::Duration::from_millis(400 * (attempt as u64 + 1))).await;
                }
            }
        }
    }
    Err(last_error)
}

/// Decodes a mail body, logging the parse error before falling back to an
/// empty body so a decoding failure is visible in the server log (#2543).
#[cfg(feature = "mail")]
pub(crate) fn body_or_empty(body: std::result::Result<String, mailparse::MailParseError>) -> String {
    body.unwrap_or_else(|e| {
        log::warn!("Failed to decode mail body: {e}");
        String::new()
    })
}

pub async fn send_email(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Json(request): Json<SendEmailRequest>,
) -> Result<Json<ApiResponse<()>>, EmailError> {
    let account_uuid = Uuid::parse_str(&request.account_id)
        .map_err(|_| EmailError("Invalid account ID".to_string()))?;

    let pool = state.pool.clone();
    let account_info = tokio::task::spawn_blocking(move || {
        let mut db_conn = pool.get().map_err(|e| format!("DB connection error: {e}"))?;

        let result: SmtpCredentialsRow = diesel::sql_query(
            "SELECT email, display_name, smtp_port, smtp_server, username, password_encrypted, auth_mode
             FROM user_email_accounts WHERE id = $1 AND is_active = true"
        )
            .bind::<diesel::sql_types::Uuid, _>(account_uuid)
            .get_result(&mut db_conn)
            .map_err(|e| format!("Account not found: {e}"))?;

        Ok::<_, String>(result)
    })
    .await
    .map_err(|e| EmailError(format!("Task join error: {e}")))?
    .map_err(EmailError)?;

    let (from_email, display_name, smtp_port, smtp_server, username, encrypted_password, auth_mode) = (
        account_info.email, account_info.display_name,
        account_info.smtp_port, account_info.smtp_server,
        account_info.username, account_info.password_encrypted, account_info.auth_mode,
    );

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
        .map_err(EmailError)?;
        (Credentials::new(username.clone(), token), Some(Mechanism::Xoauth2))
    } else {
        let password = decrypt_password(&encrypted_password).map_err(EmailError)?;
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
    let cc = match request.cc.as_deref().map(str::trim).filter(|value| !value.is_empty()) {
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
    let bcc = match request.bcc.as_deref().map(str::trim).filter(|value| !value.is_empty()) {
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
    // A stable Message-ID makes the local Sent copy and the IMAP append the
    // same message, and lets the recipient thread the reply (#3075 D1).
    let message_id = format!("<{tracking_id}@{}>", mail_domain(&from_email));
    let pixel_enabled = (state.secrets_provider)("email-read-pixel").map(|v| v.to_lowercase() == "true").unwrap_or(false);

    let final_body = if pixel_enabled && request.is_html {
        tracking::inject_tracking_pixel(&request.body, &tracking_id.to_string(), &state)
    } else {
        request.body.clone()
    };
    let stored_body = final_body.clone();

    let mut email_builder = Message::builder()
        .from(from_addr.parse::<Mailbox>().map_err(|e| EmailError(format!("Invalid from address: {e}")))?)
        .subject(request.subject.clone())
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
    // #3075 — reply headers keep the reply in the original conversation.
    if let Some(reply_to) = request
        .in_reply_to
        .as_deref()
        .filter(|value| !value.trim().is_empty())
    {
        email_builder = email_builder.in_reply_to(reply_to.trim().to_string());
    }
    if let Some(references) = request
        .references
        .as_deref()
        .filter(|value| !value.trim().is_empty())
    {
        email_builder = email_builder.references(references.trim().to_string());
    }

    let email = if request.attachments.is_empty() {
        email_builder.body(final_body).map_err(|e| EmailError(format!("Failed to build email: {e}")))?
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
                    EmailError(format!(
                        "Invalid attachment '{}': {e}",
                        attachment.filename
                    ))
                })?;
            let mime = attachment
                .mime
                .as_deref()
                .unwrap_or("application/octet-stream");
            let content_type = ContentType::parse(mime).unwrap_or(ContentType::TEXT_PLAIN);
            mixed = mixed.singlepart(
                Attachment::new(attachment.filename.clone()).body(bytes, content_type),
            );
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
    .map_err(|e| EmailError(format!("Failed to create SMTP transport: {e}")))?;

    let mut transport = transport_builder
        .port(u16::try_from(smtp_port).unwrap_or(587))
        .credentials(credentials);
    if let Some(mechanism) = oauth_mechanism {
        transport = transport.authentication(vec![mechanism]);
    }
    let mailer = transport.build();

    deliver_with_retry(&mailer, &email)
        .await
        .map_err(|e| EmailError(format!("Failed to send email: {e}")))?;

    if pixel_enabled {
        let pool = state.pool.clone();
        let to_email = request.to.clone();
        let subject = request.subject.clone();
        let cc_clone = request.cc.clone();
        let bcc_clone = request.bcc.clone();
        let from_email_clone = from_email.clone();

        if let Err(e) = tokio::task::spawn_blocking(move || {
            tracking::save_email_tracking_record(
                pool,
                EmailTrackingParams {
                    tracking_id, account_id: account_uuid, bot_id: Uuid::nil(),
                    from_email: &from_email_clone, to_email: &to_email,
                    cc: cc_clone.as_deref(), bcc: bcc_clone.as_deref(), subject: &subject,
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
        let subject = request.subject.clone();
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
            subject: request.subject.clone(),
            body: stored_body,
            is_html: request.is_html,
            has_attachments: !request.attachments.is_empty(),
            message_id: message_id.clone(),
            in_reply_to: request.in_reply_to.clone(),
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

    botlog::safe_info!("Email sent successfully from account {account_uuid} with tracking_id {tracking_id}");

    Ok(Json(ApiResponse {
        success: true,
        data: Some(()),
        message: Some("Email sent successfully".to_string()),
    }))
}
pub async fn save_draft(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Json(request): Json<SaveDraftRequest>,
) -> Result<Json<SaveDraftResponse>, EmailError> {
    let account_uuid = Uuid::parse_str(&request.account_id)
        .map_err(|_| EmailError("Invalid account ID".to_string()))?;

    let Ok(user_id) = extract_user_from_session(&headers) else {
        return Err(EmailError("Authentication required".to_string()));
    };
    let draft_id = Uuid::new_v4();

    let pool = state.pool.clone();
    tokio::task::spawn_blocking(move || {
        let mut db_conn = pool.get().map_err(|e| format!("DB connection error: {e}"))?;

        diesel::sql_query(
            "INSERT INTO email_drafts (id, user_id, account_id, to_address, cc_address, bcc_address, subject, body)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)"
        )
            .bind::<diesel::sql_types::Uuid, _>(draft_id)
            .bind::<diesel::sql_types::Uuid, _>(user_id)
            .bind::<diesel::sql_types::Uuid, _>(account_uuid)
            .bind::<diesel::sql_types::Text, _>(&request.to)
            .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(request.cc.as_ref())
            .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(request.bcc.as_ref())
            .bind::<diesel::sql_types::Text, _>(&request.subject)
            .bind::<diesel::sql_types::Text, _>(&request.body)
            .execute(&mut db_conn)
            .map_err(|e| format!("Failed to save draft: {e}"))?;

        Ok::<_, String>(())
    })
    .await
    .map_err(|e| EmailError(format!("Task join error: {e}")))?
    .map_err(EmailError)?;

    Ok(Json(SaveDraftResponse {
        success: true,
        draft_id: Some(draft_id.to_string()),
        message: "Draft saved successfully".to_string(),
    }))
}

