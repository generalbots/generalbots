//! Envelope-encrypted artifact store used by the #3721 drill.

use super::codec::{
    b64, iso_add_days, iso_from_epoch, now_epoch, parse_iso, random_bytes, unb64, uuid_v4,
};
use super::core::{
    artifact_aad, sha256_hex, wrap_aad, Artifact, Journal, Key, LifecycleError, RecoveryEnvelope,
    WrappedDEK, ARTIFACT_TYPES, KEY_BYTES, NONCE_BYTES, PURPOSES,
};
use super::crypto::{aes256_gcm_decrypt, aes256_gcm_encrypt};
use serde_json::{json, Value};
use std::collections::HashMap;

pub struct Vault {
    pub at: String,
    pub now: i64,
    pub keys: HashMap<String, Key>,
    pub retired: HashMap<String, Value>,
    pub artifacts: HashMap<String, Artifact>,
    pub wrappings: HashMap<String, WrappedDEK>,
    pub envelopes: Vec<RecoveryEnvelope>,
    pub primary_dek_id: Option<String>,
    pub primary_kek_id: Option<String>,
    pub journal: Journal,
}

fn key_array(bytes: &[u8]) -> Result<[u8; KEY_BYTES], LifecycleError> {
    let mut out = [0u8; KEY_BYTES];
    if bytes.len() != KEY_BYTES {
        return Err(LifecycleError::new(
            "key_material_destroyed",
            format!("key material holds {} bytes", bytes.len()),
        ));
    }
    out.copy_from_slice(bytes);
    Ok(out)
}

fn nonce_array(bytes: &[u8]) -> Result<[u8; NONCE_BYTES], LifecycleError> {
    let mut out = [0u8; NONCE_BYTES];
    if bytes.len() != NONCE_BYTES {
        return Err(LifecycleError::new("invalid_nonce", "nonce must be 12 bytes"));
    }
    out.copy_from_slice(bytes);
    Ok(out)
}

impl Vault {
    pub fn new(at: Option<&str>) -> Result<Self, String> {
        let stamp = match at {
            Some(value) if !value.is_empty() => value.to_string(),
            _ => iso_from_epoch(now_epoch()),
        };
        let now = parse_iso(&stamp)?;
        Ok(Self {
            at: stamp.clone(),
            now,
            keys: HashMap::new(),
            retired: HashMap::new(),
            artifacts: HashMap::new(),
            wrappings: HashMap::new(),
            envelopes: Vec::new(),
            primary_dek_id: None,
            primary_kek_id: None,
            journal: Journal::new(&stamp),
        })
    }

    pub fn generate(
        &mut self,
        purpose: &str,
        ttl_days: Option<i64>,
        primary: bool,
    ) -> Result<Key, LifecycleError> {
        if !PURPOSES.contains(&purpose) {
            return Err(LifecycleError::new(
                "invalid_purpose",
                format!("purpose must be one of ({})", PURPOSES.join(", ")),
            ));
        }
        let material = random_bytes(KEY_BYTES).map_err(|error| LifecycleError::new("entropy_unavailable", error))?;
        let key_id = uuid_v4().map_err(|error| LifecycleError::new("entropy_unavailable", error))?;
        let expires = match ttl_days {
            None => None,
            Some(days) => Some(
                iso_add_days(&self.at, days)
                    .map_err(|error| LifecycleError::new("invalid_timestamp", error))?,
            ),
        };
        let key = Key::new(
            key_id.clone(),
            purpose,
            material,
            self.at.clone(),
            expires.clone(),
            primary,
        );
        self.keys.insert(key_id.clone(), key.clone());
        if primary && purpose == "dek" {
            self.primary_dek_id = Some(key_id.clone());
        }
        if primary && purpose == "kek" {
            self.primary_kek_id = Some(key_id.clone());
        }
        self.journal.append(
            "generate",
            "ok",
            json!({
                "key_id": key_id,
                "purpose": purpose,
                "expires_at": expires,
                "primary": primary,
            }),
        );
        Ok(key)
    }

