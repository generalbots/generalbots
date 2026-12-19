//! Shared constants, records and primitives for the #3721/#3727 offline tools.

use super::codec::{canonical, hex, parse_iso};
use super::crypto::scrypt;
use serde_json::{json, Map, Value};
use std::cell::RefCell;
use std::collections::HashSet;
use std::fmt;
use std::rc::Rc;

pub const ISSUE: i64 = 3721;
pub const SCHEMA: &str = "key-lifecycle-evidence-v1";
pub const CONTROL_SCHEMA: &str = "control-evidence-v1";
pub const DEFAULT_EVIDENCE: &str = "ops/evidence/3721/key-lifecycle-drill.json";
pub const CONTROL_EVIDENCE: &str = "ops/evidence/3727/control-3721-recovery-keys.json";

pub const PASS: &str = "PASS";
pub const FAIL: &str = "FAIL";
pub const GAP: &str = "GAP";
pub const UNRUN: &str = "UNRUN";
pub const SUPPORT: &str = "SUPPORT";

pub const ARTIFACT_TYPES: [&str; 3] = ["docx", "xlsx", "pptx"];
pub const PURPOSES: [&str; 2] = ["kek", "dek"];
pub const KEY_BYTES: usize = 32;
pub const NONCE_BYTES: usize = 12;
pub const GENESIS: &str = "0000000000000000000000000000000000000000000000000000000000000000";

pub const REQUIRED_OPS: [&str; 7] = [
    "generate", "protect", "rewrap", "reencrypt", "seal-recovery", "recover", "retire",
];

pub const REQUIRED_CHECKS: [&str; 25] = [
    "generation.key-material",
    "generation.artifact-roundtrip",
    "generation.recovery-envelope",
    "generation.expired-key-refused",
    "retirement.refuses-primary-dek",
    "retirement.refuses-referenced-kek",
    "rotation.kek",
    "rotation.rewrap-is-not-reencrypt",
    "retirement.kek-unusable",
    "retirement.kek-zeroized",
    "retirement.refuses-referenced-dek",
    "rotation.dek",
    "rotation.reencrypt-changes-ciphertext",
    "retirement.retired-dek-unusable",
    "retirement.dek-zeroized",
    "recovery.after-restart",
    "recovery.wrong-passphrase",
    "recovery.tampered-envelope",
    "recovery.missing-envelope",
    "recovery.retired-envelope",
    "tamper.ciphertext",
    "tamper.cross-artifact-aad",
    "journal.hash-chain",
    "journal.required-operations",
    "evidence.no-key-material",
];

pub const SOURCE_MARKERS: [(&str, &[&str]); 4] = [
    (
        "botserver/crates/botsecurity-crypto/src/encryption/mod.rs",
        &["Aes256Gcm", "key_rotation_days", "envelope_encryption", "EncryptedData", "key_lifecycle_tests"],
    ),
    (
        "botserver/crates/botsecurity-crypto/src/encryption/initialize.rs",
        &["rotate_keys", "encrypt_with_envelope", "decrypt_with_envelope", "remove_expired_keys"],
    ),
    (
        "botserver/crates/botsecurity-crypto/src/encryption/generate.rs",
        &["generate_primary", "is_expired", "is_valid"],
    ),
    (
        "botserver/crates/botsecurity-crypto/src/encryption/key_lifecycle_tests.rs",
        &[
            "generation_creates_independent_primary_kek_and_dek",
            "a_keyless_restart_recovers_from_escrowed_material_or_fails_closed",
            "retiring_a_referenced_kek_fails_closed_without_rewrap",
        ],
    ),
];

pub const SECRET_FIELD_NAMES: [&str; 7] = [
    "material",
    "key_data",
    "key_bytes",
    "plaintext",
    "passphrase",
    "recovery_secret",
    "private_key",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LifecycleError {
    pub code: String,
    pub detail: String,
}

impl LifecycleError {
    pub fn new(code: &str, detail: impl Into<String>) -> Self {
        Self { code: code.to_string(), detail: detail.into() }
    }
}

impl fmt::Display for LifecycleError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.code, self.detail)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvidenceError(pub String);

impl fmt::Display for EvidenceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

pub fn sha256_hex(data: &[u8]) -> String {
    hex(&super::crypto::sha256(data))
}

pub fn digest_of(value: &Value) -> String {
    sha256_hex(canonical(value).as_bytes())
}

