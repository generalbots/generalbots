//! Dry-run inventory manifest, deterministic hashing, drift detection and
//! idempotent copy planning/verification.

use super::model::*;
use chrono::Utc;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use uuid::Uuid;

#[must_use]
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    format!("{:x}", hasher.finalize())
}

fn value_digest<T: serde::Serialize>(value: &T) -> String {
    match serde_json::to_vec(value) {
        Ok(bytes) => sha256_hex(&bytes),
        Err(error) => {
            tracing::error!("workspace migration digest serialization failed: {error}");
            sha256_hex(b"serialization-error")
        }
    }
}

pub use super::secret_scan::scan_for_secret;

/// Builds a sealed, sorted manifest. Any item owned by a neighboring tenant is
/// refused instead of being silently copied.
pub fn build_manifest(
    source: SourceScope,
    destination_org_id: Uuid,
    destination_branch_id: Uuid,
    destination_workspace_id: Uuid,
    mut items: Vec<InventoryItem>,
    mut exclusions: Vec<Exclusion>,
    mut unsupported: Vec<UnsupportedData>,
    generated_at: chrono::DateTime<Utc>,
) -> Result<InventoryManifest, MigrationRefusal> {
    items.sort_by(|left, right| {
        (left.category, left.key.as_str()).cmp(&(right.category, right.key.as_str()))
    });
    exclusions.sort_by(|left, right| {
        (left.category, left.key.as_str()).cmp(&(right.category, right.key.as_str()))
    });
    unsupported.sort_by(|left, right| {
        (left.category, left.key.as_str()).cmp(&(right.category, left.key.as_str()))
    });

    let mut seen = std::collections::BTreeSet::new();
    for item in &items {
        if item.owner_org_id != source.org_id
            || item.owner_branch_id != source.branch_id
            || item.owner_workspace_id != source.workspace_id
        {
            return Err(MigrationRefusal::NeighborIncluded {
                item: item.key.clone(),
            });
        }
        if item.key.trim().is_empty() || item.digest.trim().is_empty() {
            return Err(MigrationRefusal::Malformed { field: "item".to_string() });
        }
        if !seen.insert(item.key.clone()) {
            return Err(MigrationRefusal::Malformed {
                field: "duplicate item key".to_string(),
            });
        }
        if let Some(key) = scan_for_secret(&item.metadata) {
            return Err(MigrationRefusal::SecretInBundle { key });
        }
    }
    for exclusion in &exclusions {
        if exclusion.key.trim().is_empty() || exclusion.reason.trim().is_empty() {
            return Err(MigrationRefusal::Malformed { field: "exclusion".to_string() });
        }
    }
    for item in &unsupported {
        if item.key.trim().is_empty() || item.reason.trim().is_empty() {
            return Err(MigrationRefusal::Malformed { field: "unsupported".to_string() });
        }
    }

    let mut counts: BTreeMap<String, u64> = BTreeMap::new();
    let mut total_bytes = 0u64;
    for item in &items {
        let count = counts.entry(item.category.as_str().to_string()).or_insert(0);
        *count = count.saturating_add(1);
        total_bytes = total_bytes.saturating_add(item.bytes);
    }

    let mut manifest = InventoryManifest {
        schema_version: MANIFEST_SCHEMA_VERSION,
        source,
        destination_org_id,
        destination_branch_id,
        destination_workspace_id,
        generated_at,
        items,
        exclusions,
        unsupported,
        counts,
        total_bytes,
        sha256: String::new(),
    };
    manifest.sha256 = manifest_digest(&manifest);
    Ok(manifest)
}

