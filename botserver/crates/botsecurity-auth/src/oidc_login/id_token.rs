//! Strict OIDC ID-token validation with cached JWKS (#4593).
//!
//! Signature and claim checks never trust an unverified payload: only RS256
//! tokens signed by a published RSA key are decoded, `aud` must be our client
//! id, `nonce` must match the single-use flow, `iss`/tenant rules are enforced
//! per provider, and only a provider-verified e-mail in an allowed domain may
//! propose linking an existing account.

use std::collections::HashMap;
use std::fmt;
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use jsonwebtoken::{decode, decode_header, Algorithm, DecodingKey, Validation};
use serde::Deserialize;
use serde_json::Value;
use uuid::Uuid;

use super::provider::{self, OidcProvider, OidcProviderError};

const CACHE_TTL: Duration = Duration::from_secs(300);
const FETCH_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_JWKS_BYTES: u64 = 1_048_576;
const CLOCK_SKEW_SECS: u64 = 60;
const MAX_NAME_CHARS: usize = 255;
const MAX_SUBJECT_CHARS: usize = 255;
const MICROSOFT_ISSUER_PREFIX: &str = "https://login.microsoftonline.com/";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OidcTokenError {
    InvalidToken,
    UnsupportedAlgorithm,
    MissingKey,
    JwksUnavailable,
    WrongIssuer,
    WrongNonce,
    Expired,
    MissingSubject,
    EmailUnverified,
    EmailInvalid,
    DomainNotAllowed,
    TenantMismatch,
}

impl OidcTokenError {
    #[must_use]
    pub fn as_code(self) -> &'static str {
        match self {
            Self::InvalidToken => "invalid_token",
            Self::UnsupportedAlgorithm => "unsupported_algorithm",
            Self::MissingKey => "missing_key",
            Self::JwksUnavailable => "jwks_unavailable",
            Self::WrongIssuer => "wrong_issuer",
            Self::WrongNonce => "wrong_nonce",
            Self::Expired => "expired",
            Self::MissingSubject => "missing_subject",
            Self::EmailUnverified => "email_unverified",
            Self::EmailInvalid => "email_invalid",
            Self::DomainNotAllowed => "domain_not_allowed",
            Self::TenantMismatch => "tenant_mismatch",
        }
    }
}

impl fmt::Display for OidcTokenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_code())
    }
}

impl std::error::Error for OidcTokenError {}

#[derive(Debug, Clone)]
pub struct IdTokenExpectations<'a> {
    pub provider: OidcProvider,
    pub client_id: &'a str,
    pub nonce: &'a str,
    pub microsoft_tenant: Option<&'a str>,
    pub allowed_email_domains: &'a [String],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedOidcIdentity {
    pub subject: String,
    pub email: String,
    pub email_verified: bool,
    pub name: Option<String>,
    pub tenant_id: Option<String>,
}

#[derive(Deserialize)]
struct JwkSet {
    #[serde(default)]
    keys: Vec<Jwk>,
}

#[derive(Deserialize)]
struct Jwk {
    #[serde(default)]
    kid: String,
    #[serde(default)]
    kty: String,
    #[serde(default)]
    alg: Option<String>,
    #[serde(rename = "use", default)]
    use_: Option<String>,
    #[serde(default)]
    n: String,
    #[serde(default)]
    e: String,
}

struct CachedKeySet {
    keys: HashMap<String, DecodingKey>,
    fetched_at: Instant,
}

static CACHE: LazyLock<Mutex<HashMap<String, CachedKeySet>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn cache() -> MutexGuard<'static, HashMap<String, CachedKeySet>> {
    match CACHE.lock() {
        Ok(guard) => guard,
        Err(poisoned) => {
            log::error!("OIDC JWKS cache was poisoned; recovering the public key map");
            poisoned.into_inner()
        }
    }
}

#[must_use]
pub fn jwks_uri(
    provider: OidcProvider,
    tenant: Option<&str>,
) -> Result<String, OidcTokenError> {
    provider::jwks_endpoint(provider, tenant).map_err(map_provider_error)
}

fn map_provider_error(error: OidcProviderError) -> OidcTokenError {
    match error {
        OidcProviderError::InvalidTenant => OidcTokenError::TenantMismatch,
        OidcProviderError::InvalidRequest => OidcTokenError::InvalidToken,
    }
}

/// Parses a JWKS document into `kid` → RSA verification key. Malformed or
/// non-signing entries are skipped; an empty usable set is rejected.
pub fn keys_from_jwks(body: &str) -> Result<HashMap<String, DecodingKey>, OidcTokenError> {
    let set: JwkSet = serde_json::from_str(body).map_err(|_| OidcTokenError::InvalidToken)?;
    let mut keys = HashMap::new();
    for jwk in set.keys {
        if jwk.kid.is_empty() || !jwk.kty.eq_ignore_ascii_case("RSA") {
            continue;
        }
        if jwk
            .use_
            .as_deref()
            .is_some_and(|value| !value.eq_ignore_ascii_case("sig"))
        {
            continue;
        }
        if jwk
            .alg
            .as_deref()
            .is_some_and(|value| !value.eq_ignore_ascii_case("RS256"))
        {
            continue;
        }
        if jwk.n.is_empty() || jwk.e.is_empty() {
            continue;
        }
        if let Ok(key) = DecodingKey::from_rsa_components(&jwk.n, &jwk.e) {
            keys.insert(jwk.kid, key);
        }
    }
    if keys.is_empty() {
        return Err(OidcTokenError::InvalidToken);
    }
    Ok(keys)
}

