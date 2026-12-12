use super::send_mail_error::delivery_failed;
use super::*;

pub(super) async fn execute_send_mail(
    runtime: &Arc<dyn BasicRuntime>,
    user: &UserSession,
    to: &str,
    subject: &str,
    body: &str,
    attachments: Vec<String>,
    using_account: Option<String>,
) -> Result<String, SendMailError> {
    let message_id = Uuid::new_v4().to_string();

    if let Some(account_email) = using_account {
        let pool = runtime.db_pool().clone();
        let creds = get_account_credentials(&pool, &account_email, user.bot_id)
            .await
            .map_err(|detail| {
                delivery_failed(format!("connected account {account_email}: {detail}"))
            })?;

        send_via_connected_account(&creds, to, subject, body, &message_id).await?;
        track_email(
            &pool,
            user.user_id,
            user.bot_id,
            &message_id,
            to,
            subject,
            "sent",
        );
        xrm_activity::record_outbound(&pool, user.bot_id, user.user_id, &message_id, to, subject);
        return Ok(format!("Email sent: {message_id}"));
    }

    #[cfg(feature = "mail")]
    {
        let pool = runtime.db_pool().clone();
        // #3206 — the sender is the signed-in user's mailbox, never the bot's
        // shared relay. A user without a usable account is a typed refusal: a
        // fallback would deliver the message as `uat-bot@` on their behalf.
        let mailbox = user_mailbox::resolve_user_mailbox(&pool, user.user_id).await?;
        smtp::deliver(&mailbox.config, to, subject, body, &attachments).map_err(delivery_failed)?;
        track_email(
            &pool,
            user.user_id,
            user.bot_id,
            &message_id,
            to,
            subject,
            "sent",
        );
        xrm_activity::record_outbound(
            &pool,
            user.bot_id,
            user.user_id,
            &message_id,
            to,
            subject,
        );
        info!(
            "Email sent over SMTP from {} ({message_id}) to {to}",
            mailbox.account
        );
        Ok(format!("Email sent: {message_id}"))
    }

    #[cfg(not(feature = "mail"))]
    {
        log::error!(
            "SEND MAIL: the mail feature is not compiled into this build (to={to}, attachments={})",
            attachments.len()
        );
        Err(SendMailError::Disabled)
    }
}

pub(super) async fn send_via_connected_account(
    creds: &AccountCredentials,
    to: &str,
    subject: &str,
    body: &str,
    message_id: &str,
) -> Result<String, SendMailError> {
    match creds.provider.as_str() {
        "gmail" | "google" => send_via_gmail(creds, to, subject, body).await?,
        "outlook" | "microsoft" | "hotmail" => send_via_outlook(creds, to, subject, body).await?,
        other => {
            return Err(delivery_failed(format!(
                "unsupported email provider: {other}"
            )))
        }
    }

    // The provider APIs do not return a message id we can persist for these
    // providers, so the send keeps the id the activity is recorded under. The
    // returned string and the XRM row therefore name the same message.
    info!("Email sent via {} account: {}", creds.provider, message_id);
    Ok(format!("Email sent via {}: {}", creds.provider, message_id))
}

/// Strips CR/LF from a header value so a caller-supplied recipient or subject
/// cannot inject extra MIME headers (Bcc:, Content-Type:, …) into the raw
/// message (#2637).
fn sanitize_header_value(value: &str) -> String {
    value.replace(['\r', '\n'], " ").trim().to_string()
}

pub(super) async fn send_via_gmail(
    creds: &AccountCredentials,
    to: &str,
    subject: &str,
    body: &str,
) -> Result<(), SendMailError> {
    let client = reqwest::Client::new();

    let to = sanitize_header_value(to);
    let subject = sanitize_header_value(subject);
    let raw_message = format!(
        "To: {}\r\nSubject: {}\r\nContent-Type: text/html; charset=utf-8\r\n\r\n{}",
        to, subject, body
    );
    let encoded = base64::Engine::encode(
        &base64::engine::general_purpose::URL_SAFE,
        raw_message.as_bytes(),
    );

    let response = client
        .post("https://gmail.googleapis.com/gmail/v1/users/me/messages/send")
        .bearer_auth(&creds.access_token)
        .json(&serde_json::json!({ "raw": encoded }))
        .send()
        .await
        .map_err(|error| delivery_failed(format!("Gmail API request failed: {error}")))?;

    if !response.status().is_success() {
        let error_text = response.text().await.unwrap_or_else(|_| String::new());
        return Err(delivery_failed(format!("Gmail API error: {error_text}")));
    }

    Ok(())
}

pub(super) async fn send_via_outlook(
    creds: &AccountCredentials,
    to: &str,
    subject: &str,
    body: &str,
) -> Result<(), SendMailError> {
    let client = reqwest::Client::new();

    let message = serde_json::json!({
        "message": {
            "subject": subject,
            "body": {
                "contentType": "HTML",
                "content": body
            },
            "toRecipients": [
                {
                    "emailAddress": {
                        "address": to
                    }
                }
            ]
        },
        "saveToSentItems": "true"
    });

    let response = client
        .post("https://graph.microsoft.com/v1.0/me/sendMail")
        .bearer_auth(&creds.access_token)
        .json(&message)
        .send()
        .await
        .map_err(|error| delivery_failed(format!("Microsoft Graph request failed: {error}")))?;

    if !response.status().is_success() {
        let error_text = response.text().await.unwrap_or_else(|_| String::new());
        return Err(delivery_failed(format!(
            "Microsoft Graph error: {error_text}"
        )));
    }

    Ok(())
}

