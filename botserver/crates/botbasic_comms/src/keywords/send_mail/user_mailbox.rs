//! The signed-in user's own mailbox for the chat `SEND MAIL` path (#3206).
//!
//! Before this module the chat send resolved the *bot's* relay (`secret/gbo/
//! {bot}/email` or `secret/gbo/email`), so "send an e-mail to eric" was
//! delivered from `uat-bot@pragmatismo.com.br` instead of `rodriguez@…`. The
//! sender, `Reply-To` and SMTP AUTH now come from the caller's
//! `user_email_accounts` row — the same row the Mail app uses. When that row has
//! no usable credential the send is refused with a typed error; it never falls
//! back to the relay identity.

use diesel::prelude::*;
use diesel::sql_types::{Integer, Nullable, Text, Uuid as SqlUuid};
use uuid::Uuid;

use super::smtp_config::{resolve, Parts, SmtpAuth, SmtpConfig};
use super::SendMailError;
use botlib::db_pool::DbPool;

/// The resolved sender: a complete SMTP configuration plus the account address
/// the notice names when delivery fails.
pub(super) struct UserMailbox {
    pub(super) config: SmtpConfig,
    pub(super) account: String,
}

/// Why the mailbox could not be resolved. Kept separate from `SendMailError`
/// so the blocking DB task returns a plain value and the mapping (with its
/// log line) happens on the async side.
enum LookupError {
    NoAccount,
    /// The row exists but its SMTP endpoint/sender is incomplete: a settings
    /// gap, reported field by field.
    Incomplete { keys: Vec<&'static str> },
    Credential { account: String, detail: String },
}

#[derive(QueryableByName)]
struct AccountRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = Text)]
    email: String,
    #[diesel(sql_type = Nullable<Text>)]
    display_name: Option<String>,
    #[diesel(sql_type = Text)]
    smtp_server: String,
    #[diesel(sql_type = Integer)]
    smtp_port: i32,
}

/// Resolves the user's primary active mailbox and its SMTP endpoint.
pub(super) async fn resolve_user_mailbox(
    pool: &DbPool,
    user_id: Uuid,
) -> Result<UserMailbox, SendMailError> {
    let pool = pool.clone();
    let lookup = tokio::task::spawn_blocking(move || lookup(&pool, user_id))
        .await
        .map_err(|error| SendMailError::DeliveryFailed {
            detail: format!("mailbox lookup task failed: {error}"),
        })?;

    match lookup {
        Ok(mailbox) => Ok(mailbox),
        Err(LookupError::NoAccount) => {
            log::warn!("SEND MAIL refused: user {user_id} has no active mailbox account");
            Err(SendMailError::NoMailbox)
        }
        Err(LookupError::Incomplete { keys }) => {
            log::warn!(
                "SEND MAIL refused: the user's mailbox is missing {}",
                keys.join(", ")
            );
            Err(SendMailError::NotConfigured { keys })
        }
        Err(LookupError::Credential { account, detail }) => {
            log::warn!("SEND MAIL refused: mailbox {account} has no usable credential: {detail}");
            Err(SendMailError::MailboxCredential { account })
        }
    }
}

/// Synchronous lookup used inside `spawn_blocking`.
fn lookup(pool: &DbPool, user_id: Uuid) -> Result<UserMailbox, LookupError> {
    let mut conn = pool.get().map_err(|error| LookupError::Credential {
        account: "(unknown)".to_string(),
        detail: format!("database pool error: {error}"),
    })?;

    let account = diesel::sql_query(
        "SELECT id, email, display_name, smtp_server, smtp_port \
         FROM user_email_accounts \
         WHERE user_id = $1 AND is_active = true \
         ORDER BY is_primary DESC, created_at ASC LIMIT 1",
    )
    .bind::<SqlUuid, _>(user_id)
    .get_result::<AccountRow>(&mut conn)
    .optional()
    .map_err(|error| LookupError::Credential {
        account: "(unknown)".to_string(),
        detail: format!("mailbox query failed: {error}"),
    })?
    .ok_or(LookupError::NoAccount)?;

    if account.smtp_server.trim().is_empty() {
        return Err(LookupError::Incomplete {
            keys: vec!["smtp_server"],
        });
    }

    // Password accounts decrypt the stored password; OAuth2 accounts reuse or
    // refresh their bearer token. A failure here is a reconnect, not a send.
    let credentials = botemail::oauth::resolve_credentials(&mut conn, account.id).map_err(
        |detail| LookupError::Credential {
            account: account.email.clone(),
            detail,
        },
    )?;
    if credentials.secret.trim().is_empty() {
        return Err(LookupError::Credential {
            account: account.email,
            detail: "the account has no stored secret".to_string(),
        });
    }

    let port = u16::try_from(account.smtp_port).map_err(|_| LookupError::Credential {
        account: account.email.clone(),
        detail: format!("smtp_port {} is out of range", account.smtp_port),
    })?;
    let port_text = port.to_string();
    let from = match account
        .display_name
        .as_deref()
        .map(sanitise_header_text)
        .filter(|name| !name.is_empty())
    {
        Some(name) => format!("{name} <{}>", account.email),
        None => account.email.clone(),
    };

    let decision = resolve(Parts {
        host: &account.smtp_server,
        port: &port_text,
        username: &credentials.username,
        password: &credentials.secret,
        from: &from,
        tls: "",
    });

    match decision {
        super::smtp_config::SmtpDecision::Configured(config) => {
            let auth = match credentials.mechanism {
                botemail::oauth::MailMechanism::Xoauth2 => SmtpAuth::Xoauth2,
                botemail::oauth::MailMechanism::Password => SmtpAuth::Password,
            };
            Ok(UserMailbox {
                config: SmtpConfig {
                    reply_to: Some(account.email.clone()),
                    auth,
                    ..config
                },
                account: account.email,
            })
        }
        super::smtp_config::SmtpDecision::Missing(keys) => Err(LookupError::Incomplete { keys }),
    }
}

/// Header fields are single-line by definition; a display name carrying CR/LF
/// would let a stored value inject extra headers.
fn sanitise_header_text(value: &str) -> String {
    value.replace(['\r', '\n'], " ").trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::sanitise_header_text;

    #[test]
    fn a_display_name_cannot_inject_a_header() {
        let clean = sanitise_header_text("Rodriguez\r\nBcc: victim@example.com");
        assert!(!clean.contains('\r'));
        assert!(!clean.contains('\n'));
        assert!(clean.starts_with("Rodriguez"));
    }

    #[test]
    fn an_ordinary_display_name_is_preserved() {
        assert_eq!(sanitise_header_text("  Rodrigo Rodriguez  "), "Rodrigo Rodriguez");
    }
}