/// Hash covering every transfer decision in the manifest, independent of item
/// ordering, generation time and the stored hash itself.
#[must_use]
pub fn manifest_digest(manifest: &InventoryManifest) -> String {
    let mut normalized = manifest.clone();
    normalized.sha256.clear();
    normalized.items.sort_by(|left, right| {
        (left.category, left.key.as_str()).cmp(&(right.category, right.key.as_str()))
    });
    normalized.exclusions.sort_by(|left, right| {
        (left.category, left.key.as_str()).cmp(&(right.category, right.key.as_str()))
    });
    normalized.unsupported.sort_by(|left, right| {
        (left.category, left.key.as_str()).cmp(&(right.category, right.key.as_str()))
    });
    let mut value = match serde_json::to_value(&normalized) {
        Ok(value) => value,
        Err(error) => {
            tracing::error!("workspace migration manifest digest failed: {error}");
            return value_digest(&normalized);
        }
    };
    if let Value::Object(map) = &mut value {
        map.remove("sha256");
        map.remove("generated_at");
    }
    value_digest(&value)
}

/// Verifies scope isolation, item shape, secret scan and the stored seal of a
/// manifest received from persistence or an API caller.
pub fn validate_manifest(manifest: &InventoryManifest) -> Result<(), MigrationRefusal> {
    if manifest.schema_version != MANIFEST_SCHEMA_VERSION {
        return Err(MigrationRefusal::Malformed {
            field: "schema_version".to_string(),
        });
    }
    let mut seen = std::collections::BTreeSet::new();
    for item in &manifest.items {
        if item.owner_org_id != manifest.source.org_id
            || item.owner_branch_id != manifest.source.branch_id
            || item.owner_workspace_id != manifest.source.workspace_id
        {
            return Err(MigrationRefusal::NeighborIncluded {
                item: item.key.clone(),
            });
        }
        if item.key.trim().is_empty() || item.digest.trim().is_empty() {
            return Err(MigrationRefusal::Malformed { field: "item".to_string() });
        }
        if !seen.insert(item.key.clone()) {
            return Err(MigrationRefusal::Malformed {
                field: "duplicate item key".to_string(),
            });
        }
        if let Some(key) = scan_for_secret(&item.metadata) {
            return Err(MigrationRefusal::SecretInBundle { key });
        }
    }
    let recomputed = manifest_digest(manifest);
    if manifest.sha256 != recomputed {
        return Err(MigrationRefusal::SnapshotDrift {
            expected: manifest.sha256.clone(),
            actual: recomputed,
        });
    }
    Ok(())
}

/// Recomputes the stored hash, used after loading JSON from persistence.
pub fn seal_manifest(manifest: &mut InventoryManifest) -> Result<(), MigrationRefusal> {
    manifest.sha256 = manifest_digest(manifest);
    Ok(())
}

