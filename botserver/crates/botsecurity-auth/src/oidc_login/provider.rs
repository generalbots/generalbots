//! Provider endpoints and authorization-request construction for Cloud login.

use uuid::Uuid;

/// The two Cloud login identity providers (#4591/#4593).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OidcProvider {
    Google,
    Microsoft,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OidcProviderError {
    InvalidTenant,
    InvalidRequest,
}

impl OidcProvider {
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "google" => Some(Self::Google),
            "microsoft" => Some(Self::Microsoft),
            _ => None,
        }
    }

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Google => "google",
            Self::Microsoft => "microsoft",
        }
    }

    #[must_use]
    pub fn display_name(self) -> &'static str {
        match self {
            Self::Google => "Google",
            Self::Microsoft => "Microsoft",
        }
    }

    #[must_use]
    pub fn scopes(self) -> &'static str {
        match self {
            Self::Google | Self::Microsoft => "openid email profile",
        }
    }
}

/// Normalizes the Microsoft tenant setting. Google has no tenant.
pub fn normalize_tenant(
    provider: OidcProvider,
    raw: Option<&str>,
) -> Result<Option<String>, OidcProviderError> {
    let value = raw.map(str::trim).unwrap_or("");
    if provider == OidcProvider::Google {
        if !value.is_empty() {
            return Err(OidcProviderError::InvalidTenant);
        }
        return Ok(None);
    }
    if value.is_empty() || value.eq_ignore_ascii_case("common") {
        return Ok(Some("common".to_string()));
    }
    if value.len() > 64 || Uuid::parse_str(value).is_err() {
        return Err(OidcProviderError::InvalidTenant);
    }
    Ok(Some(value.to_ascii_lowercase()))
}

fn microsoft_base(tenant: &str) -> String {
    format!("https://login.microsoftonline.com/{tenant}")
}

#[must_use]
pub fn token_endpoint(provider: OidcProvider, tenant: Option<&str>) -> String {
    match provider {
        OidcProvider::Google => "https://oauth2.googleapis.com/token".to_string(),
        OidcProvider::Microsoft => {
            let normalized = normalize_tenant(provider, tenant)
                .ok()
                .flatten()
                .unwrap_or_else(|| "common".to_string());
            format!("{}/oauth2/v2.0/token", microsoft_base(&normalized))
        }
    }
}

pub fn jwks_endpoint(
    provider: OidcProvider,
    tenant: Option<&str>,
) -> Result<String, OidcProviderError> {
    match provider {
        OidcProvider::Google => Ok("https://www.googleapis.com/oauth2/v3/certs".to_string()),
        OidcProvider::Microsoft => {
            let normalized = normalize_tenant(provider, tenant)?
                .unwrap_or_else(|| "common".to_string());
            Ok(format!(
                "{}/discovery/v2.0/keys",
                microsoft_base(&normalized)
            ))
        }
    }
}

pub fn build_authorization_url(
    provider: OidcProvider,
    client_id: &str,
    redirect_uri: &str,
    tenant: Option<&str>,
    state: &str,
    nonce: &str,
    pkce_challenge: &str,
) -> Result<String, OidcProviderError> {
    if client_id.trim().is_empty()
        || redirect_uri.trim().is_empty()
        || state.is_empty()
        || nonce.is_empty()
        || pkce_challenge.is_empty()
    {
        return Err(OidcProviderError::InvalidRequest);
    }
    let endpoint = match provider {
        OidcProvider::Google => {
            "https://accounts.google.com/o/oauth2/v2/auth".to_string()
        }
        OidcProvider::Microsoft => {
            let normalized = normalize_tenant(provider, tenant)?
                .unwrap_or_else(|| "common".to_string());
            format!("{}/oauth2/v2.0/authorize", microsoft_base(&normalized))
        }
    };
    let mut url = url::Url::parse(&endpoint).map_err(|_| OidcProviderError::InvalidRequest)?;
    url.query_pairs_mut()
        .append_pair("client_id", client_id)
        .append_pair("redirect_uri", redirect_uri)
        .append_pair("response_type", "code")
        .append_pair("response_mode", "query")
        .append_pair("scope", provider.scopes())
        .append_pair("prompt", "select_account")
        .append_pair("state", state)
        .append_pair("nonce", nonce)
        .append_pair("code_challenge", pkce_challenge)
        .append_pair("code_challenge_method", "S256");
    Ok(url.to_string())
}