    pub fn usable(&self, key_id: &str, for_write: bool) -> Result<Key, LifecycleError> {
        if self.retired.contains_key(key_id) {
            return Err(LifecycleError::new(
                "retired_key",
                format!("key {key_id} is retired and unusable"),
            ));
        }
        let key = match self.keys.get(key_id) {
            Some(key) => key.clone(),
            None => {
                return Err(LifecycleError::new(
                    "unknown_key",
                    format!("key {key_id} is not in the keyring"),
                ))
            }
        };
        let state = key.state();
        if state != "active" {
            return Err(LifecycleError::new(
                "retired_key",
                format!("key {key_id} is {state}"),
            ));
        }
        if for_write && key.expired(self.now) {
            return Err(LifecycleError::new(
                "expired_key",
                format!("key {key_id} expired at {}", key.expires_at().unwrap_or_default()),
            ));
        }
        Ok(key)
    }

    pub fn protect_artifact(
        &mut self,
        artifact_id: &str,
        kind: &str,
        plaintext: &[u8],
        dek_id: &str,
    ) -> Result<Artifact, LifecycleError> {
        if !ARTIFACT_TYPES.contains(&kind) {
            return Err(LifecycleError::new(
                "invalid_artifact_type",
                format!("unsupported artifact type '{kind}'"),
            ));
        }
        let key = self.usable(dek_id, true)?;
        let nonce = random_bytes(NONCE_BYTES)
            .map_err(|error| LifecycleError::new("entropy_unavailable", error))?;
        let key_bytes = key_array(&key.material_bytes()?)?;
        let nonce_bytes = nonce_array(&nonce)?;
        let aad = artifact_aad(artifact_id, kind, dek_id, 1);
        let ciphertext = aes256_gcm_encrypt(&key_bytes, &nonce_bytes, plaintext, &aad);
        let record = Artifact {
            artifact_id: artifact_id.to_string(),
            kind: kind.to_string(),
            version: 1,
            dek_id: dek_id.to_string(),
            nonce: b64(&nonce),
            ciphertext: b64(&ciphertext),
            ciphertext_sha256: sha256_hex(&ciphertext),
            plaintext_sha256: sha256_hex(plaintext),
            sealed_at: self.at.clone(),
        };
        self.artifacts.insert(artifact_id.to_string(), record.clone());
        self.journal.append(
            "protect",
            "ok",
            json!({
                "artifact_id": artifact_id,
                "kind": kind,
                "dek_id": dek_id,
                "plaintext_sha256": record.plaintext_sha256,
                "ciphertext_sha256": record.ciphertext_sha256,
            }),
        );
        Ok(record)
    }

    pub fn unwrap_dek_material(&self, dek_id: &str) -> Result<Vec<u8>, LifecycleError> {
        if self.retired.contains_key(dek_id) {
            return Err(LifecycleError::new("retired_key", format!("DEK {dek_id} is retired")));
        }
        let wrapping = match self.wrappings.get(dek_id) {
            Some(wrapping) => wrapping.clone(),
            None => {
                return Err(LifecycleError::new(
                    "no_wrapping",
                    format!("DEK {dek_id} has no wrapped copy"),
                ))
            }
        };
        if self.retired.contains_key(&wrapping.kek_id) {
            return Err(LifecycleError::new(
                "retired_key",
                format!("KEK {} is retired", wrapping.kek_id),
            ));
        }
        let kek = self.usable(&wrapping.kek_id, false)?;
        let nonce_raw = unb64(&wrapping.nonce)
            .map_err(|error| LifecycleError::new("authentication_failed", format!("DEK unwrap failed: {error}")))?;
        let cipher_raw = unb64(&wrapping.ciphertext)
            .map_err(|error| LifecycleError::new("authentication_failed", format!("DEK unwrap failed: {error}")))?;
        let nonce = nonce_array(&nonce_raw)
            .map_err(|error| LifecycleError::new("authentication_failed", format!("DEK unwrap failed: {error}")))?;
        let kek_bytes = key_array(&kek.material_bytes()?)?;
        let aad = wrap_aad(dek_id, &wrapping.kek_id, wrapping.version);
        let material = aes256_gcm_decrypt(&kek_bytes, &nonce, &cipher_raw, &aad)
            .map_err(|error| LifecycleError::new("authentication_failed", format!("DEK unwrap failed: {error}")))?;
        if material.len() != KEY_BYTES {
            return Err(LifecycleError::new(
                "invalid_key_size",
                format!("unwrapped DEK is {} bytes", material.len()),
            ));
        }
        Ok(material)
    }

