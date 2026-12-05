//! Signed workbook snapshots (#3198).
//!
//! The browser used to keep `{ hash, when, localOnly: true }` in
//! `localStorage`, hashed with a 32-bit FNV-1a: anyone could forge or edit the
//! record and the "verified" badge meant nothing. The server now computes the
//! digest of the workbook governance rules, stores it inside the workbook (the
//! same `policy` document #3197 introduced), and verifies it on demand — so the
//! verdict a reviewer reads is the server's, not a local flag.
//!
//! Two algorithms share one wire shape:
//!
//! | Algorithm | Signature | When |
//! |-----------|-----------|------|
//! | `hmac-sha256` | keyed digest | `GB_SHEET_SNAPSHOT_SECRET` is configured |
//! | `sha256` | plain digest of the canonical JSON | no server secret |
//!
//! The record carries its algorithm, so a snapshot signed before a secret was
//! configured stays verifiable with the digest it was created with.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::enterprise_policy::EnterprisePolicy;

/// Version of the signed snapshot document.
pub const SNAPSHOT_VERSION: u32 = 1;
/// Unkeyed canonical digest (no configured server secret).
pub const ALGORITHM_SHA256: &str = "sha256";
/// Keyed digest used once a server secret is configured.
pub const ALGORITHM_HMAC_SHA256: &str = "hmac-sha256";
/// Shortest server secret accepted before HMAC signing is enabled.
pub const MIN_SECRET_LEN: usize = 16;

/// A signed record of the governance rules at one instant.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkbookSnapshot {
    pub version: u32,
    /// Hex SHA-256 of the canonical rules document.
    pub hash: String,
    /// Hex signature: HMAC-SHA256 when keyed, otherwise the same digest.
    pub signature: String,
    /// [`ALGORITHM_SHA256`] or [`ALGORITHM_HMAC_SHA256`].
    pub algorithm: String,
    pub created_at: DateTime<Utc>,
    /// Server-derived identity of the caller who created the snapshot.
    pub created_by: String,
}

impl WorkbookSnapshot {
    /// True when the stored record uses the keyed algorithm.
    #[must_use]
    pub fn is_keyed(&self) -> bool {
        self.algorithm == ALGORITHM_HMAC_SHA256
    }
}

/// The canonical rules document a snapshot covers.
///
/// Deliberately excludes the audit trail, the provenance and the snapshot
/// itself: those change without the governance rules changing. `serde_json`
/// keeps object keys in a sorted map, and the domain list is sorted here, so
/// the same rules always serialize to the same bytes.
#[must_use]
pub fn canonical_rules(policy: &EnterprisePolicy) -> String {
    let mut domains = policy.internal_domains.clone();
    domains.sort();
    let mut allowances = BTreeMap::new();
    for (key, value) in &policy.protection.allowances {
        allowances.insert(key.clone(), *value);
    }
    let document = serde_json::json!({
        "version": policy.version,
        "classification": {
            "level": policy.classification.level,
            "exportPolicy": policy.classification.export_policy,
        },
        "watermark": {
            "required": policy.watermark.required,
            "text": policy.watermark.text.as_str(),
        },
        "externalShare": policy.external_share,
        "internalDomains": domains,
        "audit": {
            "retentionDays": policy.audit.retention_days,
            "onExport": policy.audit.on_export,
        },
        "protection": {
            "scope": policy.protection.scope,
            "target": policy.protection.target.as_str(),
            "locked": policy.protection.locked,
            "allowances": allowances,
        },
    });
    match serde_json::to_string(&document) {
        Ok(text) => text,
        Err(error) => {
            // A document of strings, bools and numbers always serializes; log
            // and fall back to an empty object instead of aborting the request.
            log::error!("workbook snapshot: canonical rules could not be serialized: {error}");
            "{}".to_string()
        }
    }
}

/// Hex SHA-256 of the canonical rules.
#[must_use]
pub fn digest(canonical: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(canonical.as_bytes());
    hex::encode(hasher.finalize())
}

/// Hex HMAC-SHA256 of the canonical rules. `None` only if the key cannot be
/// initialised, which no string length can cause.
#[must_use]
pub fn hmac_digest(secret: &str, canonical: &str) -> Option<String> {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).ok()?;
    mac.update(canonical.as_bytes());
    Some(hex::encode(mac.finalize().into_bytes()))
}

/// Builds the signed record for `policy` at `at`.
#[must_use]
pub fn create(
    policy: &EnterprisePolicy,
    by: &str,
    at: DateTime<Utc>,
    secret: Option<&str>,
) -> WorkbookSnapshot {
    let canonical = canonical_rules(policy);
    let hash = digest(&canonical);
    match secret.and_then(|key| hmac_digest(key, &canonical)) {
        Some(signature) => WorkbookSnapshot {
            version: SNAPSHOT_VERSION,
            hash,
            signature,
            algorithm: ALGORITHM_HMAC_SHA256.to_string(),
            created_at: at,
            created_by: by.to_string(),
        },
        None => WorkbookSnapshot {
            version: SNAPSHOT_VERSION,
            hash: hash.clone(),
            signature: hash,
            algorithm: ALGORITHM_SHA256.to_string(),
            created_at: at,
            created_by: by.to_string(),
        },
    }
}

/// Recomputes the signature of the current rules and compares it with the
/// stored one. The comparison is constant-time so a caller cannot learn the
/// signature byte by byte.
#[must_use]
pub fn verify(policy: &EnterprisePolicy, stored: &WorkbookSnapshot, secret: Option<&str>) -> bool {
    let canonical = canonical_rules(policy);
    let expected = if stored.algorithm == ALGORITHM_HMAC_SHA256 {
        match secret.and_then(|key| hmac_digest(key, &canonical)) {
            Some(value) => value,
            None => return false,
        }
    } else {
        digest(&canonical)
    };
    constant_time_eq(expected.as_bytes(), stored.signature.as_bytes())
        && constant_time_eq(digest(&canonical).as_bytes(), stored.hash.as_bytes())
}

/// Byte comparison whose duration does not depend on the first differing byte.
#[must_use]
pub fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut diff = 0u8;
    for (a, b) in left.iter().zip(right.iter()) {
        diff |= a ^ b;
    }
    diff == 0
}

#[cfg(test)]
#[path = "workbook_snapshot_tests.rs"]
mod workbook_snapshot_tests;
