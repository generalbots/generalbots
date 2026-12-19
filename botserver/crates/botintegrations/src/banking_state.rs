//! Signed, short-lived banking authorization state (#4386).
//!
//! The signed payload binds one pending authorization request to the
//! initiating session, provider, workspace and owner. Persistence performs the
//! single-use and expiry checks; this signature check rejects tampered state
//! before any database write.

use base64::Engine as _;
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use uuid::Uuid;

use crate::error::IntegrationError;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BankingStateClaims {
    pub rid: Uuid,
    pub p: String,
    pub o: Uuid,
    pub br: Uuid,
    pub b: Uuid,
    pub u: Uuid,
    pub s: String,
    pub c: Option<Uuid>,
    pub t: i64,
    pub exp: i64,
}

fn signing_key() -> Result<String, IntegrationError> {
    let token = botcoresecrets::internal_api_token();
    if token.trim().is_empty() {
        return Err(IntegrationError::Validation(
            "banking authorization signing key is not configured".to_string(),
        ));
    }
    Ok(token)
}

fn mac(input: &str, key: &str) -> Result<String, IntegrationError> {
    let mut mac = Hmac::<Sha256>::new_from_slice(key.as_bytes()).map_err(|error| {
        log::error!("banking state signing key rejected by HMAC: {error}");
        IntegrationError::Validation("banking state signing unavailable".to_string())
    })?;
    mac.update(input.as_bytes());
    Ok(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes()))
}

/// Signs the authorization claims into `encoded.signature`.
pub fn sign_state(claims: &BankingStateClaims) -> Result<String, IntegrationError> {
    let key = signing_key()?;
    let payload = serde_json::to_vec(claims)
        .map_err(|_| IntegrationError::Validation("banking state encode failed".to_string()))?;
    let encoded = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(payload);
    let signature = mac(&encoded, &key)?;
    Ok(format!("{encoded}.{signature}"))
}

/// Verifies signature and expiry, returning the bound claims.
pub fn verify_state(raw: &str, now: i64) -> Result<BankingStateClaims, IntegrationError> {
    let (encoded, signature) = raw.rsplit_once('.').ok_or_else(|| {
        IntegrationError::Validation("malformed banking state".to_string())
    })?;
    let key = signing_key()?;
    let expected = mac(encoded, &key)?;
    if !botsecurity_core::constant_time::eq_str(&expected, signature) {
        return Err(IntegrationError::Validation(
            "banking state signature mismatch".to_string(),
        ));
    }
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(encoded)
        .map_err(|_| IntegrationError::Validation("malformed banking state payload".to_string()))?;
    let claims: BankingStateClaims = serde_json::from_slice(&bytes)
        .map_err(|_| IntegrationError::Validation("malformed banking state payload".to_string()))?;
    if claims.t > now || claims.exp <= now || claims.exp < claims.t {
        return Err(IntegrationError::Validation(
            "banking authorization state expired".to_string(),
        ));
    }
    Ok(claims)
}
