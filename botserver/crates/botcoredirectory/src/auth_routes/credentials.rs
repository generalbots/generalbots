//! One password change, for both credentials a person owns.
//!
//! A signed-in person has a login password in the directory (Zitadel) and a
//! mailbox password in the mail server (Stalwart). The product also keeps an
//! argon2 hash and the sealed mailbox secret for deployments that use them.
//! Changing one half alone leaves the other rejecting the new password, which
//! is exactly the drift INFRA.md describes for `user_email_accounts`.
//!
//! This module is the single place a password change happens:
//!
//! 1. the current password is checked against the directory (`POST /v2/sessions`);
//! 2. every local mailbox of that person gets the new secret from Stalwart,
//!    once per mailbox address, and every duplicate row is re-sealed;
//! 3. the directory receives the new password (`POST /v2/users/{id}/password`);
//! 4. `users.password_hash` is rewritten for deployments that keep one.
//!
//! If the directory refuses the new password after the mailboxes were updated,
//! the mailboxes are put back to the current password: a failed request must
//! not leave the two halves disagreeing. External/OAuth mailboxes are never
//! touched.
//!
//! The mailbox path is compiled only with the `mail` feature; a build without
//! it still changes the directory password and reports zero mailboxes.

use super::credentials_mail::{persist_mailbox_rows, rollback_mailboxes, update_mailboxes};
use super::directory_password::{
    directory_admin, directory_external_domain, set_directory_password,
};
use super::*;
use diesel::prelude::*;

/// Result of a successful change.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CredentialChange {
    /// The directory accepted the new password.
    pub directory_updated: bool,
    /// Distinct local mailboxes whose principal now has the new secret.
    pub mailboxes_updated: usize,
    /// Rows rewritten in `user_email_accounts` (duplicates included).
    pub mailbox_rows_updated: usize,
    /// Rows that belong to an external/OAuth mailbox and were left alone.
    pub external_mailboxes_skipped: usize,
}

/// Why a change could not run; `code` is stable for JSON callers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CredentialError {
    CurrentPasswordWrong,
    PasswordTooShort,
    PasswordNeedsUppercase,
    PasswordUnchanged,
    DirectoryUnavailable,
    DirectoryRefused,
    MailUnavailable(String),
    Storage,
}

impl CredentialError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::CurrentPasswordWrong => "current_password_wrong",
            Self::PasswordTooShort => "password_too_short",
            Self::PasswordNeedsUppercase => "password_needs_uppercase",
            Self::PasswordUnchanged => "password_unchanged",
            Self::DirectoryUnavailable => "directory_unavailable",
            Self::DirectoryRefused => "password_refused",
            Self::MailUnavailable(_) => "mail_unavailable",
            Self::Storage => "password_not_saved",
        }
    }

    pub fn message(&self) -> &'static str {
        match self {
            Self::CurrentPasswordWrong => "The current password is not correct.",
            Self::PasswordTooShort => "The new password needs at least 8 characters.",
            Self::PasswordNeedsUppercase => "The new password needs an uppercase letter.",
            Self::PasswordUnchanged => "The new password must be different from the current one.",
            Self::DirectoryUnavailable => {
                "The password service is not available right now. Try again in a moment."
            }
            Self::DirectoryRefused => {
                "The directory refused this password. Choose a different one."
            }
            Self::MailUnavailable(_) => {
                "The mailbox service is not available right now, so no password was changed."
            }
            Self::Storage => "The new password could not be saved.",
        }
    }
}

