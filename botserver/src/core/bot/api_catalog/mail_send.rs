//! Chat command `mail.send` (#3083).
//!
//! `SEND MAIL` was a BASIC keyword only: the model could not see it, so an
//! e-mail request fell back to driving the Mail app (`✅ Clicked 'send'`) even
//! though no send request was made. This command is the chat-facing entry point
//! the catalogue exposes. It uses the keyword's relay resolution and its typed
//! failure, and answers `success: false` with the missing SMTP field names so
//! the model names the settings instead of claiming a send.
//!
//! `using` selects the `SEND MAIL … USING <account>` transport (a connected
//! Gmail/Outlook account) instead of the bot's relay.

use super::*;

/// The catalogue name answered here.
pub(super) fn handles(name: &str) -> bool {
    name == "mail.send"
}

/// A required textual parameter, trimmed; an empty value counts as absent.
fn required<'a>(obj: &'a serde_json::Map<String, Value>, key: &'a str) -> Result<&'a str, String> {
    obj.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| format!("params.{key} is required"))
}

/// The catalogue command. Missing configuration is NOT an internal failure: it
/// is a truthful answer the user must see, so it returns `Ok` with
/// `success: false` and the field names.
pub(super) async fn execute(
    state: &Arc<AppState>,
    user_id: Uuid,
    bot_uuid: Uuid,
    obj: &serde_json::Map<String, Value>,
) -> Result<Value, String> {
    let to = required(obj, "to")?.to_string();
    let body = required(obj, "body")?.to_string();
    let subject = obj
        .get("subject")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("")
        .to_string();
    let using = obj
        .get("using")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);

    let outcome = match using.as_deref() {
        Some(account) => {
            botbasic_comms::keywords::send_mail::send_using_for_bot(
                &state.conn,
                bot_uuid,
                user_id,
                account,
                &to,
                &subject,
                &body,
            )
            .await
        }
        None => {
            botbasic_comms::keywords::send_mail::send_for_bot(
                &state.conn,
                bot_uuid,
                user_id,
                &to,
                &subject,
                &body,
            )
            .await
        }
    };

    let locale = botcore::i18n::locale_for_user_pool(&state.conn, user_id);
    match outcome {
        Ok(message_id) => Ok(json!({
            "success": true,
            "message_id": message_id,
            "message": botlib::i18n::translate(
                &locale,
                "mail-send-sent",
                &[("id", message_id.as_str())],
            ),
        })),
        Err(error) => {
            log::warn!("mail.send failed for bot {bot_uuid}: {}", error.detail());
            Ok(json!({
                "success": false,
                "not_configured": error.is_not_configured(),
                "missing": error.missing_keys(),
                "message": error.user_message(&locale),
            }))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::handles;

    #[test]
    fn answers_only_the_catalogue_mail_command() {
        assert!(handles("mail.send"));
        assert!(!handles("mail.list"));
        assert!(!handles("settings.read"));
    }
}
