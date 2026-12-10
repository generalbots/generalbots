//! Stalwart management API: setting a mailbox principal's password.
//!
//! The product keeps the mailbox secret twice (INFRA.md, "Mailbox credentials"):
//! in `user_email_accounts.password_encrypted` and as a hash on the Stalwart
//! principal. Changing the product password has to move both, or mail starts
//! failing with `AUTHENTICATIONFAILED` while the web login still works.
//!
//! The pinned Stalwart release authenticates the management API in two steps:
//! the fallback administrator exchanges its credentials for an authorization
//! code at `/api/oauth`, the code becomes an access token at `/auth/token`, and
//! the token authorizes `PATCH /api/principal/<url-encoded-email>`. Item writes
//! are not accepted with the administrator's Basic credentials alone, which is
//! why the token is requested for every change.
//!
//! Credentials are resolved at runtime, never compiled in: environment first,
//! then Vault `secret/gbo/email`, then the generated stack files
//! (`conf/email/admin.secret`, `admin_secret.txt`) that a single-host install
//! writes. No value is ever logged — only the URL and the HTTP status.

use std::path::{Path, PathBuf};
use std::time::Duration;

/// Environment override for the management API base URL.
pub const ADMIN_URL_ENV: &str = "STALWART_ADMIN_URL";
/// Environment override for the fallback administrator name.
pub const ADMIN_USER_ENV: &str = "STALWART_ADMIN_USER";
/// Environment override for the fallback administrator secret.
pub const ADMIN_SECRET_ENV: &str = "STALWART_ADMIN_SECRET";

/// Vault path shared with the rest of the mail configuration.
const EMAIL_SECRET_PATH: &str = "gbo/email";

/// Fields the operator writes into `secret/gbo/email` for this module.
const VAULT_URL: &str = "stalwart_admin_url";
const VAULT_USER: &str = "stalwart_admin_user";
const VAULT_SECRET: &str = "stalwart_admin_secret";

const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);

/// Why a principal could not be changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MailAdminError {
    /// No URL/secret is configured anywhere; the caller cannot try the API.
    NotConfigured(String),
    /// The API could not be reached (DNS, connection, TLS, timeout).
    Unreachable(String),
    /// The management API rejected the administrator credential.
    Unauthorized,
    /// The principal named by the mailbox no longer exists in the mail store.
    PrincipalNotFound,
    /// The API answered with an unexpected status or payload.
    Refused(String),
}

impl MailAdminError {
    /// One sentence for the operator log; never contains a secret.
    pub fn detail(&self) -> String {
        match self {
            Self::NotConfigured(reason) => {
                format!("the Stalwart administrator is not configured: {reason}")
            }
            Self::Unreachable(reason) => {
                format!("the Stalwart management API is unreachable: {reason}")
            }
            Self::Unauthorized => "the Stalwart administrator credential was rejected".to_string(),
            Self::PrincipalNotFound => "the Stalwart principal does not exist".to_string(),
            Self::Refused(reason) => {
                format!("the Stalwart management API refused the change: {reason}")
            }
        }
    }
}

/// Access to one Stalwart management API.
#[derive(Clone)]
pub struct StalwartAdmin {
    base_url: String,
    user: String,
    secret: String,
}