fn cached_key(uri: &str, kid: &str) -> Option<DecodingKey> {
    let guard = cache();
    let set = guard.get(uri)?;
    if set.fetched_at.elapsed() > CACHE_TTL {
        return None;
    }
    set.keys.get(kid).cloned()
}

async fn refresh_keys(client: &reqwest::Client, uri: &str) -> Result<(), OidcTokenError> {
    let response = client
        .get(uri)
        .timeout(FETCH_TIMEOUT)
        .send()
        .await
        .map_err(|_| OidcTokenError::JwksUnavailable)?;
    if !response.status().is_success() {
        log::warn!("OIDC JWKS fetch returned HTTP {}", response.status());
        return Err(OidcTokenError::JwksUnavailable);
    }
    if response
        .content_length()
        .is_some_and(|length| length > MAX_JWKS_BYTES)
    {
        return Err(OidcTokenError::JwksUnavailable);
    }
    let body = response
        .text()
        .await
        .map_err(|_| OidcTokenError::JwksUnavailable)?;
    if body.len() as u64 > MAX_JWKS_BYTES {
        return Err(OidcTokenError::JwksUnavailable);
    }
    let keys = keys_from_jwks(&body)?;
    cache().insert(
        uri.to_string(),
        CachedKeySet {
            keys,
            fetched_at: Instant::now(),
        },
    );
    Ok(())
}

async fn resolve_key(
    client: &reqwest::Client,
    uri: &str,
    kid: &str,
) -> Result<DecodingKey, OidcTokenError> {
    if let Some(key) = cached_key(uri, kid) {
        return Ok(key);
    }
    refresh_keys(client, uri).await?;
    cached_key(uri, kid).ok_or(OidcTokenError::MissingKey)
}

/// Verifies an ID token against the provider's cached JWKS and all expected
/// claims. The returned identity contains only non-secret claims.
pub async fn verify_id_token(
    token: &str,
    expectations: &IdTokenExpectations<'_>,
    client: &reqwest::Client,
) -> Result<VerifiedOidcIdentity, OidcTokenError> {
    if expectations.client_id.trim().is_empty() || expectations.nonce.is_empty() {
        return Err(OidcTokenError::InvalidToken);
    }
    let header = decode_header(token).map_err(|_| OidcTokenError::InvalidToken)?;
    if header.alg != Algorithm::RS256 {
        return Err(OidcTokenError::UnsupportedAlgorithm);
    }
    let kid = header.kid.ok_or(OidcTokenError::MissingKey)?;
    if kid.is_empty() {
        return Err(OidcTokenError::MissingKey);
    }
    let uri = jwks_uri(expectations.provider, expectations.microsoft_tenant)?;
    let key = resolve_key(client, &uri, &kid).await?;
    verify_id_token_with_key(token, &key, expectations)
}

/// Signature and claim validation with an already resolved key. Keeping this
/// separate lets offline fixtures exercise the full verification path.
pub fn verify_id_token_with_key(
    token: &str,
    key: &DecodingKey,
    expectations: &IdTokenExpectations<'_>,
) -> Result<VerifiedOidcIdentity, OidcTokenError> {
    if expectations.client_id.trim().is_empty() || expectations.nonce.is_empty() {
        return Err(OidcTokenError::InvalidToken);
    }
    let mut validation = Validation::new(Algorithm::RS256);
    validation.leeway = CLOCK_SKEW_SECS;
    validation.validate_nbf = true;
    validation.validate_exp = true;
    validation.set_required_spec_claims(&["exp", "iss", "aud", "sub"]);
    validation.set_audience(&[expectations.client_id]);
    let data = match decode::<Value>(token, key, &validation) {
        Ok(data) => data,
        Err(error) => {
            return Err(match error.kind() {
                jsonwebtoken::errors::ErrorKind::ExpiredSignature => OidcTokenError::Expired,
                _ => OidcTokenError::InvalidToken,
            });
        }
    };
    let Some(claims) = data.claims.as_object() else {
        return Err(OidcTokenError::InvalidToken);
    };
    validate_claims(claims, expectations)
}