/// Change the login and mailbox password of an authenticated person.
///
/// `zitadel_user_id` is the directory id carried by the session when known; the
/// directory session created to verify the current password is the fallback.
pub async fn change_credentials(
    state: &Arc<AppState>,
    login_name: &str,
    zitadel_user_id: Option<&str>,
    current_password: &str,
    new_password: &str,
) -> Result<CredentialChange, CredentialError> {
    check_new_password(new_password, current_password)?;

    let http = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|_| CredentialError::DirectoryUnavailable)?;
    let (api_url, admin_token) = directory_admin(state, &http)
        .await
        .ok_or(CredentialError::DirectoryUnavailable)?;
    let host = directory_external_domain().await;

    let verified = verify_directory_password(
        &http,
        &api_url,
        &admin_token,
        host.as_deref(),
        login_name,
        current_password,
    )
    .await?;
    let user_id = resolve_directory_user_id(
        &http,
        &api_url,
        &admin_token,
        host.as_deref(),
        verified.session_id.as_deref(),
        zitadel_user_id,
    )
    .await
    .ok_or(CredentialError::DirectoryUnavailable)?;

    // Mail first: its rollback is a plain "set the old secret again", so a
    // refusal from the directory can leave the login password untouched.
    let mailboxes = update_mailboxes(state, login_name, current_password, new_password).await?;

    match set_directory_password(state, &user_id, new_password).await {
        Some(status) if status.is_success() => {}
        Some(status) => {
            rollback_mailboxes(&mailboxes, current_password).await;
            warn!("Directory refused the password change for the verified account (HTTP {status})");
            return Err(if status == reqwest::StatusCode::BAD_REQUEST {
                CredentialError::DirectoryRefused
            } else {
                CredentialError::DirectoryUnavailable
            });
        }
        None => {
            rollback_mailboxes(&mailboxes, current_password).await;
            return Err(CredentialError::DirectoryUnavailable);
        }
    }

    if let Err(error) = persist_mailbox_rows(state, &mailboxes, new_password) {
        // The login password already changed; put it and the mailboxes back so
        // the person is not left with a half-applied change.
        rollback_mailboxes(&mailboxes, current_password).await;
        let _ = set_directory_password(state, &user_id, current_password).await;
        warn!("Could not persist the sealed mailbox password: {error}");
        return Err(CredentialError::Storage);
    }

    if let Err(error) = persist_local_hash(state, login_name, new_password) {
        // The two authoritative stores already agree; the local hash is a
        // fallback used by deployments without a directory. Log, do not undo.
        debug!("Local password hash not updated: {error}");
    }

    Ok(CredentialChange {
        directory_updated: true,
        mailboxes_updated: mailboxes.mailboxes_updated(),
        mailbox_rows_updated: mailboxes.rows_updated(),
        external_mailboxes_skipped: mailboxes.external_skipped(),
    })
}

/// The password rules this change enforces: the directory's minimum plus the
/// uppercase class the platform policy requires. Kept deliberately smaller than
/// the desktop prompt so an existing password is not rejected by this route
/// alone.
fn check_new_password(new_password: &str, current_password: &str) -> Result<(), CredentialError> {
    let length = new_password.chars().count();
    if length < 8 {
        return Err(CredentialError::PasswordTooShort);
    }
    if length > 128 {
        return Err(CredentialError::PasswordTooShort);
    }
    if !new_password.chars().any(char::is_uppercase) {
        return Err(CredentialError::PasswordNeedsUppercase);
    }
    if new_password == current_password {
        return Err(CredentialError::PasswordUnchanged);
    }
    Ok(())
}

#[derive(Debug, Default)]
struct VerifiedSession {
    session_id: Option<String>,
}

