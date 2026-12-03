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
use execute_send_mail::*;
pub use send_mail_keyword::*;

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
