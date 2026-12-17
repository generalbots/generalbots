//! Plaid Item removal and webhook verification-key helpers (#4391).

use base64::Engine as _;
use serde_json::{json, Value};

use super::client::{post_json, PlaidCredentials};
use crate::providers::rest_client::ERR_INVALID_REQUEST;

/// Remove a Plaid Item at the provider when the owner disconnects or revokes
/// the connection. The access token is required and never leaves the client.
pub async fn remove_item(credentials: &PlaidCredentials) -> Result<Value, String> {
    let response = post_json(credentials, "/item/remove", json!({}), true).await?;
    Ok(json!({
        "removed": response.get("removed").and_then(Value::as_bool).unwrap_or(true),
    }))
}

/// Fetch Plaid's pinned verification key for a webhook `kid`. The key is used
/// only to verify the ES256 delivery signature before any body parsing.
pub async fn fetch_webhook_verification_key(
    credentials: &PlaidCredentials,
    key_id: &str,
) -> Result<Value, String> {
    let key_id = key_id.trim();
    if key_id.is_empty() {
        return Err(format!("{ERR_INVALID_REQUEST}: webhook key id is required"));
    }
    post_json(
        credentials,
        "/webhook_verification_key/get",
        json!({ "key_id": key_id }),
        false,
    )
    .await
}

fn decode_base64_text(raw: &str) -> Result<Vec<u8>, String> {
    let compact: String = raw.chars().filter(|character| !character.is_whitespace()).collect();
    let engine = base64::engine::general_purpose::STANDARD;
    if compact.len() % 4 == 0 {
        if let Ok(bytes) = engine.decode(&compact) {
            return Ok(bytes);
        }
    }
    base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(compact.trim_end_matches('='))
        .map_err(|_| "invalid base64 key material".to_string())
}

/// Convert Plaid's verification key response (PEM SPKI or JWK) into the
/// uncompressed 65-byte P-256 public key expected by the signature verifier.
pub fn verification_public_key_bytes(response: &Value) -> Result<Vec<u8>, String> {
    let key = response.get("key").unwrap_or(response);
    if let Some(object) = key.as_object() {
        if object.contains_key("x") || object.contains_key("y") {
            let x = object
                .get("x")
                .and_then(Value::as_str)
                .ok_or_else(|| "verification key x coordinate missing".to_string())?;
            let y = object
                .get("y")
                .and_then(Value::as_str)
                .ok_or_else(|| "verification key y coordinate missing".to_string())?;
            let x_bytes = decode_base64_text(x)?;
            let y_bytes = decode_base64_text(y)?;
            if x_bytes.len() != 32 || y_bytes.len() != 32 {
                return Err("verification key coordinates must be 32 bytes".to_string());
            }
            let mut bytes = Vec::with_capacity(65);
            bytes.push(0x04);
            bytes.extend(x_bytes);
            bytes.extend(y_bytes);
            return Ok(bytes);
        }
        if let Some(pem) = object.get("key").and_then(Value::as_str) {
            return verification_public_key_bytes(&json!({ "key": pem }));
        }
    }
    let Some(pem) = key.as_str() else {
        return Err("verification key is not a PEM or JWK object".to_string());
    };
    let body: String = pem
        .lines()
        .filter(|line| !line.trim_start().starts_with("-----"))
        .collect::<Vec<_>>()
        .join("");
    let der = decode_base64_text(&body)?;
    let marker = der
        .windows(3)
        .rposition(|window| window == [0x03, 0x42, 0x00])
        .ok_or_else(|| "verification key PEM is not a P-256 SPKI key".to_string())?;
    let start = marker + 3;
    let end = start + 65;
    if der.len() < end || der[start] != 0x04 {
        return Err("verification key PEM is not an uncompressed P-256 point".to_string());
    }
    Ok(der[start..end].to_vec())
}

/// Verify Plaid's ES256 JWT signature using the pinned P-256 verification
/// key. ring expects the fixed 64-byte R||S signature format used by JWS.
pub fn verify_webhook_signature(
    public_key: &[u8],
    signing_input: &str,
    signature: &[u8],
) -> bool {
    if public_key.len() != 65 || signature.len() != 64 {
        return false;
    }
    ring::signature::UnparsedPublicKey::new(
        &ring::signature::ECDSA_P256_SHA256_FIXED,
        public_key,
    )
    .verify(signing_input.as_bytes(), signature)
    .is_ok()
}
