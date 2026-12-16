use super::*;

pub(super) async fn send_file_to_recipient(
    state: Arc<AppState>,
    user: &UserSession,
    recipient: &str,
    file: Dynamic,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    send_file_with_caption_to_recipient(state, user, recipient, file, "").await
}
pub(super) async fn send_file_with_caption_to_recipient(
    state: Arc<AppState>,
    user: &UserSession,
    recipient: &str,
    file: Dynamic,
    caption: &str,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let (channel, recipient_id) = parse_recipient(state.clone(), recipient).await?;

    let file_data = if file.is_string() {
        let file_path = file.to_string();
        std::fs::read(&file_path)?
    } else {
        return Err("File must be a string path".into());
    };

    match channel.as_str() {
        "whatsapp" => {
            send_whatsapp_file(state, user, &recipient_id, file_data, caption).await?;
        }
        "instagram" => {
            #[cfg(feature = "drive")]
            send_instagram_file(state, user, &recipient_id, file_data, caption).await?;
            #[cfg(not(feature = "drive"))]
            return Err("Drive feature not enabled".into());
        }
        "teams" => {
            send_teams_file(state, &recipient_id, file_data, caption).await?;
        }
        "web" => {
            send_web_file(state, &recipient_id, file_data, caption).await?;
        }
        "email" => {
            send_email_attachment(user.bot_id, &recipient_id, file_data, caption).await?;
        }
        _ => {
            return Err(format!("Unsupported channel for file sending: {}", channel).into());
        }
    }

    Ok(())
}
pub(super) async fn parse_recipient(
    state: Arc<AppState>,
    recipient: &str,
) -> Result<(String, String), Box<dyn std::error::Error + Send + Sync>> {
    #[cfg(not(feature = "cache"))]
    drop(state);
    if recipient.contains(':') {
        let parts: Vec<&str> = recipient.splitn(2, ':').collect();
        if parts.len() == 2 {
            return Ok((parts[0].to_string(), parts[1].to_string()));
        }
    }

    if recipient.starts_with('+') || recipient.chars().all(|c| c.is_numeric()) {
        return Ok(("whatsapp".to_string(), recipient.to_string()));
    }

    if recipient.contains('@') {
        if recipient.ends_with("@teams.ms") || recipient.contains("@microsoft") {
            return Ok(("teams".to_string(), recipient.to_string()));
        }
        return Ok(("email".to_string(), recipient.to_string()));
    }

    #[cfg(feature = "cache")]
    if let Some(redis_client) = &state.cache {
        let mut conn = redis_client.get_multiplexed_async_connection().await?;
        let web_session_key = format!("web_session:{}", recipient);

        if redis::cmd("EXISTS")
            .arg(&web_session_key)
            .query_async::<bool>(&mut conn)
            .await?
        {
            return Ok(("web".to_string(), recipient.to_string()));
        }
    }

    Ok(("whatsapp".to_string(), recipient.to_string()))
}
pub(super) async fn send_to_specific_channel(
    state: Arc<AppState>,
    user: &UserSession,
    target: &str,
    message: &str,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    send_message_to_recipient(state, user, target, message).await
}
/// Read the recipients of `BROADCAST message TO recipients`.
///
/// The registered form takes a list. A single string is not a broadcast and
/// must not be sent to anyone: fail closed with an explicit error instead of
/// returning an empty success that looks like delivery.
pub(super) fn broadcast_recipients(recipients: Dynamic) -> Result<Vec<String>, String> {
    if !recipients.is_array() {
        return Err(
            "BROADCAST requires a list of recipients; no message was delivered".to_string(),
        );
    }
    match recipients.into_array() {
        Ok(list) => Ok(list
            .into_iter()
            .map(|recipient| recipient.to_string())
            .collect()),
        Err(_) => {
            Err("BROADCAST could not read the recipient list; no message was delivered".to_string())
        }
    }
}

