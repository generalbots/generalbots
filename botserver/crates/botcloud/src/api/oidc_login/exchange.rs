//! Bounded authorization-code exchange. Codes, tokens and secrets never leave
//! memory and are never logged or placed in URLs.

use super::*;

use botsecurity_auth::oidc_login::{token_endpoint, OidcProvider};

const MAX_RESPONSE_BYTES: u64 = 262_144;
const MAX_ID_TOKEN_LEN: usize = 16_384;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExchangeError {
    Unavailable,
    Rejected,
    InvalidResponse,
    MissingIdToken,
}

impl ExchangeError {
    pub(crate) fn as_code(self) -> &'static str {
        match self {
            Self::Unavailable => "token_exchange_unavailable",
            Self::Rejected => "token_exchange_rejected",
            Self::InvalidResponse => "token_exchange_invalid_response",
            Self::MissingIdToken => "missing_id_token",
        }
    }
}

pub(crate) async fn exchange_code(
    client: &reqwest::Client,
    provider: OidcProvider,
    tenant: Option<&str>,
    client_id: &str,
    client_secret: &str,
    redirect_uri: &str,
    code: &str,
    pkce_verifier: &str,
) -> Result<String, ExchangeError> {
    let endpoint = token_endpoint(provider, tenant);
    let response = client
        .post(endpoint)
        .form(&[
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", redirect_uri),
            ("client_id", client_id),
            ("client_secret", client_secret),
            ("code_verifier", pkce_verifier),
        ])
        .send()
        .await
        .map_err(|_| ExchangeError::Unavailable)?;
    let status = response.status();
    if !status.is_success() {
        tracing::warn!(
            "OIDC token exchange for {} rejected with HTTP {}",
            provider.as_str(),
            status.as_u16()
        );
        return Err(ExchangeError::Rejected);
    }
    if response
        .content_length()
        .is_some_and(|length| length > MAX_RESPONSE_BYTES)
    {
        return Err(ExchangeError::InvalidResponse);
    }
    let bytes = response
        .bytes()
        .await
        .map_err(|_| ExchangeError::Unavailable)?;
    if bytes.len() as u64 > MAX_RESPONSE_BYTES {
        return Err(ExchangeError::InvalidResponse);
    }
    let body: serde_json::Value =
        serde_json::from_slice(&bytes).map_err(|_| ExchangeError::InvalidResponse)?;
    let id_token = body
        .get("id_token")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty() && value.len() <= MAX_ID_TOKEN_LEN)
        .ok_or(ExchangeError::MissingIdToken)?;
    Ok(id_token.to_string())
}
