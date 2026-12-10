//! #3154 — the organization metadata calls the SCIM group endpoints use.
//!
//! SCIM groups are persisted as Zitadel organization metadata rows whose key
//! starts with `group_` and whose value is the group JSON. The legacy
//! Management API stores that value as **base64-encoded bytes**, and the
//! endpoints live under `/management/v1/metadata` — calling
//! `/metadata/organization` (the shape this module replaces) answered 404 on
//! the bundled build, so no SCIM group could ever reach the directory.
//!
//! `base64` is implemented locally instead of adding a crate: the workspace
//! dependency would rewrite `Cargo.lock`, and this file only needs the standard
//! alphabet with padding.

use botlib::traits::AuthServiceTrait;
use serde_json::Value;

/// The metadata key prefix that marks a row as a SCIM group.
pub const GROUP_KEY_PREFIX: &str = "group_";

/// One organization metadata row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetadataRow {
    pub key: String,
    pub value: String,
}

/// Lists every organization metadata row.
///
/// `POST /management/v1/metadata/_search` is the v1 list call; the GET form
/// answers 404 on this build.
pub async fn list(auth: &dyn AuthServiceTrait) -> Result<Vec<MetadataRow>, String> {
    let payload = auth
        .http_post(
            format!("{}/management/v1/metadata/_search", auth.api_url()),
            serde_json::json!({}),
        )
        .await
        .map_err(|e| format!("list organization metadata failed: {e}"))?;
    if let Some(refusal) = refusal(&payload) {
        return Err(refusal);
    }
    let rows = payload
        .get("result")
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter()
                .filter_map(|row| {
                    Some(MetadataRow {
                        key: row.get("key")?.as_str()?.to_string(),
                        value: row.get("value")?.as_str()?.to_string(),
                    })
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    Ok(rows)
}

/// Lists only the SCIM group rows, decoding each value.
pub async fn list_groups(auth: &dyn AuthServiceTrait) -> Result<Vec<(String, Value)>, String> {
    let rows = list(auth).await?;
    let mut groups = Vec::new();
    for row in rows {
        if !row.key.starts_with(GROUP_KEY_PREFIX) {
            continue;
        }
        let raw = decode(&row.value)
            .ok_or_else(|| format!("metadata {} is not valid base64", row.key))?;
        match serde_json::from_str::<Value>(&raw) {
            Ok(value) => groups.push((row.key, value)),
            Err(error) => log::warn!("SCIM group metadata {} is not JSON: {error}", row.key),
        }
    }
    Ok(groups)
}

/// Reads one group row. `Ok(None)` means the key does not exist.
pub async fn get_group(auth: &dyn AuthServiceTrait, key: &str) -> Result<Option<Value>, String> {
    let payload = auth
        .http_get(format!(
            "{}/management/v1/metadata/{}",
            auth.api_url(),
            encode_path_segment(key)
        ))
        .await
        .map_err(|e| format!("get organization metadata failed: {e}"))?;
    if let Some(refusal) = refusal(&payload) {
        if refusal.contains("Metadata not found") || refusal.contains("Not Found") {
            return Ok(None);
        }
        return Err(refusal);
    }
    let raw = payload
        .get("metadata")
        .and_then(|m| m.get("value"))
        .and_then(Value::as_str)
        .and_then(decode);
    match raw {
        Some(raw) => serde_json::from_str::<Value>(&raw)
            .map(Some)
            .map_err(|e| format!("organization metadata is not JSON: {e}")),
        None => Ok(None),
    }
}

/// Adds or replaces one group row.
pub async fn set_group(
    auth: &dyn AuthServiceTrait,
    key: &str,
    value: &Value,
) -> Result<(), String> {
    let encoded = encode(&value.to_string());
    let payload = auth
        .http_post(
            format!(
                "{}/management/v1/metadata/{}",
                auth.api_url(),
                encode_path_segment(key)
            ),
            serde_json::json!({ "value": encoded }),
        )
        .await
        .map_err(|e| format!("set organization metadata failed: {e}"))?;
    match refusal(&payload) {
        Some(refusal) => Err(refusal),
        None => Ok(()),
    }
}

/// Deletes one group row.
pub async fn delete_group(auth: &dyn AuthServiceTrait, key: &str) -> Result<(), String> {
    auth.http_delete(format!(
        "{}/management/v1/metadata/{}",
        auth.api_url(),
        encode_path_segment(key)
    ))
    .await
    .map(|_| ())
    .map_err(|e| format!("delete organization metadata failed: {e}"))
}

/// Zitadel's documented error shape: `{"code": <n>, "message": "<text>"}`.
fn refusal(payload: &Value) -> Option<String> {
    let code = payload.get("code").and_then(Value::as_i64)?;
    let message = payload
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or("no message");
    Some(format!("directory refused metadata call (code {code}): {message}"))
}

fn encode_path_segment(raw: &str) -> String {
    crate::scim::server::percent_encode_path_segment(raw)
}

const BASE64: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Standard base64 with padding.
pub fn encode(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(BASE64[((triple >> 18) & 0x3F) as usize] as char);
        out.push(BASE64[((triple >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(BASE64[((triple >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(BASE64[(triple & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

/// Standard base64 with padding. `None` for malformed input.
pub fn decode(raw: &str) -> Option<String> {
    let bytes: Vec<u8> = raw
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    if bytes.is_empty() || bytes.len() % 4 != 0 {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    for chunk in bytes.chunks(4) {
        let mut values = [0u32; 4];
        let mut padding = 0;
        for (index, byte) in chunk.iter().enumerate() {
            if *byte == b'=' {
                if index < 2 {
                    return None;
                }
                padding += 1;
                values[index] = 0;
            } else {
                values[index] = BASE64.iter().position(|c| c == byte)? as u32;
            }
        }
        let triple =
            (values[0] << 18) | (values[1] << 12) | (values[2] << 6) | values[3];
        out.push(((triple >> 16) & 0xFF) as u8);
        if padding < 2 {
            out.push(((triple >> 8) & 0xFF) as u8);
        }
        if padding < 1 {
            out.push((triple & 0xFF) as u8);
        }
    }
    String::from_utf8(out).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_round_trips_ascii_and_unicode() {
        for raw in ["", "a", "ab", "abc", "{\"name\":\"gb-admins\"}", "grupo ação"] {
            let encoded = encode(raw);
            assert_eq!(decode(&encoded).as_deref(), Some(raw), "encoded {encoded}");
        }
    }

    #[test]
    fn known_base64_vectors_match_rfc_4648() {
        assert_eq!(encode("f"), "Zg==");
        assert_eq!(encode("fo"), "Zm8=");
        assert_eq!(encode("foo"), "Zm9v");
        assert_eq!(encode("foobar"), "Zm9vYmFy");
    }

    #[test]
    fn malformed_base64_is_rejected() {
        assert_eq!(decode("!!!!"), None);
        assert_eq!(decode("abc"), None);
        assert_eq!(decode("=abc"), None);
    }

    #[test]
    fn hostile_keys_are_percent_encoded() {
        assert_eq!(encode_path_segment("group_a/b"), "group_a%2Fb");
    }
}
