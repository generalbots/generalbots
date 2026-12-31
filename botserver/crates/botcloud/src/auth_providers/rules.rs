use uuid::Uuid;

use super::model::{
    AuthProviderDraft, AuthProviderError, AuthProviderMetadata, LoginProvider,
    NormalizedAuthProvider, ProviderTestFailure, MAX_ALLOWED_DOMAINS, MAX_CLIENT_ID_LEN,
    MAX_CLIENT_SECRET_LEN, MAX_REDIRECT_URI_LEN,
};

pub fn normalize_client_id(raw: &str) -> Result<String, AuthProviderError> {
    if raw.chars().any(char::is_control) {
        return Err(AuthProviderError::invalid_code(
            "invalid_client_id",
            "The OAuth client id contains unsupported characters.",
        ));
    }
    let value = raw.trim();
    if value.is_empty() {
        return Err(AuthProviderError::invalid_code(
            "invalid_client_id",
            "The OAuth client id is required.",
        ));
    }
    if value.len() > MAX_CLIENT_ID_LEN {
        return Err(AuthProviderError::invalid_code(
            "invalid_client_id",
            "The OAuth client id is too long.",
        ));
    }
    if !value
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':'))
    {
        return Err(AuthProviderError::invalid_code(
            "invalid_client_id",
            "The OAuth client id contains unsupported characters.",
        ));
    }
    Ok(value.to_string())
}

pub fn normalize_microsoft_tenant(
    provider: LoginProvider,
    raw: Option<&str>,
) -> Result<Option<String>, AuthProviderError> {
    let value = raw.map(str::trim).unwrap_or("");
    if provider == LoginProvider::Google {
        if !value.is_empty() {
            return Err(AuthProviderError::invalid_code(
                "invalid_tenant",
                "A Microsoft tenant is only valid for the Microsoft provider.",
            ));
        }
        return Ok(None);
    }
    if value.is_empty() || value.eq_ignore_ascii_case("common") {
        return Ok(Some("common".to_string()));
    }
    if value.len() > 64 || Uuid::parse_str(value).is_err() {
        return Err(AuthProviderError::invalid_code(
            "invalid_tenant",
            "The Microsoft tenant must be `common` or a tenant UUID.",
        ));
    }
    Ok(Some(value.to_ascii_lowercase()))
}

fn valid_email_domain(domain: &str) -> bool {
    if domain.is_empty() || domain.len() > 253 || !domain.contains('.') {
        return false;
    }
    let labels: Vec<&str> = domain.split('.').collect();
    if labels.len() < 2 {
        return false;
    }
    labels.iter().all(|label| {
        !label.is_empty()
            && label.len() <= 63
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-')
    })
}

pub fn normalize_allowed_email_domains(
    raw: Option<Vec<String>>,
) -> Result<Vec<String>, AuthProviderError> {
    let Some(values) = raw else {
        return Ok(Vec::new());
    };
    if values.len() > MAX_ALLOWED_DOMAINS {
        return Err(AuthProviderError::invalid_code(
            "invalid_domain",
            "Too many allowed e-mail domains.",
        ));
    }
    let mut domains: Vec<String> = Vec::new();
    for raw_domain in values {
        let domain = raw_domain.trim().to_ascii_lowercase();
        if !valid_email_domain(&domain) {
            return Err(AuthProviderError::invalid_code(
                "invalid_domain",
                "Each allowed e-mail domain must be a valid bare domain name.",
            ));
        }
        if !domains.iter().any(|existing| existing == &domain) {
            domains.push(domain);
        }
    }
    Ok(domains)
}

pub fn normalize_redirect_uri(raw: &str) -> Result<String, AuthProviderError> {
    let value = raw.trim();
    if value.is_empty() {
        return Err(AuthProviderError::invalid_code(
            "invalid_redirect_uri",
            "The OAuth redirect URI is required.",
        ));
    }
    if value.len() > MAX_REDIRECT_URI_LEN
        || value
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || c == '#' || c == '\\')
    {
        return Err(AuthProviderError::invalid_code(
            "invalid_redirect_uri",
            "The OAuth redirect URI is malformed.",
        ));
    }
    let parsed = url::Url::parse(value).map_err(|_| {
        AuthProviderError::invalid_code(
            "invalid_redirect_uri",
            "The OAuth redirect URI must be an absolute URL.",
        )
    })?;
    let scheme = parsed.scheme();
    if scheme != "https" && scheme != "http" {
        return Err(AuthProviderError::invalid_code(
            "invalid_redirect_uri",
            "The OAuth redirect URI must use http(s).",
        ));
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(AuthProviderError::invalid_code(
            "invalid_redirect_uri",
            "The OAuth redirect URI must not carry credentials.",
        ));
    }
    if parsed.fragment().is_some() {
        return Err(AuthProviderError::invalid_code(
            "invalid_redirect_uri",
            "The OAuth redirect URI must not carry a fragment.",
        ));
    }
    let host = parsed.host_str().ok_or_else(|| {
        AuthProviderError::invalid_code(
            "invalid_redirect_uri",
            "The OAuth redirect URI needs a host.",
        )
    })?;
    if host.is_empty() || host.contains('*') {
        return Err(AuthProviderError::invalid_code(
            "invalid_redirect_uri",
            "The OAuth redirect URI host is unsafe.",
        ));
    }
    if scheme == "http" && !matches!(host, "localhost" | "127.0.0.1" | "::1") {
        return Err(AuthProviderError::invalid_code(
            "invalid_redirect_uri",
            "The OAuth redirect URI must use https outside a loopback host.",
        ));
    }
    Ok(parsed.to_string())
}

