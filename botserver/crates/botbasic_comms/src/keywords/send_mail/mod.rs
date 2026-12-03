pub(crate) use botbasic_data::keywords::use_account::{
    get_account_credentials, AccountCredentials,
};
pub(crate) use log::{info, trace};
pub(crate) use rhai::{Dynamic, Engine};

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_apply_template_variables() {
        let template = "Hello {{name}}, your order {{order_id}} is ready!";
        let vars = json!({
            "name": "John",
            "order_id": "12345"
        });

        let result = apply_template_variables(template, &vars, "john@example.com").unwrap();
        assert!(result.contains("John"));
        assert!(result.contains("12345"));
    }

    #[test]
    fn test_extract_template_subject() {
        let content = "Subject: Welcome to our service\n\nHello there!";
        let subject = extract_template_subject(&content);
        assert_eq!(subject, Some("Welcome to our service".to_string()));
    }

    /// #3083 — a missing relay is a configuration gap, and the notice names the
    /// fields instead of pretending the message was saved as a draft.
    #[cfg(feature = "mail")]
    #[test]
    fn a_missing_configuration_names_its_fields() {
        let error = SendMailError::NotConfigured {
            keys: vec!["smtp_host", "smtp_from"],
        };
        assert!(error.is_not_configured());
        assert_eq!(error.missing_keys(), &["smtp_host", "smtp_from"]);
        // A delivery failure is not a configuration gap.
        let failed = SendMailError::DeliveryFailed {
            detail: "connection refused".to_string(),
        };
        assert!(!failed.is_not_configured());
        assert!(failed.missing_keys().is_empty());
        let message = error.user_message(&botlib::i18n::Locale::default());
        if botlib::i18n::is_initialized() {
            assert!(message.contains("smtp_host"), "message: {message}");
            assert!(message.contains("smtp_from"), "message: {message}");
        }
    }
}

use botbasic_types::BasicRuntime;
use botcore::shared::UserSession;
use botlib::db_pool::DbPool;
use chrono::Utc;
use diesel::prelude::*;
use serde_json::json;
use std::sync::Arc;
use uuid::Uuid;

mod addresses;
mod crm_activity;
mod execute_send_mail;
mod send_mail_keyword;
#[cfg(feature = "mail")]
mod smtp;
#[cfg(feature = "mail")]
mod smtp_config;

use addresses::split_recipients;
pub use execute_send_mail::SendMailError;
use execute_send_mail::*;
pub use send_mail_keyword::*;

/// One transactional send on behalf of the chat catalogue command (`mail.send`).
///
/// It shares the `SEND MAIL` keyword's relay resolution, tracking, CRM activity
/// and typed failure, so a chat e-mail request can never invent its own SMTP
/// setup nor report a send that did not happen (#3083).
#[cfg(feature = "mail")]
pub async fn send_for_bot(
    pool: &DbPool,
    bot_id: Uuid,
    user_id: Uuid,
    to: &str,
    subject: &str,
    body: &str,
) -> Result<String, SendMailError> {
    match smtp_config::configured_for_bot(bot_id).await {
        smtp_config::SmtpDecision::Configured(config) => {
            smtp::deliver(&config, to, subject, body, &[])
                .map_err(|detail| SendMailError::DeliveryFailed { detail })?;
            let message_id = Uuid::new_v4().to_string();
            track_email(pool, user_id, bot_id, &message_id, to, subject, "sent");
            crm_activity::record_outbound(pool, bot_id, user_id, &message_id, to, subject);
            Ok(message_id)
        }
        smtp_config::SmtpDecision::Missing(keys) => Err(SendMailError::NotConfigured { keys }),
    }
}

/// `SEND MAIL … USING <account>`: the same send through a connected Gmail or
/// Outlook account instead of the bot's SMTP relay. The provider APIs are not
/// behind the `mail` feature, so this path works in a mail-less build too.
pub async fn send_using_for_bot(
    pool: &DbPool,
    bot_id: Uuid,
    user_id: Uuid,
    account_email: &str,
    to: &str,
    subject: &str,
    body: &str,
) -> Result<String, SendMailError> {
    let creds = get_account_credentials(pool, account_email, bot_id)
        .await
        .map_err(|detail| SendMailError::DeliveryFailed {
            detail: format!("connected account {account_email}: {detail}"),
        })?;
    let message_id = Uuid::new_v4().to_string();
    send_via_connected_account(&creds, to, subject, body, &message_id).await?;
    track_email(pool, user_id, bot_id, &message_id, to, subject, "sent");
    crm_activity::record_outbound(pool, bot_id, user_id, &message_id, to, subject);
    Ok(message_id)
}

/// Build without the `mail` feature: there is no SMTP transport, so a relay
/// send is refused with the same catalogued "not available in this build"
/// notice. (`send_using_for_bot` above still works through a provider API.)
#[cfg(not(feature = "mail"))]
pub async fn send_for_bot(
    _pool: &DbPool,
    _bot_id: Uuid,
    _user_id: Uuid,
    _to: &str,
    _subject: &str,
    _body: &str,
) -> Result<String, SendMailError> {
    Err(SendMailError::Disabled)
}

/// One-off transactional send used by the channel keywords (`SEND FILE` to an
/// e-mail recipient). It shares the `SEND MAIL` mailbox resolution and the same
/// honest "not configured" answer, so no channel invents its own SMTP setup.
#[cfg(feature = "mail")]
pub(crate) async fn send_transactional(
    bot_id: Uuid,
    to: &str,
    subject: &str,
    body: &str,
) -> Result<(), String> {
    match smtp_config::configured_for_bot(bot_id).await {
        smtp_config::SmtpDecision::Configured(config) => {
            smtp::deliver(&config, to, subject, body, &[])
        }
        smtp_config::SmtpDecision::Missing(keys) => Err(missing_mail_config(&keys)),
    }
}

#[cfg(feature = "mail")]
pub(crate) async fn send_transactional_attachment(
    bot_id: Uuid,
    to: &str,
    subject: &str,
    body: &str,
    file_name: &str,
    bytes: Vec<u8>,
) -> Result<(), String> {
    match smtp_config::configured_for_bot(bot_id).await {
        smtp_config::SmtpDecision::Configured(config) => {
            smtp::deliver_with_file(&config, to, subject, body, file_name, bytes)
        }
        smtp_config::SmtpDecision::Missing(keys) => Err(missing_mail_config(&keys)),
    }
}

#[cfg(feature = "mail")]
fn missing_mail_config(keys: &[&'static str]) -> String {
    format!(
        "outbound mail is not configured for this bot: missing {}",
        keys.join(", ")
    )
}