pub(super) async fn broadcast_message(
    state: Arc<AppState>,
    user: &UserSession,
    message: &str,
    recipients: Dynamic,
) -> Result<Dynamic, Box<dyn std::error::Error>> {
    let mut results = Vec::new();
    let recipient_list = broadcast_recipients(recipients)?;

    for recipient_str in recipient_list {
        match send_message_to_recipient(state.clone(), user, &recipient_str, message).await {
            Ok(_) => {
                results.push(json!({
                    "recipient": recipient_str,
                    "status": "sent"
                }));
            }
            Err(e) => {
                results.push(json!({
                    "recipient": recipient_str,
                    "status": "failed",
                    "error": botsecurity::error_sanitizer::log_and_sanitize_json(&e.to_string(), "botbasic_comms::keywords::universal_messaging::send_file_to_recipient", None)
                }));
            }
        }
    }

    Ok(Dynamic::from(serde_json::to_string(&results)?))
}

#[cfg(test)]
mod tests {
    use super::broadcast_recipients;
    use rhai::Dynamic;

    #[test]
    fn a_single_recipient_is_not_a_broadcast() {
        let error = broadcast_recipients(Dynamic::from("+5511999999999".to_string()))
            .expect_err("a string recipient must not be delivered");
        assert!(error.contains("list of recipients"), "{error}");
        assert!(error.contains("no message was delivered"), "{error}");
    }

    #[test]
    fn an_array_of_recipients_is_accepted() {
        // rhai only turns `Vec<Dynamic>` into an array; `Dynamic::from(Vec<String>)`
        // wraps the vector in an opaque custom type that is not a BASIC array.
        let recipients = Dynamic::from(vec![
            Dynamic::from("+5511999999999".to_string()),
            Dynamic::from("web:session-42".to_string()),
        ]);
        let parsed = broadcast_recipients(recipients).expect("an array is a valid broadcast");
        assert_eq!(parsed, vec!["+5511999999999", "web:session-42"]);
    }
}
pub(super) async fn send_whatsapp_file(
    state: Arc<AppState>,
    user: &UserSession,
    recipient: &str,
    file_data: Vec<u8>,
    caption: &str,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    // This runtime has no WhatsApp media-upload adapter: the previous body
    // built the Graph API URL with empty `phone_number_id`/`access_token`
    // values and still sent the request, so every call failed with an opaque
    // provider error after leaking an empty bearer token. Fail closed with a
    // clear message instead of issuing an unauthenticated request.
    drop((state, user, recipient, file_data, caption));
    Err("WhatsApp file sending is not available in this runtime: the media-upload adapter is not configured".into())
}
#[cfg(feature = "drive")]
pub(super) async fn send_instagram_file(
    state: Arc<AppState>,
    user: &UserSession,
    recipient_id: &str,
    file_data: Vec<u8>,
    caption: &str,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    // #2536 — the previous body invented an `s3.amazonaws.com` URL and called
    // a media method that does not exist on this crate's stub adapter, then
    // returned Ok(()) — a fake success. Fail closed until a real adapter and a
    // publicly reachable media URL are wired in at the botserver layer.
    log::warn!(
        "Instagram media send unavailable: user={} recipient={recipient_id} bytes={} caption={} drive={}",
        user.id,
        file_data.len(),
        !caption.is_empty(),
        state.drive.is_some()
    );
    Err("Instagram file sending is not available in this runtime: the media adapter is not configured".into())
}
pub(super) async fn send_teams_file(
    state: Arc<AppState>,
    recipient_id: &str,
    file_data: Vec<u8>,
    caption: &str,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    drop(TeamsAdapter::new());

    let conversation_id = get_teams_conversation_id(&state, recipient_id).await?;

    let access_token = "";
    let service_url = "https://smba.trafficmanager.net/apis".to_string();
    let url = format!(
        "{}/v3/conversations/{}/activities",
        service_url.trim_end_matches('/'),
        conversation_id
    );

    use base64::{engine::general_purpose::STANDARD, Engine};
    let attachment = json!({
        "contentType": "application/octet-stream",
        "contentUrl": format!("data:application/octet-stream;base64,{}", STANDARD.encode(&file_data)),
        "name": "attachment"
    });

    let activity = json!({
        "type": "message",
        "text": caption,
        "from": {
            "id": "",
            "name": "Bot"
        },
        "conversation": {
            "id": conversation_id
        },
        "recipient": {
            "id": recipient_id
        },
        "attachments": [attachment]
    });

    let client = Client::new();
    client
        .post(&url)
        .bearer_auth(access_token)
        .json(&activity)
        .send()
        .await?;

    Ok(())
}
