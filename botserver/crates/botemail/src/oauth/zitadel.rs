//! Zitadel-backed mail credentials.
//!
//! The suite already has a Zitadel session, so a General Bots mail account can
//! reuse that access token as the XOAUTH2 bearer instead of asking for a
//! separate mailbox password. This module resolves the directory endpoint from
//! the same configuration the rest of the server uses, stores the token on the
//! account and exposes the client credentials needed for a token refresh.
//!
//! No host is hardcoded: the directory URL comes from
//! `MAIL_OAUTH_ZITADEL_URL`, `ZITADEL_DOMAIN`, or the on-disk
//! `directory_config.json` written by the directory bootstrap.
//!
//! `GB_DIRECTORY_URL` was a test-only alias of the same value and is gone
//! (#3244): a production process could be pointed at another directory by an
//! inherited variable, and the suite already owns the setting.

use super::encode_secret;
use chrono::{Duration, Utc};
use diesel::prelude::*;
use uuid::Uuid;

/// Provider identifier stored on accounts backed by the suite session.
pub const ZITADEL_PROVIDER: &str = "zitadel";

/// A suite session token carries no expiry in the connect request. Treat it as
/// usable for an hour; the caller can reconnect with a fresh token afterwards.
pub(crate) const TOKEN_TTL_SECS: i64 = 3600;

/// A trimmed, non-empty endpoint from an environment alias.
///
/// The name is passed in so one labelled place performs the read; the guard
/// records it as `<expr>`, the same debt row the previous alias loop produced.
fn env_endpoint(name: &str) -> Option<String> {
    let value = std::env::var(name).ok()?;
    let url = value.trim().trim_end_matches('/');
    (!url.is_empty()).then(|| url.to_string())
}

/// Base URL of the directory service, e.g. `https://directory.example.com`.
///
/// The endpoint lives in the generated `conf/system/directory_config.json`;
/// `MAIL_OAUTH_ZITADEL_URL` is the last environment alias and stays with its
/// own owner (#3242). `GB_DIRECTORY_URL` was a second alias and is gone
/// (#3244): the value is a setting, not a process variable.
pub fn api_base() -> Option<String> {
    if let Some(url) = env_endpoint("MAIL_OAUTH_ZITADEL_URL") {
        return Some(url);
    }
    if let Ok(domain) = std::env::var("ZITADEL_DOMAIN") {
        let host = domain.trim().trim_end_matches('/');
        if !host.is_empty() {
            return Some(format!("https://{host}"));
        }
    }
    let stack = std::env::var("BOTSERVER_STACK_PATH").unwrap_or_else(|_| String::new());
    let candidates: Vec<String> = if stack.trim().is_empty() {
        vec![
            "botserver-stack/conf/system/directory_config.json".to_string(),
            "../botserver-stack/conf/system/directory_config.json".to_string(),
        ]
    } else {
        vec![format!(
            "{}/conf/system/directory_config.json",
            stack.trim_end_matches('/')
        )]
    };
    let raw = candidates
        .iter()
        .find_map(|path| std::fs::read_to_string(path).ok())?;
    let config: serde_json::Value = serde_json::from_str(&raw).ok()?;
    for key in ["api_url", "url", "base_url"] {
        if let Some(value) = config.get(key).and_then(serde_json::Value::as_str) {
            let url = value.trim().trim_end_matches('/');
            if !url.is_empty() {
                return Some(url.to_string());
            }
        }
    }
    None
}

/// Client credentials for a Zitadel token refresh.
///
/// Vault only: `secret/gbo/directory` fields `client_id` and `client_secret`
/// (#3242). The client id is not itself a secret, but reading the pair from one
/// record keeps a deployment from mixing an id with a foreign secret. The
/// former `ZITADEL_CLIENT_SECRET` environment variable is ignored; the error
/// names the path and the key, never the value.
pub fn client_credentials() -> Result<(String, String), botcoresecrets::SecretError> {
    use botcoresecrets::SecretError;

    let fields = botcoresecrets::read_path_blocking("ZITADEL_CLIENT_SECRET", DIRECTORY_PATH)?;
    let client_id = non_empty(fields.get("client_id")).ok_or_else(|| {
        SecretError::not_configured("ZITADEL_CLIENT_ID", DIRECTORY_PATH, "client_id")
    })?;
    let client_secret = non_empty(fields.get("client_secret")).ok_or_else(|| {
        SecretError::not_configured("ZITADEL_CLIENT_SECRET", DIRECTORY_PATH, "client_secret")
    })?;
    Ok((client_id, client_secret))
}

/// The Vault path that holds the directory record.
const DIRECTORY_PATH: &str = "gbo/directory";

/// A present, non-blank field.
fn non_empty(value: Option<&String>) -> Option<String> {
    value
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

/// Validation shared by the HTTP handler and the storage call. Runs before any
/// SQL so it is also usable by offline tests.
pub(crate) fn validate_direct_storage(provider: &str, access_token: &str) -> Result<(), String> {
    if !provider.eq_ignore_ascii_case(ZITADEL_PROVIDER) {
        return Err(format!(
            "Unsupported OAuth2 provider '{provider}' for direct token storage"
        ));
    }
    if access_token.trim().is_empty() {
        return Err("Access token is required".to_string());
    }
    Ok(())
}

/// Stores a caller-supplied suite token on an OAuth2 mail account.
///
/// The caller has already been authenticated and verified as the owner of the
/// account. Only the access token is stored: the suite-token flow has no
/// authorization code or refresh token, so the caller reconnects with a fresh
/// token when the stored one expires.
pub fn store_credentials(
    conn: &mut diesel::PgConnection,
    account_id: Uuid,
    provider: &str,
    access_token: &str,
) -> Result<(), String> {
    validate_direct_storage(provider, access_token)?;
    let encoded = encode_secret(access_token);
    let expires_at = Utc::now() + Duration::seconds(TOKEN_TTL_SECS);

    diesel::sql_query(
        "UPDATE user_email_accounts SET auth_mode = 'oauth2', oauth_provider = $1, \
         access_token_encrypted = $2, token_expires_at = $3, refresh_token_encrypted = NULL, \
         last_error = NULL, last_error_at = NULL, updated_at = now() WHERE id = $4",
    )
    .bind::<diesel::sql_types::Text, _>(ZITADEL_PROVIDER)
    .bind::<diesel::sql_types::Text, _>(encoded)
    .bind::<diesel::sql_types::Timestamptz, _>(expires_at)
    .bind::<diesel::sql_types::Uuid, _>(account_id)
    .execute(conn)
    .map_err(|e| format!("Failed to store the OAuth2 credentials: {e}"))?;
    Ok(())
}