/// Check the current password with a Zitadel session. The caller is accepted
/// for the full address first, then for the bare username, matching the login
/// flow that Zitadel may have provisioned either form.
async fn verify_directory_password(
    http: &reqwest::Client,
    api_url: &str,
    admin_token: &str,
    host: Option<&str>,
    login_name: &str,
    current_password: &str,
) -> Result<VerifiedSession, CredentialError> {
    let username = login_name.split('@').next().unwrap_or(login_name);
    let candidates = if username == login_name {
        vec![login_name]
    } else {
        vec![login_name, username]
    };
    let mut saw_rejection = false;
    for candidate in candidates {
        let body = serde_json::json!({
            "checks": {
                "user": { "loginName": candidate },
                "password": { "password": current_password }
            }
        });
        let mut request = http
            .post(format!("{api_url}/v2/sessions"))
            .bearer_auth(admin_token)
            .json(&body);
        if let Some(host) = host {
            request = request.header("Host", host);
        }
        let response = request.send().await.map_err(|error| {
            warn!("Directory password check could not be sent: {error}");
            CredentialError::DirectoryUnavailable
        })?;
        if response.status().is_success() {
            let value: serde_json::Value = response.json().await.unwrap_or_default();
            let session_id = value
                .get("sessionId")
                .or_else(|| {
                    value
                        .get("details")
                        .and_then(|details| details.get("sessionId"))
                })
                .and_then(serde_json::Value::as_str)
                .map(str::to_string);
            return Ok(VerifiedSession { session_id });
        }
        if response.status() == reqwest::StatusCode::BAD_REQUEST {
            saw_rejection = true;
        }
    }
    if saw_rejection {
        Err(CredentialError::CurrentPasswordWrong)
    } else {
        Err(CredentialError::DirectoryUnavailable)
    }
}

/// Stable Zitadel id for the account that just proved its password.
async fn resolve_directory_user_id(
    http: &reqwest::Client,
    api_url: &str,
    admin_token: &str,
    host: Option<&str>,
    session_id: Option<&str>,
    session_user_id: Option<&str>,
) -> Option<String> {
    if let Some(session_id) = session_id {
        let mut request = http
            .get(format!("{api_url}/v2/sessions/{session_id}"))
            .bearer_auth(admin_token);
        if let Some(host) = host {
            request = request.header("Host", host);
        }
        if let Ok(response) = request.send().await {
            if response.status().is_success() {
                if let Ok(value) = response.json::<serde_json::Value>().await {
                    if let Some(id) = value
                        .get("session")
                        .and_then(|session| session.get("factors"))
                        .and_then(|factors| factors.get("user"))
                        .and_then(|user| user.get("id").or_else(|| user.get("userId")))
                        .and_then(serde_json::Value::as_str)
                    {
                        return Some(id.to_string());
                    }
                }
            }
        }
    }
    session_user_id
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(str::to_string)
}

/// Rewrite `users.password_hash` for deployments that sign in locally.
fn persist_local_hash(
    state: &Arc<AppState>,
    login_name: &str,
    new_password: &str,
) -> Result<(), String> {
    let mut conn = state.conn.get().map_err(|error| error.to_string())?;
    let hash = hash_password(new_password)?;
    diesel::sql_query(
        "UPDATE users SET password_hash = $1, updated_at = NOW() WHERE lower(email) = lower($2)",
    )
    .bind::<diesel::sql_types::Text, _>(&hash)
    .bind::<diesel::sql_types::Text, _>(login_name)
    .execute(&mut conn)
    .map_err(|error| error.to_string())?;
    Ok(())
}

fn hash_password(password: &str) -> Result<String, String> {
    use argon2::password_hash::{rand_core::OsRng, SaltString};
    use argon2::{Argon2, PasswordHasher};
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|hash| hash.to_string())
        .map_err(|error| format!("password hashing failed: {error}"))
}

#[cfg(test)]
mod tests {
    use super::{check_new_password, CredentialError};

    #[test]
    fn the_password_needs_eight_characters_and_an_uppercase_letter() {
        assert_eq!(
            check_new_password("short", "OldPass1$"),
            Err(CredentialError::PasswordTooShort)
        );
        assert_eq!(
            check_new_password("lowercase1$", "OldPass1$"),
            Err(CredentialError::PasswordNeedsUppercase)
        );
        assert_eq!(
            check_new_password("Testpass10$", "Testpass10$"),
            Err(CredentialError::PasswordUnchanged)
        );
        assert_eq!(check_new_password("Testpass10$", "Otherpass10$"), Ok(()));
    }
}