impl StalwartAdmin {
    /// Resolve the administrator from environment, Vault or the stack files.
    ///
    /// Returns `NotConfigured` with the reason every source was empty, so a
    /// deployment that never wrote the secret fails with an actionable log line
    /// instead of an opaque 500.
    pub async fn resolve() -> Result<Self, MailAdminError> {
        let stack = botcore::shared::utils::get_stack_path();
        let mut reasons = Vec::new();

        let mut base_url = std::env::var(ADMIN_URL_ENV)
            .ok()
            .map(|value| value.trim().trim_end_matches('/').to_string())
            .filter(|value| !value.is_empty());
        let mut user = std::env::var(ADMIN_USER_ENV)
            .ok()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty());
        let mut secret = std::env::var(ADMIN_SECRET_ENV)
            .ok()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty());

        if base_url.is_none() || user.is_none() || secret.is_none() {
            match botcoresecrets::manager::SecretsManager::get() {
                Ok(manager) => match manager.get_secret(EMAIL_SECRET_PATH).await {
                    Ok(values) => {
                        if base_url.is_none() {
                            base_url = field(&values, VAULT_URL);
                        }
                        if user.is_none() {
                            user = field(&values, VAULT_USER);
                        }
                        if secret.is_none() {
                            secret = field(&values, VAULT_SECRET);
                        }
                        if base_url.is_none() {
                            reasons.push(format!(
                                "{VAULT_URL} is missing from Vault {EMAIL_SECRET_PATH}"
                            ));
                        }
                        if secret.is_none() {
                            reasons.push(format!(
                                "{VAULT_SECRET} is missing from Vault {EMAIL_SECRET_PATH}"
                            ));
                        }
                    }
                    Err(error) => {
                        reasons.push(format!("Vault {EMAIL_SECRET_PATH} is unavailable: {error}"))
                    }
                },
                Err(error) => reasons.push(format!("the secrets manager is unavailable: {error}")),
            }
        }

        if secret.is_none() {
            match read_generated_secret(&stack) {
                Some((generated, path)) => {
                    secret = Some(generated);
                    reasons.push(format!(
                        "using the generated administrator secret at {}",
                        path.display()
                    ));
                }
                None => reasons.push("no conf/email/admin.secret or admin_secret.txt".to_string()),
            }
        }

        if base_url.is_none() {
            base_url = topology_admin_url(&stack);
            if base_url.is_none() {
                reasons.push("no STALWART_ADMIN_URL, Vault or topology mail.admin_url".to_string());
            }
        }

        match (base_url, secret) {
            (Some(base_url), Some(secret)) => Ok(Self {
                base_url,
                user: user.unwrap_or_else(|| "admin".to_string()),
                secret,
            }),
            _ => Err(MailAdminError::NotConfigured(reasons.join("; "))),
        }
    }

    /// Base URL this client talks to (safe to log).
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// Exchange the fallback administrator credentials for a webadmin token.
    async fn access_token(&self, client: &reqwest::Client) -> Result<String, MailAdminError> {
        let code_response = client
            .post(format!("{}/api/oauth", self.base_url))
            .basic_auth(&self.user, Some(&self.secret))
            .json(&serde_json::json!({
                "type": "code",
                "client_id": "webadmin",
                "redirect_uri": "stalwart://auth",
                "nonce": uuid::Uuid::new_v4().simple().to_string(),
            }))
            .send()
            .await
            .map_err(|error| MailAdminError::Unreachable(transport(&error)))?;

        let status = code_response.status();
        if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
            return Err(MailAdminError::Unauthorized);
        }
        if !status.is_success() {
            return Err(MailAdminError::Refused(format!(
                "HTTP {status} for POST /api/oauth"
            )));
        }
        let body: serde_json::Value = code_response.json().await.map_err(|error| {
            MailAdminError::Refused(format!("POST /api/oauth answered no JSON: {error}"))
        })?;
        let code = body
            .get("data")
            .and_then(|data| data.get("code"))
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| {
                MailAdminError::Refused("POST /api/oauth carried no data.code".to_string())
            })?;

        let token_response = client
            .post(format!("{}/auth/token", self.base_url))
            .form(&[
                ("grant_type", "authorization_code"),
                ("code", code),
                ("client_id", "webadmin"),
                ("redirect_uri", "stalwart://auth"),
            ])
            .send()
            .await
            .map_err(|error| MailAdminError::Unreachable(transport(&error)))?;
        let status = token_response.status();
        if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
            return Err(MailAdminError::Unauthorized);
        }
        if !status.is_success() {
            return Err(MailAdminError::Refused(format!(
                "HTTP {status} for POST /auth/token"
            )));
        }
        let body: serde_json::Value = token_response.json().await.map_err(|error| {
            MailAdminError::Refused(format!("POST /auth/token answered no JSON: {error}"))
        })?;
        body.get("access_token")
            .and_then(serde_json::Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| {
                MailAdminError::Refused("POST /auth/token carried no access_token".to_string())
            })
    }

    /// Set the password hash of one principal, addressed by its e-mail.
    ///
    /// The principal is looked up by address because the API's item routes take
    /// the principal name, not its numeric id (INFRA.md).
    pub async fn set_principal_secret(
        &self,
        address: &str,
        password: &str,
    ) -> Result<(), MailAdminError> {
        if address.trim().is_empty() {
            return Err(MailAdminError::Refused(
                "empty principal address".to_string(),
            ));
        }
        if password.is_empty() {
            return Err(MailAdminError::Refused(
                "refusing to write an empty mailbox password".to_string(),
            ));
        }
        let client = reqwest::Client::builder()
            .danger_accept_invalid_certs(true)
            .timeout(REQUEST_TIMEOUT)
            .build()
            .map_err(|error| {
                MailAdminError::Unreachable(format!("cannot build the HTTP client: {error}"))
            })?;
        let token = self.access_token(&client).await?;
        let url = format!(
            "{}/api/principal/{}",
            self.base_url,
            percent_encode(address)
        );
        let response = client
            .patch(&url)
            .bearer_auth(token)
            .json(&serde_json::json!([
                { "action": "set", "field": "secrets", "value": password }
            ]))
            .send()
            .await
            .map_err(|error| MailAdminError::Unreachable(transport(&error)))?;
        let status = response.status();
        if status == reqwest::StatusCode::NOT_FOUND {
            return Err(MailAdminError::PrincipalNotFound);
        }
        if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
            return Err(MailAdminError::Unauthorized);
        }
        if !status.is_success() {
            return Err(MailAdminError::Refused(format!(
                "HTTP {status} for PATCH /api/principal"
            )));
        }
        // Stalwart answers 200 with `{"error":"notFound"}` for a missing item.
        let body = response.text().await.map_err(|error| {
            MailAdminError::Refused(format!("cannot read the PATCH answer: {error}"))
        })?;
        let value: serde_json::Value = serde_json::from_str(&body)
            .map_err(|error| MailAdminError::Refused(format!("PATCH answered no JSON: {error}")))?;
        match value.get("error").and_then(serde_json::Value::as_str) {
            Some("notFound") => Err(MailAdminError::PrincipalNotFound),
            Some(other) => Err(MailAdminError::Refused(format!("error {other}"))),
            None => Ok(()),
        }
    }
}

