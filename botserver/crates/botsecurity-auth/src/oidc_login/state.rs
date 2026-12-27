//! Signed single-use OIDC login state, PKCE and browser-binding cookies (#4593).
//!
//! The state token is `v1.<base64url(payload)>.<base64url(HMAC-SHA256)>`.
//! Its MAC is verified in constant time before any field is trusted, it is
//! bound to the initiating browser through an `HttpOnly` nonce cookie, the
//! nonce is consumed once in-process, and it expires after ten minutes.

use std::collections::HashMap;
use std::fmt;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use axum::http::header::{HeaderValue, COOKIE};
use axum::http::HeaderMap;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use hmac::{Hmac, Mac};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const OIDC_FLOW_TTL_SECS: i64 = 600;
pub const FLOW_COOKIE: &str = "gb_oidc_nonce";
pub const FLOW_COOKIE_PATH: &str = "/api/cloud/auth/oauth";

const TOKEN_VERSION: &str = "v1";
const FUTURE_SKEW_SECS: i64 = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlowStateError {
    Malformed,
    BadSignature,
    Expired,
}

impl fmt::Display for FlowStateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed => write!(f, "malformed OIDC login state"),
            Self::BadSignature => write!(f, "OIDC login state signature mismatch"),
            Self::Expired => write!(f, "OIDC login state expired"),
        }
    }
}

impl std::error::Error for FlowStateError {}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OidcFlowState {
    pub provider: String,
    pub nonce: String,
    pub pkce_verifier: String,
    #[serde(default)]
    pub redirect_after: Option<String>,
    #[serde(default)]
    pub public_query: Vec<(String, String)>,
    pub created_at: i64,
}

impl OidcFlowState {
    #[must_use]
    pub fn new(
        provider: &str,
        redirect_after: Option<String>,
        public_query: Vec<(String, String)>,
    ) -> Self {
        Self {
            provider: provider.to_string(),
            nonce: random_token(32),
            pkce_verifier: random_token(48),
            redirect_after,
            public_query,
            created_at: now_secs(),
        }
    }

    #[must_use]
    pub fn is_expired_at(&self, now: i64) -> bool {
        now.saturating_sub(self.created_at) > OIDC_FLOW_TTL_SECS
            || self.created_at.saturating_sub(now) > FUTURE_SKEW_SECS
    }
}

#[must_use]
pub fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| i64::try_from(duration.as_secs()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

fn random_token(bytes: usize) -> String {
    let mut buffer = vec![0u8; bytes];
    rand::rng().fill_bytes(&mut buffer);
    URL_SAFE_NO_PAD.encode(buffer)
}

#[must_use]
pub fn pkce_s256_challenge(verifier: &str) -> String {
    let digest = Sha256::digest(verifier.as_bytes());
    URL_SAFE_NO_PAD.encode(digest)
}

/// Domain-separated state-signing key derived from the deployment JWT secret.
/// The state MAC can never be confused with a session JWT signature.
#[must_use]
pub fn derive_signing_key(jwt_secret: &str) -> Vec<u8> {
    let mut hasher = Sha256::new();
    hasher.update(b"general-bots:oidc-login-state:v1:");
    hasher.update(jwt_secret.as_bytes());
    hasher.finalize().to_vec()
}

#[derive(Clone)]
pub struct FlowSigner {
    key: Vec<u8>,
}

impl fmt::Debug for FlowSigner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FlowSigner")
            .field("key_len", &self.key.len())
            .finish()
    }
}

impl FlowSigner {
    pub fn from_secret(secret: &[u8]) -> Result<Self, FlowStateError> {
        if secret.is_empty() {
            return Err(FlowStateError::Malformed);
        }
        Ok(Self {
            key: secret.to_vec(),
        })
    }

    fn mac(&self, signing_input: &[u8]) -> Vec<u8> {
        match Hmac::<Sha256>::new_from_slice(&self.key) {
            Ok(mut mac) => {
                mac.update(signing_input);
                mac.finalize().into_bytes().to_vec()
            }
            Err(_) => Vec::new(),
        }
    }

    pub fn sign(&self, state: &OidcFlowState) -> Result<String, FlowStateError> {
        let payload = serde_json::to_vec(state).map_err(|_| FlowStateError::Malformed)?;
        let payload_b64 = URL_SAFE_NO_PAD.encode(&payload);
        let signing_input = format!("{TOKEN_VERSION}.{payload_b64}");
        let mac = self.mac(signing_input.as_bytes());
        if mac.is_empty() {
            return Err(FlowStateError::Malformed);
        }
        Ok(format!(
            "{signing_input}.{}",
            URL_SAFE_NO_PAD.encode(mac)
        ))
    }

    pub fn verify(&self, token: &str) -> Result<OidcFlowState, FlowStateError> {
        self.verify_at(token, now_secs())
    }

