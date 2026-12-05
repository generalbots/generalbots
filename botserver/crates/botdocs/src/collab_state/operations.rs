//! #3209 — the write rules for the co-editing record.
//!
//! Every mutation is the same three steps: read the record, authorize the
//! caller against the persisted permissions matrix, then compare `base_version`
//! with the stored version. The order matters — authorization runs before the
//! version check so a caller with no capability learns nothing about how far
//! the document has moved.
//!
//! Pure over the [`CollabStateStore`] trait and an explicit `now`, so the tests
//! exercise the exact code the handlers run without a database, a server or a
//! clock.

use chrono::{DateTime, Utc};

use crate::access_control::Role;

use super::model::{CollabError, CollabKey, CollabRecord, MAX_MODEL_BYTES};
use super::permissions::{Capability, PermissionsMatrix};
use super::review::{required_capability, ReviewStatus};
use super::store::{read_record, CollabStateStore};

/// Persists a structured document model under `base_version`.
///
/// * capability: `edit`
/// * stale `base_version` → [`CollabError::StaleVersion`] (HTTP 409)
pub async fn put_model(
    store: &dyn CollabStateStore,
    key: &CollabKey,
    base_version: i64,
    model: serde_json::Value,
    author: &str,
    role: Role,
    now: DateTime<Utc>,
) -> Result<CollabRecord, CollabError> {
    if !model.is_object() {
        return Err(CollabError::InvalidModel);
    }
    let encoded = serde_json::to_vec(&model)
        .map_err(|error| CollabError::Store(format!("encode document model: {error}")))?;
    if encoded.len() > MAX_MODEL_BYTES {
        return Err(CollabError::ModelTooLarge);
    }

    let mut record = read_record(store, key).await?;
    require(&record.permissions.matrix, role, Capability::Edit)?;
    if base_version != record.model.version {
        return Err(CollabError::StaleVersion {
            current_version: record.model.version,
        });
    }
    record.model.version += 1;
    record.model.model = model;
    record.model.updated_at = super::model::timestamp(now);
    record.model.updated_by = author.to_string();
    persist(store, key, &record).await?;
    Ok(record)
}

/// Moves the review status through the allowed-transition table.
///
/// * unknown `from`/`to` word or a pair outside the table → 400
/// * `base_version` behind the stored one → 409
/// * `from` no longer the stored status → 409 (the document moved while the
///   caller was deciding)
/// * role missing the transition's capability → 403
pub async fn transition_review(
    store: &dyn CollabStateStore,
    key: &CollabKey,
    from: &str,
    to: &str,
    base_version: i64,
    reviewer: &str,
    comment: &str,
    role: Role,
    now: DateTime<Utc>,
) -> Result<CollabRecord, CollabError> {
    let Some(from_status) = ReviewStatus::parse(from) else {
        return Err(CollabError::InvalidTransition {
            from: from.to_string(),
            to: to.to_string(),
        });
    };
    let Some(to_status) = ReviewStatus::parse(to) else {
        return Err(CollabError::InvalidTransition {
            from: from.to_string(),
            to: to.to_string(),
        });
    };
    let Some(capability) = required_capability(from_status, to_status) else {
        return Err(CollabError::InvalidTransition {
            from: from_status.as_str().to_string(),
            to: to_status.as_str().to_string(),
        });
    };

    let mut record = read_record(store, key).await?;
    require(&record.permissions.matrix, role, capability)?;
    if base_version != record.review.version {
        return Err(CollabError::StaleVersion {
            current_version: record.review.version,
        });
    }
    if record.review.status != from_status {
        // Same 409 as a version race: the caller's `from` is no longer true.
        return Err(CollabError::StaleVersion {
            current_version: record.review.version,
        });
    }
    record.review.apply(to_status, reviewer, comment, now);
    persist(store, key, &record).await?;
    Ok(record)
}

/// Replaces the permissions matrix.
///
/// * capability: `manage` on the **stored** matrix (the new matrix cannot grant
///   the right it is being written with)
/// * owner row is normalised to all-true
/// * stale `base_version` → 409
pub async fn put_permissions(
    store: &dyn CollabStateStore,
    key: &CollabKey,
    base_version: i64,
    mut matrix: PermissionsMatrix,
    author: &str,
    role: Role,
    now: DateTime<Utc>,
) -> Result<CollabRecord, CollabError> {
    let mut record = read_record(store, key).await?;
    require(&record.permissions.matrix, role, Capability::Manage)?;
    if base_version != record.permissions.version {
        return Err(CollabError::StaleVersion {
            current_version: record.permissions.version,
        });
    }
    matrix.normalize();
    record.permissions.apply(matrix, author, now);
    persist(store, key, &record).await?;
    Ok(record)
}

/// Authorization helper: the stored matrix says whether `role` may act.
fn require(matrix: &PermissionsMatrix, role: Role, capability: Capability) -> Result<(), CollabError> {
    if matrix.allows(role, capability) {
        Ok(())
    } else {
        Err(CollabError::NotPermitted(capability.as_str()))
    }
}

/// Writes a record, turning a store failure into the sanitized error variant.
async fn persist(
    store: &dyn CollabStateStore,
    key: &CollabKey,
    record: &CollabRecord,
) -> Result<(), CollabError> {
    let bytes = record.encode()?;
    store
        .write(key, bytes)
        .await
        .map_err(CollabError::Store)
}
