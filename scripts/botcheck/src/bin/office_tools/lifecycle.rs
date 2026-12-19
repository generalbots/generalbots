//! Rotation, recovery and retirement operations for the #3721 vault.

use super::codec::{b64, random_bytes, unb64, uuid_v4};
use super::core::{
    derive_recovery_key, recovery_aad, sha256_hex, wrap_aad, Key, LifecycleError, RecoveryEnvelope,
    WrappedDEK, KEY_BYTES, NONCE_BYTES,
};
use super::crypto::{aes256_gcm_decrypt, aes256_gcm_encrypt};
use super::vault::Vault;
use serde_json::{json, Value};

fn key_array(bytes: &[u8]) -> Result<[u8; KEY_BYTES], LifecycleError> {
    let mut out = [0u8; KEY_BYTES];
    if bytes.len() != KEY_BYTES {
        return Err(LifecycleError::new("invalid_key_size", "key must be 32 bytes"));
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
    pub fn wrap_dek(&mut self, dek_id: &str, kek_id: &str) -> Result<WrappedDEK, LifecycleError> {
        let dek = self.usable(dek_id, false)?;
        let kek = self.usable(kek_id, true)?;
        let nonce = random_bytes(NONCE_BYTES)
            .map_err(|error| LifecycleError::new("entropy_unavailable", error))?;
        let dek_bytes = key_array(&dek.material_bytes()?)?;
        let kek_bytes = key_array(&kek.material_bytes()?)?;
        let nonce_bytes = nonce_array(&nonce)?;
        let aad = wrap_aad(dek_id, kek_id, 1);
        let ciphertext = aes256_gcm_encrypt(&kek_bytes, &nonce_bytes, &dek_bytes, &aad);
        let record = WrappedDEK {
            dek_id: dek_id.to_string(),
            kek_id: kek_id.to_string(),
            version: 1,
            nonce: b64(&nonce),
            ciphertext: b64(&ciphertext),
            wrapper_sha256: sha256_hex(&ciphertext),
        };
        self.wrappings.insert(dek_id.to_string(), record.clone());
        self.journal.append(
            "wrap",
            "ok",
            json!({
                "dek_id": dek_id,
                "kek_id": kek_id,
                "wrapper_sha256": record.wrapper_sha256,
            }),
        );
        Ok(record)
    }

    pub fn rewrap_all(&mut self, new_kek_id: &str) -> Result<i64, LifecycleError> {
        self.usable(new_kek_id, true)?;
        let mut ids: Vec<String> = self.wrappings.keys().cloned().collect();
        ids.sort();
        let mut wrapped = 0i64;
        for dek_id in ids {
            let current = match self.wrappings.get(&dek_id) {
                Some(record) => record.clone(),
                None => continue,
            };
            if current.kek_id == new_kek_id {
                continue;
            }
            let material = self.unwrap_dek_material(&dek_id)?;
            let nonce = random_bytes(NONCE_BYTES)
                .map_err(|error| LifecycleError::new("entropy_unavailable", error))?;
            let kek = self.usable(new_kek_id, true)?;
            let kek_bytes = key_array(&kek.material_bytes()?)?;
            let nonce_bytes = nonce_array(&nonce)?;
            let aad = wrap_aad(&dek_id, new_kek_id, current.version);
            let ciphertext = aes256_gcm_encrypt(&kek_bytes, &nonce_bytes, &material, &aad);
            let record = WrappedDEK {
                dek_id: dek_id.clone(),
                kek_id: new_kek_id.to_string(),
                version: current.version,
                nonce: b64(&nonce),
                ciphertext: b64(&ciphertext),
                wrapper_sha256: sha256_hex(&ciphertext),
            };
            self.wrappings.insert(dek_id.clone(), record.clone());
            wrapped += 1;
            self.journal.append(
                "rewrap",
                "ok",
                json!({
                    "dek_id": dek_id,
                    "old_kek_id": current.kek_id,
                    "new_kek_id": new_kek_id,
                    "old_wrapper_sha256": current.wrapper_sha256,
                    "new_wrapper_sha256": record.wrapper_sha256,
                }),
            );
        }
        Ok(wrapped)
    }

    pub fn reencrypt_artifact(
        &mut self,
        artifact_id: &str,
        new_dek_id: &str,
    ) -> Result<super::core::Artifact, LifecycleError> {
        let current = match self.artifacts.get(artifact_id) {
            Some(record) => record.clone(),
            None => {
                return Err(LifecycleError::new(
                    "unknown_artifact",
                    format!("artifact {artifact_id} is not stored"),
                ))
            }
        };
        if current.dek_id == new_dek_id {
            return Ok(current);
        }
        let plaintext = self.open_artifact(artifact_id)?;
        let updated = self.protect_artifact(artifact_id, &current.kind, &plaintext, new_dek_id)?;
        self.journal.append(
            "reencrypt",
            "ok",
            json!({
                "artifact_id": artifact_id,
                "old_dek_id": current.dek_id,
                "new_dek_id": new_dek_id,
                "old_ciphertext_sha256": current.ciphertext_sha256,
                "new_ciphertext_sha256": updated.ciphertext_sha256,
            }),
        );
        Ok(updated)
    }

    pub fn reencrypt_all(&mut self, new_dek_id: &str) -> Result<i64, LifecycleError> {
        self.usable(new_dek_id, true)?;
        let mut ids: Vec<String> = self.artifacts.keys().cloned().collect();
        ids.sort();
        let mut changed = 0i64;
        for artifact_id in ids {
            let same = self
                .artifacts
                .get(&artifact_id)
                .map(|record| record.dek_id == new_dek_id)
                .unwrap_or(false);
            if same {
                continue;
            }
            self.reencrypt_artifact(&artifact_id, new_dek_id)?;
            changed += 1;
        }
        Ok(changed)
    }

    pub fn seal_recovery(
        &mut self,
        kek_id: &str,
        passphrase: &[u8],
        label: &str,
    ) -> Result<RecoveryEnvelope, LifecycleError> {
        let kek = self.usable(kek_id, true)?;
        if kek.purpose() != "kek" {
            return Err(LifecycleError::new(
                "invalid_purpose",
                "only a KEK can be escrowed for recovery",
            ));
        }
        if passphrase.is_empty() {
            return Err(LifecycleError::new(
                "missing_passphrase",
                "a recovery passphrase is required",
            ));
        }
        let envelope_id = uuid_v4().map_err(|error| LifecycleError::new("entropy_unavailable", error))?;
        let salt = random_bytes(16).map_err(|error| LifecycleError::new("entropy_unavailable", error))?;
        let salt_b64 = b64(&salt);
        let rwk = derive_recovery_key(passphrase, &salt)
            .map_err(|error| LifecycleError::new("recovery_kdf_failed", error))?;
        let rwk_bytes = key_array(&rwk)?;
        let nonce = random_bytes(NONCE_BYTES)
            .map_err(|error| LifecycleError::new("entropy_unavailable", error))?;
        let nonce_bytes = nonce_array(&nonce)?;
        let kek_bytes = key_array(&kek.material_bytes()?)?;
        let aad = recovery_aad(&envelope_id, kek_id, &salt_b64);
        let ciphertext = aes256_gcm_encrypt(&rwk_bytes, &nonce_bytes, &kek_bytes, &aad);
        let envelope = RecoveryEnvelope {
            envelope_id: envelope_id.clone(),
            kek_id: kek_id.to_string(),
            label: label.to_string(),
            salt: salt_b64,
            nonce: b64(&nonce),
            ciphertext: b64(&ciphertext),
            created_at: self.at.clone(),
            kek_created_at: kek.created_at(),
            kek_expires_at: kek.expires_at(),
            state: "active".to_string(),
            retired_at: None,
        };
        self.envelopes.push(envelope.clone());
        self.journal.append(
            "seal-recovery",
            "ok",
            json!({"envelope_id": envelope_id, "kek_id": kek_id, "label": label}),
        );
        Ok(envelope)
    }

    pub fn retire_envelope(&mut self, envelope_id: &str) -> Result<RecoveryEnvelope, LifecycleError> {
        let position = self
            .envelopes
            .iter()
            .position(|envelope| envelope.envelope_id == envelope_id);
        let index = match position {
            Some(index) => index,
            None => {
                return Err(LifecycleError::new(
                    "unknown_envelope",
                    format!("envelope {envelope_id} does not exist"),
                ))
            }
        };
        if self.envelopes[index].state != "active" {
            return Err(LifecycleError::new(
                "already_retired",
                format!("envelope {envelope_id} is retired"),
            ));
        }
        self.envelopes[index].state = "retired".to_string();
        self.envelopes[index].retired_at = Some(self.at.clone());
        let updated = self.envelopes[index].clone();
        self.journal.append(
            "retire-recovery",
            "ok",
            json!({"envelope_id": envelope_id}),
        );
        Ok(updated)
    }

    pub fn recover(
        &mut self,
        envelope: Option<&RecoveryEnvelope>,
        passphrase: &[u8],
    ) -> Result<Key, LifecycleError> {
        let envelope = match envelope {
            Some(envelope) => envelope,
            None => {
                return Err(LifecycleError::new(
                    "missing_recovery_envelope",
                    "no recovery envelope was supplied",
                ))
            }
        };
        if envelope.state != "active" {
            return Err(LifecycleError::new(
                "retired_envelope",
                format!("envelope {} is {}", envelope.envelope_id, envelope.state),
            ));
        }
        if self.retired.contains_key(&envelope.kek_id) {
            return Err(LifecycleError::new(
                "retired_key",
                format!("KEK {} is retired", envelope.kek_id),
            ));
        }
        if passphrase.is_empty() {
            return Err(LifecycleError::new(
                "missing_passphrase",
                "a recovery passphrase is required",
            ));
        }
        let salt = unb64(&envelope.salt)
            .map_err(|error| LifecycleError::new("invalid_envelope", error))?;
        let rwk = derive_recovery_key(passphrase, &salt)
            .map_err(|error| LifecycleError::new("recovery_authentication_failed", error))?;
        let rwk_bytes = key_array(&rwk)
            .map_err(|error| LifecycleError::new("recovery_authentication_failed", error.detail))?;
        let nonce_raw = unb64(&envelope.nonce)
            .map_err(|error| LifecycleError::new("recovery_authentication_failed", format!("recovery open failed: {error}")))?;
        let cipher_raw = unb64(&envelope.ciphertext)
            .map_err(|error| LifecycleError::new("recovery_authentication_failed", format!("recovery open failed: {error}")))?;
        let nonce = nonce_array(&nonce_raw)
            .map_err(|error| LifecycleError::new("recovery_authentication_failed", format!("recovery open failed: {}", error.detail)))?;
        let aad = recovery_aad(&envelope.envelope_id, &envelope.kek_id, &envelope.salt);
        let material = aes256_gcm_decrypt(&rwk_bytes, &nonce, &cipher_raw, &aad)
            .map_err(|error| LifecycleError::new("recovery_authentication_failed", format!("recovery open failed: {error}")))?;
        if material.len() != KEY_BYTES {
            return Err(LifecycleError::new(
                "invalid_key_size",
                format!("recovered KEK is {} bytes", material.len()),
            ));
        }
        let key = Key::new(
            envelope.kek_id.clone(),
            "kek",
            material,
            envelope.kek_created_at.clone(),
            envelope.kek_expires_at.clone(),
            self.primary_kek_id.as_deref() == Some(envelope.kek_id.as_str()),
        );
        self.keys.insert(key.id(), key.clone());
        self.journal.append(
            "recover",
            "ok",
            json!({"envelope_id": envelope.envelope_id, "kek_id": envelope.kek_id}),
        );
        Ok(key)
    }

    pub fn retire(&mut self, key_id: &str) -> Result<Value, LifecycleError> {
        if self.retired.contains_key(key_id) {
            return Err(LifecycleError::new(
                "already_retired",
                format!("key {key_id} is already retired"),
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
        if self.primary_dek_id.as_deref() == Some(key_id) || self.primary_kek_id.as_deref() == Some(key_id) {
            return Err(LifecycleError::new(
                "primary_key",
                format!("key {key_id} is still primary"),
            ));
        }
        let purpose = key.purpose();
        if purpose == "kek" {
            let mut references: Vec<String> = self
                .wrappings
                .iter()
                .filter(|(_, wrapping)| wrapping.kek_id == key_id)
                .map(|(dek_id, _)| dek_id.clone())
                .collect();
            references.sort();
            if !references.is_empty() {
                self.journal.append(
                    "retire",
                    "refused",
                    json!({
                        "key_id": key_id,
                        "reason": "referenced_by_wrapping",
                        "references": references.clone(),
                    }),
                );
                return Err(LifecycleError::new(
                    "referenced_by_wrapping",
                    format!(
                        "KEK {key_id} still wraps {} DEK(s): {}",
                        references.len(),
                        references.join(", ")
                    ),
                ));
            }
        } else {
            let mut references: Vec<String> = self
                .artifacts
                .iter()
                .filter(|(_, artifact)| artifact.dek_id == key_id)
                .map(|(artifact_id, _)| artifact_id.clone())
                .collect();
            references.sort();
            if !references.is_empty() {
                self.journal.append(
                    "retire",
                    "refused",
                    json!({
                        "key_id": key_id,
                        "reason": "referenced_by_artifacts",
                        "references": references.clone(),
                    }),
                );
                return Err(LifecycleError::new(
                    "referenced_by_artifacts",
                    format!(
                        "DEK {key_id} still protects {} artifact(s): {}",
                        references.len(),
                        references.join(", ")
                    ),
                ));
            }
        }
        if purpose == "dek" {
            self.wrappings.remove(key_id);
        }
        key.destroy();
        {
            let mut inner = key.inner.borrow_mut();
            inner.state = "retired".to_string();
            inner.retired_at = Some(self.at.clone());
        }
        let tombstone = json!({
            "id": key.id(),
            "purpose": purpose,
            "state": "retired",
            "created_at": key.created_at(),
            "expires_at": key.expires_at(),
            "retired_at": self.at,
            "material_destroyed": key.material_len() == 0,
        });
        self.retired.insert(key_id.to_string(), tombstone.clone());
        self.keys.remove(key_id);
        self.journal.append(
            "retire",
            "ok",
            json!({"key_id": key_id, "purpose": purpose, "references": 0}),
        );
        Ok(tombstone)
    }
}