    pub fn verify_at(&self, token: &str, now: i64) -> Result<OidcFlowState, FlowStateError> {
        let mut parts = token.split('.');
        let (Some(version), Some(payload_b64), Some(mac_b64), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err(FlowStateError::Malformed);
        };
        if version != TOKEN_VERSION || payload_b64.is_empty() || mac_b64.is_empty() {
            return Err(FlowStateError::Malformed);
        }
        let provided_mac = URL_SAFE_NO_PAD
            .decode(mac_b64)
            .map_err(|_| FlowStateError::Malformed)?;
        let expected_mac = self.mac(format!("{version}.{payload_b64}").as_bytes());
        if !botsecurity_core::constant_time::eq(&expected_mac, &provided_mac) {
            return Err(FlowStateError::BadSignature);
        }
        let payload = URL_SAFE_NO_PAD
            .decode(payload_b64)
            .map_err(|_| FlowStateError::Malformed)?;
        let state: OidcFlowState =
            serde_json::from_slice(&payload).map_err(|_| FlowStateError::Malformed)?;
        if state.nonce.is_empty()
            || state.pkce_verifier.is_empty()
            || state.provider.is_empty()
        {
            return Err(FlowStateError::Malformed);
        }
        if state.is_expired_at(now) {
            return Err(FlowStateError::Expired);
        }
        Ok(state)
    }
}

fn nonce_registry() -> &'static Mutex<HashMap<String, i64>> {
    static REGISTRY: OnceLock<Mutex<HashMap<String, i64>>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

fn registry_guard() -> std::sync::MutexGuard<'static, HashMap<String, i64>> {
    match nonce_registry().lock() {
        Ok(guard) => guard,
        Err(poisoned) => {
            log::error!("OIDC nonce registry was poisoned; recovering the plain nonce map");
            poisoned.into_inner()
        }
    }
}

/// Records a freshly issued flow nonce with its expiry.
pub fn register_nonce(nonce: &str, now: i64) {
    if nonce.is_empty() {
        return;
    }
    let mut map = registry_guard();
    map.retain(|_, expires_at| *expires_at >= now);
    map.insert(nonce.to_string(), now.saturating_add(OIDC_FLOW_TTL_SECS));
}

/// Consumes a nonce once. Returns false for unknown, replayed or expired values.
#[must_use]
pub fn consume_flow_nonce(nonce: &str, now: i64) -> bool {
    if nonce.is_empty() {
        return false;
    }
    let mut map = registry_guard();
    map.retain(|_, expires_at| *expires_at >= now);
    map.remove(nonce).is_some()
}

#[must_use]
pub fn is_nonce_pending(nonce: &str, now: i64) -> bool {
    if nonce.is_empty() {
        return false;
    }
    let map = registry_guard();
    map.get(nonce).is_some_and(|expires_at| *expires_at >= now)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlowBindingError {
    MissingCookie,
    CookieMismatch,
    Replay,
}

impl fmt::Display for FlowBindingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingCookie => write!(f, "no OIDC browser-binding nonce cookie"),
            Self::CookieMismatch => write!(f, "OIDC nonce cookie does not match the state"),
            Self::Replay => write!(f, "OIDC state nonce already used or unknown"),
        }
    }
}

impl std::error::Error for FlowBindingError {}

/// Reads one cookie value from the request headers.
#[must_use]
pub fn cookie_value(headers: &HeaderMap, name: &str) -> Option<String> {
    for header in headers.get_all(COOKIE) {
        let Ok(raw) = header.to_str() else { continue };
        for pair in raw.split(';') {
            let Some((key, value)) = pair.trim().split_once('=') else {
                continue;
            };
            if key.trim() != name {
                continue;
            }
            let value = value.trim();
            if value.is_empty() || value.chars().any(|c| c.is_control()) {
                continue;
            }
            return Some(value.to_string());
        }
    }
    None
}

/// Verifies the nonce cookie first, then consumes the pending nonce once.
/// A missing or foreign cookie never burns the legitimate browser's flow.
pub fn verify_browser_nonce(
    headers: &HeaderMap,
    nonce: &str,
    now: i64,
) -> Result<(), FlowBindingError> {
    if nonce.is_empty() {
        return Err(FlowBindingError::Replay);
    }
    let provided =
        cookie_value(headers, FLOW_COOKIE).ok_or(FlowBindingError::MissingCookie)?;
    if !botsecurity_core::constant_time::eq_str(&provided, nonce) {
        return Err(FlowBindingError::CookieMismatch);
    }
    if consume_flow_nonce(nonce, now) {
        Ok(())
    } else {
        Err(FlowBindingError::Replay)
    }
}

#[must_use]
pub fn nonce_cookie(nonce: &str) -> Option<HeaderValue> {
    if nonce.is_empty() || nonce.chars().any(|c| c.is_control() || c == ';') {
        return None;
    }
    HeaderValue::from_str(&format!(
        "{FLOW_COOKIE}={nonce}; Path={FLOW_COOKIE_PATH}; Max-Age={OIDC_FLOW_TTL_SECS}; \
         HttpOnly; Secure; SameSite=Lax"
    ))
    .ok()
}

#[must_use]
pub fn clear_nonce_cookie() -> Option<HeaderValue> {
    HeaderValue::from_str(&format!(
        "{FLOW_COOKIE}=; Path={FLOW_COOKIE_PATH}; Max-Age=0; HttpOnly; Secure; SameSite=Lax"
    ))
    .ok()
}