    pub fn open_artifact(&self, artifact_id: &str) -> Result<Vec<u8>, LifecycleError> {
        let record = match self.artifacts.get(artifact_id) {
            Some(record) => record.clone(),
            None => {
                return Err(LifecycleError::new(
                    "unknown_artifact",
                    format!("artifact {artifact_id} is not stored"),
                ))
            }
        };
        if self.retired.contains_key(&record.dek_id) {
            return Err(LifecycleError::new(
                "retired_key",
                format!("artifact {artifact_id} still references retired DEK {}", record.dek_id),
            ));
        }
        let dek = self.unwrap_dek_material(&record.dek_id)?;
        let nonce_raw = unb64(&record.nonce)
            .map_err(|error| LifecycleError::new("authentication_failed", format!("artifact open failed: {error}")))?;
        let cipher_raw = unb64(&record.ciphertext)
            .map_err(|error| LifecycleError::new("authentication_failed", format!("artifact open failed: {error}")))?;
        let nonce = nonce_array(&nonce_raw)
            .map_err(|error| LifecycleError::new("authentication_failed", format!("artifact open failed: {error}")))?;
        let dek_bytes = key_array(&dek)
            .map_err(|error| LifecycleError::new("authentication_failed", format!("artifact open failed: {}", error.detail)))?;
        let aad = artifact_aad(&record.artifact_id, &record.kind, &record.dek_id, record.version);
        let plaintext = aes256_gcm_decrypt(&dek_bytes, &nonce, &cipher_raw, &aad)
            .map_err(|error| LifecycleError::new("authentication_failed", format!("artifact open failed: {error}")))?;
        if sha256_hex(&plaintext) != record.plaintext_sha256 {
            return Err(LifecycleError::new(
                "plaintext_mismatch",
                format!("artifact {artifact_id} digest mismatch"),
            ));
        }
        Ok(plaintext)
    }

    pub fn key_metadata(&self) -> Vec<Value> {
        let mut rows: Vec<Value> = Vec::new();
        for key in self.keys.values() {
            let id = key.id();
            let primary = self.primary_dek_id.as_deref() == Some(id.as_str())
                || self.primary_kek_id.as_deref() == Some(id.as_str());
            rows.push(json!({
                "id": id,
                "purpose": key.purpose(),
                "state": key.state(),
                "created_at": key.created_at(),
                "expires_at": key.expires_at(),
                "primary": primary,
            }));
        }
        for row in self.retired.values() {
            rows.push(row.clone());
        }
        rows.sort_by(|a, b| {
            let key = |value: &Value, field: &str| {
                value.get(field).and_then(Value::as_str).unwrap_or("").to_string()
            };
            (
                key(a, "purpose"),
                key(a, "created_at"),
                key(a, "id"),
            )
                .cmp(&(key(b, "purpose"), key(b, "created_at"), key(b, "id")))
        });
        rows
    }

    pub fn artifact_metadata(&self) -> Result<Vec<Value>, LifecycleError> {
        let mut records: Vec<&Artifact> = self.artifacts.values().collect();
        records.sort_by(|a, b| a.artifact_id.cmp(&b.artifact_id));
        let mut rows = Vec::new();
        for record in records {
            let cipher_len = unb64(&record.ciphertext)
                .map_err(|error| LifecycleError::new("corrupt_artifact", error))?
                .len();
            rows.push(json!({
                "id": record.artifact_id,
                "kind": record.kind,
                "version": record.version,
                "dek_id": record.dek_id,
                "bytes_ciphertext": cipher_len,
                "plaintext_sha256": record.plaintext_sha256,
                "ciphertext_sha256": record.ciphertext_sha256,
            }));
        }
        Ok(rows)
    }

