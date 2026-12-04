//! HTTP targets: the strict synchronous policy, the guarded probe and the
//! redirect policy shared by every connector client (#3177).

use super::{ProbeFailure, TargetRejection};
use botsecurity_core::validation::{
    fetch_user_url, validate_url_ssrf_strict, FetchPolicy, SsrfError, SsrfErrorKind,
};
use serde_json::Value;
use std::time::Duration;
use url::Url;

/// Redirect hops followed by the blocking connector client before it stops.
const MAX_REDIRECTS: usize = 5;

/// Overall budget for one connector HTTP probe.
const PROBE_TIMEOUT: Duration = Duration::from_secs(10);

/// A connector HTTP probe never needs the body: read at most this many bytes.
const PROBE_MAX_BYTES: usize = 64 * 1024;

/// Maps a shared-guard rejection to the connector vocabulary. The shared
/// message is generic, but its kind is explicit, which lets callers answer
/// `unexpected-port` instead of a misleading address error.
fn map_ssrf_error(error: &SsrfError) -> TargetRejection {
    match error.kind() {
        SsrfErrorKind::UnsupportedScheme
        | SsrfErrorKind::CredentialsInUrl
        | SsrfErrorKind::MissingHost
        | SsrfErrorKind::ObfuscatedAddress
        | SsrfErrorKind::TooLarge => TargetRejection::InvalidTarget,
        SsrfErrorKind::BlockedPort => TargetRejection::UnexpectedPort,
        _ => TargetRejection::NonGlobalAddress,
    }
}

/// Synchronous policy check for one HTTP target (no DNS). This is the function
/// the create, test and sync paths all call before a request is built.
pub fn validate_http_target(raw: &str) -> Result<Url, TargetRejection> {
    match validate_url_ssrf_strict(raw.trim()) {
        Ok(url) => Ok(url),
        Err(error) => {
            let rejection = map_ssrf_error(&error);
            log::warn!(
                "connector target refused ({}): {}",
                error.kind().as_str(),
                error.detail()
            );
            Err(rejection)
        }
    }
}

/// Guarded HTTP probe: strict validation first (so a refused target never
/// touches the network), then the shared fetch loop, which re-validates every
/// redirect hop and the connected peer.
pub async fn probe_http_target(url: &str) -> Result<u16, ProbeFailure> {
    let url = validate_http_target(url).map_err(ProbeFailure::Refused)?;
    let policy = FetchPolicy::default()
        .with_timeout(PROBE_TIMEOUT)
        .with_max_bytes(PROBE_MAX_BYTES);
    match fetch_user_url(url.as_str(), &policy).await {
        Ok(response) => Ok(response.status),
        Err(error) => {
            log::warn!(
                "connector HTTP probe failed ({}): {}",
                error.kind().as_str(),
                error.detail()
            );
            Err(ProbeFailure::Failed)
        }
    }
}

/// Validates a stored endpoint URL. An absolute URL is a target and goes
/// through the strict policy; a relative path is allowed only as a path, never
/// protocol-relative (`//host/…`) and never a `scheme:` value.
pub fn validate_endpoint_url(raw: &str) -> Result<(), TargetRejection> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err(TargetRejection::InvalidTarget);
    }
    if let Ok(parsed) = Url::parse(raw) {
        return validate_http_target(parsed.as_str()).map(|_| ());
    }
    if raw.starts_with("//") || raw.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(TargetRejection::InvalidTarget);
    }
    Ok(())
}

/// Builds and validates the URL a request will hit: an absolute endpoint is its
/// own target, a relative one resolves against the base URL.
pub fn request_url(
    base_url: Option<&str>,
    endpoint_url: Option<&str>,
) -> Result<Url, TargetRejection> {
    let endpoint = endpoint_url.map(str::trim).filter(|url| !url.is_empty());
    if let Some(endpoint) = endpoint {
        if let Ok(parsed) = Url::parse(endpoint) {
            return validate_http_target(parsed.as_str());
        }
    }
    let base = base_url.map(str::trim).filter(|url| !url.is_empty());
    match (base, endpoint) {
        (Some(base), Some(endpoint)) => {
            validate_http_target(&format!("{}{}", base.trim_end_matches('/'), endpoint))
        }
        (Some(base), None) => validate_http_target(base),
        (None, Some(endpoint)) => validate_http_target(endpoint),
        (None, None) => Err(TargetRejection::MissingTarget),
    }
}

/// Validates the HTTP-ish parts of a connector configuration: base URL, OAuth2
/// token URL and every stored endpoint.
pub(super) fn validate_http_config(
    auth: &Value,
    endpoints: &Value,
) -> Result<(), TargetRejection> {
    if let Some(base) = auth
        .get("base_url")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|base| !base.is_empty())
    {
        validate_http_target(base)?;
    }
    if let Some(token_url) = auth
        .get("oauth2_token_url")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|url| !url.is_empty())
    {
        validate_http_target(token_url)?;
    }
    if let Some(items) = endpoints.as_array() {
        for endpoint in items {
            if let Some(url) = endpoint.get("url").and_then(Value::as_str) {
                validate_endpoint_url(url)?;
            }
        }
    }
    Ok(())
}

/// Redirect policy for the blocking connector client: every hop is re-checked
/// with the same strict policy, so a 302 to an internal address is not
/// followed, and the chain is capped.
pub fn guarded_redirect_policy() -> reqwest::redirect::Policy {
    reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= MAX_REDIRECTS {
            return attempt.stop();
        }
        match validate_http_target(attempt.url().as_str()) {
            Ok(_) => attempt.follow(),
            Err(_) => attempt.stop(),
        }
    })
}