pub fn derive_recovery_key(passphrase: &[u8], salt: &[u8]) -> Result<Vec<u8>, String> {
    Ok(scrypt(passphrase, salt, 1 << 14, 8, 1, KEY_BYTES))
}

pub fn artifact_aad(artifact_id: &str, kind: &str, dek_id: &str, version: i64) -> Vec<u8> {
    canonical(&json!({
        "aad": "office-artifact",
        "artifact_id": artifact_id,
        "kind": kind,
        "dek_id": dek_id,
        "version": version,
    }))
    .into_bytes()
}

pub fn wrap_aad(dek_id: &str, kek_id: &str, version: i64) -> Vec<u8> {
    canonical(&json!({
        "aad": "dek-wrap",
        "dek_id": dek_id,
        "kek_id": kek_id,
        "version": version,
    }))
    .into_bytes()
}

pub fn recovery_aad(envelope_id: &str, kek_id: &str, salt_b64: &str) -> Vec<u8> {
    canonical(&json!({
        "aad": "kek-recovery",
        "envelope_id": envelope_id,
        "kek_id": kek_id,
        "salt": salt_b64,
    }))
    .into_bytes()
}

pub struct Journal {
    pub at: String,
    pub entries: Vec<Value>,
}

impl Journal {
    pub fn new(at: &str) -> Self {
        Self { at: at.to_string(), entries: Vec::new() }
    }

    pub fn append(&mut self, op: &str, result: &str, detail: Value) -> Value {
        let seq = (self.entries.len() + 1) as i64;
        let prev = self.head();
        let clean_detail = if detail.is_object() && detail.as_object().map(|m| m.is_empty()).unwrap_or(false) {
            json!({})
        } else if detail.is_null() {
            json!({})
        } else {
            detail
        };
        let body = json!({
            "seq": seq,
            "at": self.at,
            "op": op,
            "result": result,
            "detail": clean_detail,
            "prev": prev,
        });
        let digest = digest_of(&body);
        let mut entry = body;
        if let Value::Object(map) = &mut entry {
            map.insert("digest".to_string(), Value::String(digest));
        }
        self.entries.push(entry.clone());
        entry
    }

    pub fn head(&self) -> String {
        match self.entries.last().and_then(|entry| entry.get("digest")).and_then(Value::as_str) {
            Some(digest) => digest.to_string(),
            None => GENESIS.to_string(),
        }
    }

    pub fn verify(&self, entries: Option<&[Value]>) -> Vec<String> {
        let items: &[Value] = entries.unwrap_or(&self.entries);
        let mut problems = Vec::new();
        let mut previous = GENESIS.to_string();
        for (zero, entry) in items.iter().enumerate() {
            let index = zero + 1;
            let object = match entry.as_object() {
                Some(object) => object,
                None => {
                    problems.push(format!("entry {index} is not an object"));
                    continue;
                }
            };
            let seq_ok = object.get("seq").and_then(Value::as_i64) == Some(index as i64);
            if !seq_ok {
                let repr = py_repr(object.get("seq").unwrap_or(&Value::Null));
                problems.push(format!("entry {index} has seq {repr}"));
            }
            if object.get("prev") != Some(&Value::String(previous.clone())) {
                problems.push(format!("entry {index} has a broken prev link"));
            }
            let mut body = Map::new();
            for key in ["seq", "at", "op", "result", "detail", "prev"] {
                body.insert(key.to_string(), object.get(key).cloned().unwrap_or(Value::Null));
            }
            let expected = digest_of(&Value::Object(body));
            if object.get("digest").and_then(Value::as_str) != Some(expected.as_str()) {
                problems.push(format!("entry {index} digest does not match its body"));
            }
            previous = object
                .get("digest")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
        }
        problems
    }
}

pub fn py_repr(value: &Value) -> String {
    match value {
        Value::Null => "None".to_string(),
        Value::Bool(true) => "True".to_string(),
        Value::Bool(false) => "False".to_string(),
        Value::String(text) => format!("'{text}'"),
        other => other.to_string(),
    }
}

pub fn all_keys(value: &Value) -> HashSet<String> {
    let mut found = HashSet::new();
    collect_keys(value, &mut found);
    found
}

fn collect_keys(value: &Value, found: &mut HashSet<String>) {
    match value {
        Value::Object(map) => {
            for (key, item) in map {
                found.insert(key.clone());
                collect_keys(item, found);
            }
        }
        Value::Array(items) => {
            for item in items {
                collect_keys(item, found);
            }
        }
        _ => {}
    }
}