    pub fn persisted_state(&self) -> Value {
        let mut active: Vec<Value> = self
            .key_metadata()
            .into_iter()
            .filter(|row| row.get("state").and_then(Value::as_str) == Some("active"))
            .collect();
        active.sort_by(|a, b| {
            let key = |value: &Value| value.get("id").and_then(Value::as_str).unwrap_or("").to_string();
            key(a).cmp(&key(b))
        });
        let mut artifacts: Vec<Value> = self.artifacts.values().map(Artifact::to_value).collect();
        artifacts.sort_by(|a, b| {
            let key = |value: &Value| {
                value.get("artifact_id").and_then(Value::as_str).unwrap_or("").to_string()
            };
            key(a).cmp(&key(b))
        });
        let mut wrappings: Vec<Value> = self.wrappings.values().map(WrappedDEK::to_value).collect();
        wrappings.sort_by(|a, b| {
            let key = |value: &Value| value.get("dek_id").and_then(Value::as_str).unwrap_or("").to_string();
            key(a).cmp(&key(b))
        });
        let mut retired: Vec<Value> = self.retired.values().cloned().collect();
        retired.sort_by(|a, b| {
            let key = |value: &Value| value.get("id").and_then(Value::as_str).unwrap_or("").to_string();
            key(a).cmp(&key(b))
        });
        json!({
            "at": self.at,
            "keys": active,
            "retired": retired,
            "artifacts": artifacts,
            "wrappings": wrappings,
            "envelopes": self.envelopes.iter().map(RecoveryEnvelope::to_value).collect::<Vec<_>>(),
            "primary_dek_id": self.primary_dek_id,
            "primary_kek_id": self.primary_kek_id,
        })
    }

    pub fn restore(state: &Value) -> Result<Self, String> {
        let at = state.get("at").and_then(Value::as_str);
        let mut vault = Self::new(at)?;
        if let Some(items) = state.get("artifacts").and_then(Value::as_array) {
            for item in items {
                let record = artifact_from_value(item)?;
                vault.artifacts.insert(record.artifact_id.clone(), record);
            }
        }
        if let Some(items) = state.get("wrappings").and_then(Value::as_array) {
            for item in items {
                let record = wrapping_from_value(item)?;
                vault.wrappings.insert(record.dek_id.clone(), record);
            }
        }
        if let Some(items) = state.get("envelopes").and_then(Value::as_array) {
            for item in items {
                vault.envelopes.push(envelope_from_value(item)?);
            }
        }
        if let Some(items) = state.get("retired").and_then(Value::as_array) {
            for item in items {
                if let Some(id) = item.get("id").and_then(Value::as_str) {
                    vault.retired.insert(id.to_string(), item.clone());
                }
            }
        }
        vault.primary_dek_id = state.get("primary_dek_id").and_then(Value::as_str).map(str::to_string);
        vault.primary_kek_id = state.get("primary_kek_id").and_then(Value::as_str).map(str::to_string);
        Ok(vault)
    }
}

fn required_str(value: &Value, field: &str) -> Result<String, String> {
    value
        .get(field)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| format!("missing {field}"))
}

fn optional_str(value: &Value, field: &str) -> Option<String> {
    value.get(field).and_then(Value::as_str).map(str::to_string)
}

pub fn artifact_from_value(value: &Value) -> Result<Artifact, String> {
    Ok(Artifact {
        artifact_id: required_str(value, "artifact_id")?,
        kind: required_str(value, "kind")?,
        version: value.get("version").and_then(Value::as_i64).unwrap_or(1),
        dek_id: required_str(value, "dek_id")?,
        nonce: required_str(value, "nonce")?,
        ciphertext: required_str(value, "ciphertext")?,
        ciphertext_sha256: required_str(value, "ciphertext_sha256")?,
        plaintext_sha256: required_str(value, "plaintext_sha256")?,
        sealed_at: required_str(value, "sealed_at")?,
    })
}

pub fn wrapping_from_value(value: &Value) -> Result<WrappedDEK, String> {
    Ok(WrappedDEK {
        dek_id: required_str(value, "dek_id")?,
        kek_id: required_str(value, "kek_id")?,
        version: value.get("version").and_then(Value::as_i64).unwrap_or(1),
        nonce: required_str(value, "nonce")?,
        ciphertext: required_str(value, "ciphertext")?,
        wrapper_sha256: required_str(value, "wrapper_sha256")?,
    })
}

pub fn envelope_from_value(value: &Value) -> Result<RecoveryEnvelope, String> {
    Ok(RecoveryEnvelope {
        envelope_id: required_str(value, "envelope_id")?,
        kek_id: required_str(value, "kek_id")?,
        label: required_str(value, "label")?,
        salt: required_str(value, "salt")?,
        nonce: required_str(value, "nonce")?,
        ciphertext: required_str(value, "ciphertext")?,
        created_at: required_str(value, "created_at")?,
        kek_created_at: required_str(value, "kek_created_at")?,
        kek_expires_at: optional_str(value, "kek_expires_at"),
        state: optional_str(value, "state").unwrap_or_else(|| "active".to_string()),
        retired_at: optional_str(value, "retired_at"),
    })
}
