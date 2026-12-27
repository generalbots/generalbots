//! Destination, public-query and error helpers for the OIDC login redirects.

use super::*;
use serde::Deserialize;

use axum::http::HeaderMap;

use botsecurity_auth::oidc_login::OidcTokenError;

const MAX_QUERY_VALUE_LEN: usize = 512;

#[derive(Debug, Default, Deserialize)]
pub(crate) struct OidcStartQuery {
    #[serde(default)]
    pub redirect: Option<String>,
    #[serde(default)]
    pub return_to: Option<String>,
    #[serde(default)]
    pub provider: Option<String>,
    #[serde(default)]
    pub offer: Option<String>,
    #[serde(default)]
    pub plan: Option<String>,
    #[serde(default)]
    pub template: Option<String>,
    #[serde(default)]
    pub locale: Option<String>,
    #[serde(default)]
    pub embedded: Option<String>,
    #[serde(rename = "authRequestID", default)]
    pub auth_request_id: Option<String>,
    #[serde(rename = "authRequest", default)]
    pub auth_request: Option<String>,
    #[serde(rename = "ref", default)]
    pub referrer: Option<String>,
    #[serde(default)]
    pub campaign: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub app: Option<String>,
}

impl OidcStartQuery {
    pub(crate) fn redirect_after(&self) -> Option<String> {
        self.redirect
            .as_deref()
            .or(self.return_to.as_deref())
            .and_then(sanitize_relative_path)
    }

    pub(crate) fn public_query(&self) -> Vec<(String, String)> {
        let candidates = [
            ("provider", self.provider.as_deref()),
            ("offer", self.offer.as_deref()),
            ("plan", self.plan.as_deref()),
            ("template", self.template.as_deref()),
            ("locale", self.locale.as_deref()),
            ("embedded", self.embedded.as_deref()),
            ("authRequestID", self.auth_request_id.as_deref()),
            ("authRequest", self.auth_request.as_deref()),
            ("ref", self.referrer.as_deref()),
            ("campaign", self.campaign.as_deref()),
            ("source", self.source.as_deref()),
            ("app", self.app.as_deref()),
        ];
        candidates
            .into_iter()
            .filter_map(|(key, raw)| {
                let value = sanitize_query_value(raw?)?;
                Some((key.to_string(), value))
            })
            .collect()
    }
}

/// Only same-origin relative return paths are stored in the signed state.
pub(crate) fn sanitize_relative_path(raw: &str) -> Option<String> {
    if raw.is_empty()
        || raw.len() > MAX_QUERY_VALUE_LEN
        || !raw.starts_with('/')
        || raw.starts_with("//")
        || raw.starts_with("/\\")
        || raw.chars().any(|c| c.is_control() || c == '\\')
    {
        return None;
    }
    Some(raw.to_string())
}

fn sanitize_query_value(raw: &str) -> Option<String> {
    if raw.is_empty()
        || raw.len() > MAX_QUERY_VALUE_LEN
        || raw.chars().any(|c| c.is_control() || c == '\\')
    {
        return None;
    }
    Some(raw.to_string())
}

/// Appends the preserved public query keys without replacing an existing key.
pub(crate) fn append_public_query(
    mut target: url::Url,
    public_query: &[(String, String)],
) -> url::Url {
    for (key, value) in public_query {
        if target
            .query_pairs()
            .any(|(existing, _)| existing.as_ref() == key.as_str())
        {
            continue;
        }
        target.query_pairs_mut().append_pair(key, value);
    }
    target
}

fn parse_base(raw: &str) -> Option<url::Url> {
    let parsed = url::Url::parse(raw.trim()).ok()?;
    if parsed.scheme() != "https" && parsed.scheme() != "http" {
        return None;
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return None;
    }
    Some(parsed)
}

/// Computes the clean post-login destination from the signed state, the
/// caller's workspace URL and the configured Cloud base URL.
pub(crate) fn build_destination(
    redirect_after: Option<&str>,
    public_query: &[(String, String)],
    workspace_url: Option<&str>,
    base_url: &str,
    request_origin_value: &str,
) -> Option<url::Url> {
    let base = workspace_url
        .and_then(parse_base)
        .or_else(|| parse_base(base_url))
        .or_else(|| parse_base(request_origin_value))?;
    let mut target = match redirect_after.and_then(sanitize_relative_path) {
        Some(path) => base.join(&path).ok()?,
        None if workspace_url.is_some() => base,
        None => base.join("/dashboard").ok()?,
    };
    if target.scheme() != "https" && target.scheme() != "http" {
        return None;
    }
    if !target.username().is_empty() || target.password().is_some() {
        return None;
    }
    target.set_fragment(None);
    Some(append_public_query(target, public_query))
}

/// True when the session cookie set by this response authenticates the target
/// host: either both hosts share the configured SSO cookie domain, or the
/// target is the same host (ports do not scope cookies).
pub(crate) fn cookie_authenticates_target(headers: &HeaderMap, target: &url::Url) -> bool {
    let request_host_value = botsecurity_auth::sso_cookie::request_host(headers);
    let target_host = target.host_str().map(|host| host.to_ascii_lowercase());
    let Some(target_host) = target_host else {
        return false;
    };
    if request_host_value.as_deref() == Some(target_host.as_str()) {
        return true;
    }
    botsecurity_auth::sso_cookie::sso_cookie_domain_for_host(request_host_value.as_deref())
        .is_some()
        && botsecurity_auth::sso_cookie::sso_cookie_domain_for_host(Some(&target_host)).is_some()
}

/// Login error redirect carrying only a fixed error code and safe public query.
pub(crate) fn login_error_redirect(
    code: &str,
    public_query: &[(String, String)],
) -> String {
    let mut serializer = url::form_urlencoded::Serializer::new(String::new());
    serializer.append_pair("oauth_error", code);
    for (key, value) in public_query {
        serializer.append_pair(key, value);
    }
    format!("/login?{}", serializer.finish())
}

pub(crate) fn token_error_code(error: OidcTokenError) -> &'static str {
    match error {
        OidcTokenError::EmailUnverified | OidcTokenError::EmailInvalid => "email_unverified",
        OidcTokenError::DomainNotAllowed | OidcTokenError::TenantMismatch => {
            "tenant_not_allowed"
        }
        _ => "invalid_token",
    }
}