pub struct KeyInner {
    pub id: String,
    pub purpose: String,
    pub material: Vec<u8>,
    pub created_at: String,
    pub expires_at: Option<String>,
    pub state: String,
    pub retired_at: Option<String>,
    pub is_primary: bool,
}

#[derive(Clone)]
pub struct Key {
    pub inner: Rc<RefCell<KeyInner>>,
}

impl Key {
    pub fn new(
        id: String,
        purpose: &str,
        material: Vec<u8>,
        created_at: String,
        expires_at: Option<String>,
        is_primary: bool,
    ) -> Self {
        Self {
            inner: Rc::new(RefCell::new(KeyInner {
                id,
                purpose: purpose.to_string(),
                material,
                created_at,
                expires_at,
                state: "active".to_string(),
                retired_at: None,
                is_primary,
            })),
        }
    }

    pub fn id(&self) -> String {
        self.inner.borrow().id.clone()
    }

    pub fn purpose(&self) -> String {
        self.inner.borrow().purpose.clone()
    }

    pub fn created_at(&self) -> String {
        self.inner.borrow().created_at.clone()
    }

    pub fn expires_at(&self) -> Option<String> {
        self.inner.borrow().expires_at.clone()
    }

    pub fn state(&self) -> String {
        self.inner.borrow().state.clone()
    }

    pub fn material_bytes(&self) -> Result<Vec<u8>, LifecycleError> {
        let inner = self.inner.borrow();
        if inner.material.len() != KEY_BYTES {
            return Err(LifecycleError::new(
                "key_material_destroyed",
                format!("key {} no longer holds {} bytes", inner.id, KEY_BYTES),
            ));
        }
        Ok(inner.material.clone())
    }

    pub fn expired(&self, at: i64) -> bool {
        let expires = self.expires_at();
        match expires {
            Some(value) => match parse_iso(&value) {
                Ok(expiry) => at > expiry,
                Err(_) => false,
            },
            None => false,
        }
    }

    pub fn destroy(&self) {
        let mut inner = self.inner.borrow_mut();
        for byte in &mut inner.material {
            *byte = 0;
        }
        inner.material.clear();
    }

    pub fn material_len(&self) -> usize {
        self.inner.borrow().material.len()
    }
}

#[derive(Clone, Debug)]
pub struct Artifact {
    pub artifact_id: String,
    pub kind: String,
    pub version: i64,
    pub dek_id: String,
    pub nonce: String,
    pub ciphertext: String,
    pub ciphertext_sha256: String,
    pub plaintext_sha256: String,
    pub sealed_at: String,
}

impl Artifact {
    pub fn to_value(&self) -> Value {
        json!({
            "artifact_id": self.artifact_id,
            "kind": self.kind,
            "version": self.version,
            "dek_id": self.dek_id,
            "nonce": self.nonce,
            "ciphertext": self.ciphertext,
            "ciphertext_sha256": self.ciphertext_sha256,
            "plaintext_sha256": self.plaintext_sha256,
            "sealed_at": self.sealed_at,
        })
    }
}

#[derive(Clone, Debug)]
pub struct WrappedDEK {
    pub dek_id: String,
    pub kek_id: String,
    pub version: i64,
    pub nonce: String,
    pub ciphertext: String,
    pub wrapper_sha256: String,
}

impl WrappedDEK {
    pub fn to_value(&self) -> Value {
        json!({
            "dek_id": self.dek_id,
            "kek_id": self.kek_id,
            "version": self.version,
            "nonce": self.nonce,
            "ciphertext": self.ciphertext,
            "wrapper_sha256": self.wrapper_sha256,
        })
    }
}

#[derive(Clone, Debug)]
pub struct RecoveryEnvelope {
    pub envelope_id: String,
    pub kek_id: String,
    pub label: String,
    pub salt: String,
    pub nonce: String,
    pub ciphertext: String,
    pub created_at: String,
    pub kek_created_at: String,
    pub kek_expires_at: Option<String>,
    pub state: String,
    pub retired_at: Option<String>,
}

impl RecoveryEnvelope {
    pub fn to_value(&self) -> Value {
        json!({
            "envelope_id": self.envelope_id,
            "kek_id": self.kek_id,
            "label": self.label,
            "salt": self.salt,
            "nonce": self.nonce,
            "ciphertext": self.ciphertext,
            "created_at": self.created_at,
            "kek_created_at": self.kek_created_at,
            "kek_expires_at": self.kek_expires_at,
            "state": self.state,
            "retired_at": self.retired_at,
        })
    }
}