fn validate_claims(
    claims: &serde_json::Map<String, Value>,
    expectations: &IdTokenExpectations<'_>,
) -> Result<VerifiedOidcIdentity, OidcTokenError> {
    let issuer = required_string(claims, "iss").ok_or(OidcTokenError::WrongIssuer)?;
    let tenant_id = validate_issuer(claims, expectations, &issuer)?;
    let nonce = required_string(claims, "nonce").ok_or(OidcTokenError::WrongNonce)?;
    if nonce.is_empty() || !botsecurity_core::constant_time::eq_str(nonce, expectations.nonce) {
        return Err(OidcTokenError::WrongNonce);
    }
    let subject = required_string(claims, "sub").ok_or(OidcTokenError::MissingSubject)?;
    let subject = subject.trim();
    if subject.is_empty()
        || subject.chars().count() > MAX_SUBJECT_CHARS
        || subject.chars().any(|c| c.is_control())
    {
        return Err(OidcTokenError::MissingSubject);
    }
    let raw_email = claims
        .get("email")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .or_else(|| {
            if expectations.provider != OidcProvider::Microsoft {
                return None;
            }
            claims
                .get("preferred_username")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| value.contains('@'))
        })
        .ok_or(OidcTokenError::EmailUnverified)?;
    let email_verified = claims
        .get("email_verified")
        .and_then(Value::as_bool)
        .unwrap_or(false)
        || (expectations.provider == OidcProvider::Microsoft
            && claims
                .get("verified_primary_email")
                .and_then(Value::as_str)
                .is_some_and(|value| value.trim().eq_ignore_ascii_case(raw_email)));
    let email = normalize_oidc_email(raw_email).ok_or(OidcTokenError::EmailInvalid)?;
    if !email_verified {
        return Err(OidcTokenError::EmailUnverified);
    }
    if !expectations.allowed_email_domains.is_empty() {
        let Some(domain) = email.split_once('@').map(|(_, domain)| domain) else {
            return Err(OidcTokenError::EmailInvalid);
        };
        if !expectations
            .allowed_email_domains
            .iter()
            .any(|allowed| allowed.eq_ignore_ascii_case(domain))
        {
            return Err(OidcTokenError::DomainNotAllowed);
        }
    }
    let name = claims
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| {
            !value.is_empty()
                && value.chars().count() <= MAX_NAME_CHARS
                && !value.chars().any(|c| c.is_control())
        })
        .map(str::to_string);
    Ok(VerifiedOidcIdentity {
        subject: subject.to_string(),
        email,
        email_verified: true,
        name,
        tenant_id,
    })
}

fn required_string<'a>(
    claims: &'a serde_json::Map<String, Value>,
    key: &str,
) -> Option<&'a str> {
    claims.get(key).and_then(Value::as_str).map(str::trim)
}

fn validate_issuer(
    claims: &serde_json::Map<String, Value>,
    expectations: &IdTokenExpectations<'_>,
    issuer: &str,
) -> Result<Option<String>, OidcTokenError> {
    match expectations.provider {
        OidcProvider::Google => {
            if issuer == "https://accounts.google.com" || issuer == "accounts.google.com" {
                Ok(None)
            } else {
                Err(OidcTokenError::WrongIssuer)
            }
        }
        OidcProvider::Microsoft => {
            let configured = provider::normalize_tenant(
                OidcProvider::Microsoft,
                expectations.microsoft_tenant,
            )
            .map_err(map_provider_error)?
            .unwrap_or_else(|| "common".to_string());
            let normalized_issuer = issuer.trim_end_matches('/');
            let rest = normalized_issuer
                .strip_prefix(MICROSOFT_ISSUER_PREFIX)
                .ok_or(OidcTokenError::WrongIssuer)?;
            let (issuer_tenant, suffix) =
                rest.split_once('/').ok_or(OidcTokenError::WrongIssuer)?;
            if suffix != "v2.0" || issuer_tenant.is_empty() {
                return Err(OidcTokenError::WrongIssuer);
            }
            let issuer_tenant = issuer_tenant.to_ascii_lowercase();
            let tid = claims
                .get("tid")
                .and_then(Value::as_str)
                .map(|value| value.trim().to_ascii_lowercase())
                .filter(|value| !value.is_empty())
                .ok_or(OidcTokenError::TenantMismatch)?;
            if Uuid::parse_str(&tid).is_err() || issuer_tenant != tid {
                return Err(OidcTokenError::TenantMismatch);
            }
            if configured != "common" && tid != configured {
                return Err(OidcTokenError::TenantMismatch);
            }
            Ok(Some(tid))
        }
    }
}

/// Normalizes a provider e-mail to lowercase strict ASCII. Rejects control
/// characters, injection syntax and malformed addresses before any account
/// lookup or JWT claim.
#[must_use]
pub fn normalize_oidc_email(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.len() < 3 || trimmed.len() > 254 || !trimmed.is_ascii() {
        return None;
    }
    let (local, domain) = trimmed.split_once('@')?;
    if local.is_empty() || local.len() > 64 || domain.is_empty() || domain.contains('@') {
        return None;
    }
    if !domain.contains('.') || domain.starts_with('.') || domain.ends_with('.') {
        return None;
    }
    let local_ok = local
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '%' | '+' | '-'));
    let domain_ok = domain
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'));
    if !local_ok || !domain_ok {
        return None;
    }
    Some(trimmed.to_ascii_lowercase())
}