fn field(values: &std::collections::HashMap<String, String>, key: &str) -> Option<String> {
    values
        .get(key)
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

/// First non-empty, non-comment line of a generated secret file.
fn read_generated_secret(stack: &str) -> Option<(String, PathBuf)> {
    for name in ["admin.secret", "admin_secret.txt"] {
        let path = Path::new(stack).join("conf").join("email").join(name);
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(_) => continue,
        };
        if let Some(value) = text
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty() && !line.starts_with('#'))
        {
            return Some((value.to_string(), path));
        }
    }
    None
}

/// `mail.admin_url` from the generated topology, when a stack wrote one.
fn topology_admin_url(stack: &str) -> Option<String> {
    let raw = std::fs::read_to_string(Path::new(stack).join("conf").join("topology.json")).ok()?;
    let value: serde_json::Value = serde_json::from_str(&raw).ok()?;
    value
        .get("mail")
        .and_then(|mail| mail.get("admin_url"))
        .and_then(serde_json::Value::as_str)
        .map(|url| url.trim().trim_end_matches('/').to_string())
        .filter(|url| !url.is_empty())
}

fn transport(error: &reqwest::Error) -> String {
    if error.is_timeout() {
        "the request timed out".to_string()
    } else if error.is_connect() {
        "connection refused or no listener".to_string()
    } else {
        error.to_string()
    }
}

/// Percent-encode a principal address for a path segment (`@` is not allowed).
pub fn percent_encode(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        let unreserved = byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~');
        if unreserved {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use super::percent_encode;

    #[test]
    fn principal_addresses_are_encoded_for_the_item_route() {
        assert_eq!(percent_encode("jane@example.org"), "jane%40example.org");
        assert_eq!(
            percent_encode("a.b+tag@example.org"),
            "a.b%2Btag%40example.org"
        );
    }
}