pub fn validate_client_secret(raw: &str) -> Result<(), AuthProviderError> {
    if raw.trim().is_empty() {
        return Err(AuthProviderError::invalid_code(
            "invalid_client_secret",
            "The OAuth client secret is required.",
        ));
    }
    if raw.len() > MAX_CLIENT_SECRET_LEN {
        return Err(AuthProviderError::invalid_code(
            "invalid_client_secret",
            "The OAuth client secret is too long.",
        ));
    }
    if raw.chars().any(|c| c.is_control()) {
        return Err(AuthProviderError::invalid_code(
            "invalid_client_secret",
            "The OAuth client secret contains control characters.",
        ));
    }
    Ok(())
}

pub fn normalize_auth_provider(
    provider: LoginProvider,
    draft: &AuthProviderDraft,
    existing_enabled: bool,
) -> Result<NormalizedAuthProvider, AuthProviderError> {
    let client_id = normalize_client_id(&draft.client_id)?;
    let microsoft_tenant =
        normalize_microsoft_tenant(provider, draft.microsoft_tenant.as_deref())?;
    let allowed_email_domains =
        normalize_allowed_email_domains(draft.allowed_email_domains.clone())?;
    let redirect_uri = normalize_redirect_uri(&draft.redirect_uri)?;
    Ok(NormalizedAuthProvider {
        provider,
        enabled: draft.enabled.unwrap_or(existing_enabled),
        client_id,
        microsoft_tenant,
        allowed_email_domains,
        redirect_uri,
    })
}

pub fn discovery_url(
    provider: LoginProvider,
    tenant: Option<&str>,
) -> Result<String, AuthProviderError> {
    match provider {
        LoginProvider::Google => {
            Ok("https://accounts.google.com/.well-known/openid-configuration".to_string())
        }
        LoginProvider::Microsoft => {
            let normalized = normalize_microsoft_tenant(provider, tenant)?
                .unwrap_or_else(|| "common".to_string());
            Ok(format!(
                "https://login.microsoftonline.com/{normalized}/v2.0/.well-known/openid-configuration"
            ))
        }
    }
}

#[must_use]
pub fn metadata_configuration_usable(meta: &AuthProviderMetadata) -> bool {
    normalize_client_id(&meta.client_id).is_ok()
        && normalize_redirect_uri(&meta.redirect_uri).is_ok()
        && normalize_microsoft_tenant(meta.provider, meta.microsoft_tenant.as_deref()).is_ok()
        && normalize_allowed_email_domains(Some(meta.allowed_email_domains.clone())).is_ok()
}

#[must_use]
pub fn provider_is_usable(meta: &AuthProviderMetadata, secret_configured: bool) -> bool {
    meta.enabled && secret_configured && metadata_configuration_usable(meta)
}

pub fn preflight_provider_test(
    meta: &AuthProviderMetadata,
    secret_configured: bool,
) -> Result<String, ProviderTestFailure> {
    if meta.client_id.trim().is_empty() {
        return Err(ProviderTestFailure {
            status: "missing_client_id",
            message: "Configure an OAuth client id before testing.".to_string(),
        });
    }
    if normalize_client_id(&meta.client_id).is_err() {
        return Err(ProviderTestFailure {
            status: "invalid_configuration",
            message: "The OAuth client id is invalid.".to_string(),
        });
    }
    if meta.redirect_uri.trim().is_empty() {
        return Err(ProviderTestFailure {
            status: "missing_redirect_uri",
            message: "Configure an OAuth redirect URI before testing.".to_string(),
        });
    }
    if normalize_redirect_uri(&meta.redirect_uri).is_err() {
        return Err(ProviderTestFailure {
            status: "invalid_configuration",
            message: "The OAuth redirect URI is invalid.".to_string(),
        });
    }
    if normalize_microsoft_tenant(meta.provider, meta.microsoft_tenant.as_deref()).is_err()
        || normalize_allowed_email_domains(Some(meta.allowed_email_domains.clone())).is_err()
    {
        return Err(ProviderTestFailure {
            status: "invalid_configuration",
            message: "The provider configuration is invalid.".to_string(),
        });
    }
    if !secret_configured {
        return Err(ProviderTestFailure {
            status: "missing_secret",
            message: "Store an OAuth client secret in Vault before testing.".to_string(),
        });
    }
    discovery_url(meta.provider, meta.microsoft_tenant.as_deref()).map_err(|_| ProviderTestFailure {
        status: "invalid_configuration",
        message: "The provider discovery URL is invalid.".to_string(),
    })
}