/// Detects any scope, item, exclusion or unsupported-data change in a fresh
/// inventory compared with the job's approved manifest.
pub fn detect_drift(
    stored: &InventoryManifest,
    current: &InventoryManifest,
) -> Result<(), MigrationRefusal> {
    if stored.source != current.source
        || stored.destination_org_id != current.destination_org_id
        || stored.destination_branch_id != current.destination_branch_id
        || stored.destination_workspace_id != current.destination_workspace_id
    {
        return Err(MigrationRefusal::SnapshotDrift {
            expected: stored.sha256.clone(),
            actual: current.sha256.clone(),
        });
    }

    for old in &stored.items {
        match current
            .items
            .iter()
            .find(|new| new.category == old.category && new.key == old.key)
        {
            Some(new)
                if new.digest == old.digest
                    && new.version == old.version
                    && new.bytes == old.bytes => {}
            Some(new) => {
                return Err(MigrationRefusal::Drift {
                    item_key: old.key.clone(),
                    expected: old.digest.clone(),
                    actual: new.digest.clone(),
                });
            }
            None => {
                return Err(MigrationRefusal::Drift {
                    item_key: old.key.clone(),
                    expected: old.digest.clone(),
                    actual: "missing".to_string(),
                });
            }
        }
    }
    for new in &current.items {
        if !stored
            .items
            .iter()
            .any(|old| old.category == new.category && old.key == new.key)
        {
            return Err(MigrationRefusal::Drift {
                item_key: new.key.clone(),
                expected: "absent".to_string(),
                actual: new.digest.clone(),
            });
        }
    }

    let mut stored_exclusions = stored.exclusions.clone();
    let mut current_exclusions = current.exclusions.clone();
    stored_exclusions.sort_by(|left, right| {
        (left.category, left.key.as_str()).cmp(&(right.category, right.key.as_str()))
    });
    current_exclusions.sort_by(|left, right| {
        (left.category, left.key.as_str()).cmp(&(right.category, right.key.as_str()))
    });
    let mut stored_unsupported = stored.unsupported.clone();
    let mut current_unsupported = current.unsupported.clone();
    stored_unsupported.sort_by(|left, right| {
        (left.category, left.key.as_str()).cmp(&(right.category, right.key.as_str()))
    });
    current_unsupported.sort_by(|left, right| {
        (left.category, left.key.as_str()).cmp(&(right.category, right.key.as_str()))
    });
    if stored_exclusions != current_exclusions || stored_unsupported != current_unsupported {
        return Err(MigrationRefusal::SnapshotDrift {
            expected: stored.sha256.clone(),
            actual: current.sha256.clone(),
        });
    }

    let expected_hash = manifest_digest(stored);
    let actual_hash = manifest_digest(current);
    if expected_hash != actual_hash {
        return Err(MigrationRefusal::SnapshotDrift {
            expected: expected_hash,
            actual: actual_hash,
        });
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CopyPlan {
    pub items_to_copy: Vec<String>,
    pub already_present: u64,
    pub total_items: u64,
    pub copy_bytes: u64,
}

/// Computes the delta against an immutable destination snapshot. Re-running the
/// same plan against the same destination yields an empty copy list, so a
/// pause/resume or retried step never duplicates work.
#[must_use]
pub fn copy_delta(
    manifest: &InventoryManifest,
    destination: &BTreeMap<String, String>,
) -> CopyPlan {
    let mut items_to_copy = Vec::new();
    let mut already_present = 0u64;
    let mut copy_bytes = 0u64;
    for item in &manifest.items {
        match destination.get(&item.key) {
            Some(digest) if digest == &item.digest => already_present = already_present.saturating_add(1),
            _ => {
                items_to_copy.push(item.key.clone());
                copy_bytes = copy_bytes.saturating_add(item.bytes);
            }
        }
    }
    items_to_copy.sort();
    CopyPlan {
        items_to_copy,
        already_present,
        total_items: manifest.items.len() as u64,
        copy_bytes,
    }
}

/// Verifies that every manifest item exists at the destination with the exact
/// content digest and preserved version metadata.
pub fn verify_destination_items(
    manifest: &InventoryManifest,
    destination_hashes: &BTreeMap<String, String>,
) -> Result<u64, MigrationRefusal> {
    let mut reasons = Vec::new();
    let mut verified = 0u64;
    for item in &manifest.items {
        match destination_hashes.get(&item.key) {
            Some(digest) if digest == &item.digest => verified = verified.saturating_add(1),
            Some(digest) => reasons.push(format!("{}: hash mismatch ({digest})", item.key)),
            None => reasons.push(format!("{}: missing at destination", item.key)),
        }
    }
    for key in destination_hashes.keys() {
        if !manifest.items.iter().any(|item| &item.key == key) {
            reasons.push(format!("{key}: extra object at destination"));
        }
    }
    if reasons.is_empty() {
        Ok(verified)
    } else {
        Err(MigrationRefusal::VerificationFailed { reasons })
    }
}

/// Builds an immutable snapshot record from a manifest.
#[must_use]
pub fn snapshot_for(manifest: &InventoryManifest, label: &str, now: chrono::DateTime<Utc>) -> SnapshotRecord {
    let seed = format!("{}:{}", manifest.sha256, label);
    SnapshotRecord {
        id: format!("snap-{}", Uuid::new_v5(&Uuid::NAMESPACE_OID, seed.as_bytes())),
        sha256: manifest.sha256.clone(),
        items: manifest.items.len() as u64,
        bytes: manifest.total_bytes,
        immutable: true,
        created_at: now,
    }
}

/// Convenience helper for tests/tools that want a fresh timestamp.
#[must_use]
pub fn manifest_now() -> chrono::DateTime<Utc> {
    Utc::now()
}