pub(super) async fn execute_send_template(
    runtime: &Arc<dyn BasicRuntime>,
    user: &UserSession,
    recipients: Vec<String>,
    template_name: &str,
    variables: serde_json::Value,
) -> Result<i32, String> {
    let template_content = load_template(runtime.db_pool(), template_name)?;

    let mut sent_count = 0;

    for recipient in recipients {
        let personalized_content =
            apply_template_variables(&template_content, &variables, &recipient)?;

        let subject = extract_template_subject(&personalized_content)
            .unwrap_or_else(|| format!("Message from {}", user.user_id));

        match execute_send_mail(
            runtime,
            user,
            &recipient,
            &subject,
            &personalized_content,
            vec![],
            None,
        )
        .await
        {
            Ok(_) => sent_count += 1,
            Err(error) => log::warn!("SEND_TEMPLATE recipient {recipient} failed: {error:?}"),
        }

        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }

    trace!("Sent {} templated emails", sent_count);
    Ok(sent_count)
}

pub(super) fn track_email(
    pool: &DbPool,
    user_id: Uuid,
    bot_id: Uuid,
    message_id: &str,
    to: &str,
    subject: &str,
    status: &str,
) {
    let mut conn = match pool.get() {
        Ok(conn) => conn,
        Err(error) => {
            log::warn!("Email tracking skipped for {message_id}: DB error: {error}");
            return;
        }
    };

    let log_id = Uuid::new_v4().to_string();
    let now = Utc::now();

    let query = diesel::sql_query(
        "INSERT INTO communication_logs (id, user_id, bot_id, message_id, recipient, subject, status, timestamp, type)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'email')"
    )
    .bind::<diesel::sql_types::Text, _>(&log_id)
    .bind::<diesel::sql_types::Uuid, _>(&user_id)
    .bind::<diesel::sql_types::Uuid, _>(&bot_id)
    .bind::<diesel::sql_types::Text, _>(message_id)
    .bind::<diesel::sql_types::Text, _>(to)
    .bind::<diesel::sql_types::Text, _>(subject)
    .bind::<diesel::sql_types::Text, _>(status)
    .bind::<diesel::sql_types::Timestamptz, _>(&now);

    if let Err(error) = query.execute(&mut *conn) {
        log::warn!("Email tracking skipped for {message_id}: {error}");
    }
}

pub(super) fn load_template(pool: &DbPool, template_name: &str) -> Result<String, String> {
    let mut conn = pool.get().map_err(|e| format!("DB error: {}", e))?;

    let query =
        diesel::sql_query("SELECT content FROM email_templates WHERE name = $1 AND active = true")
            .bind::<diesel::sql_types::Text, _>(template_name);

    #[derive(QueryableByName)]
    struct TemplateRecord {
        #[diesel(sql_type = diesel::sql_types::Text)]
        content: String,
    }

    let result: Result<Vec<TemplateRecord>, _> = query.load(&mut *conn);

    match result {
        Ok(records) if !records.is_empty() => Ok(records[0].content.clone()),
        Ok(_) => read_template_file(template_name),
        Err(error) => {
            log::warn!("Email template {template_name} lookup failed: {error}");
            read_template_file(template_name)
        }
    }
}

fn read_template_file(template_name: &str) -> Result<String, String> {
    let template_path = format!(".gbdrive/templates/{}.html", template_name);
    std::fs::read_to_string(&template_path).map_err(|e| format!("Template not found: {}", e))
}

pub(super) fn apply_template_variables(
    template: &str,
    variables: &serde_json::Value,
    recipient: &str,
) -> Result<String, String> {
    let mut content = template.to_string();

    content = content.replace("{{recipient}}", recipient);

    if let Some(obj) = variables.as_object() {
        for (key, value) in obj {
            let placeholder = format!("{{{{{}}}}}", key);
            let value_string = value.to_string();
            let replacement = value.as_str().unwrap_or(&value_string);
            content = content.replace(&placeholder, replacement);
        }
    }

    Ok(content)
}

pub(super) fn extract_template_subject(content: &str) -> Option<String> {
    for line in content.lines() {
        if line.starts_with("Subject:") {
            return Some(line.trim_start_matches("Subject:").trim().to_string());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::sanitize_header_value;

    #[test]
    fn header_values_cannot_inject_extra_headers() {
        let sanitized = sanitize_header_value("a@b.c\r\nBcc: victim@x.y");
        assert!(!sanitized.contains('\r'));
        assert!(!sanitized.contains('\n'));

        let expression = sanitize_header_value("x\rBcc: y");
        assert!(!expression.contains('\r'));
        let bare_lf = sanitize_header_value("x\nBcc: y");
        assert!(!bare_lf.contains('\n'));
    }

    #[test]
    fn ordinary_header_values_are_preserved() {
        assert_eq!(sanitize_header_value("  Hello  "), "Hello");
        assert_eq!(
            sanitize_header_value("user@example.com"),
            "user@example.com"
        );
    }
}
