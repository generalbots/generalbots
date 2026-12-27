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

use super::model::{
    AppliedOperation, CollabError, CollabKey, CollabRecord, ModelRevision, MAX_MODEL_BYTES,
};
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
    if record.model.version > 0 && !record.model.model.is_null() {
        record.model.history.push(ModelRevision {
            version: record.model.version,
            model: record.model.model.clone(),
        });
        trim_history(&mut record.model.history);
    }
    record.model.version += 1;
    record.model.model = model;
    record.model.updated_at = super::model::timestamp(now);
    record.model.updated_by = author.to_string();
    persist(store, key, &record).await?;
    Ok(record)
}

/// A stable, block-addressed edit that can be rebased over edits to other
/// blocks.  Unlike the legacy full-model PUT this never overwrites a stale
/// document head and is idempotent by `operation_id`.
pub async fn replace_block(
    store: &dyn CollabStateStore,
    key: &CollabKey,
    base_version: i64,
    operation_id: &str,
    block_id: &str,
    base_text: &str,
    replacement: &str,
    author: &str,
    role: Role,
    now: DateTime<Utc>,
) -> Result<CollabRecord, CollabError> {
    if operation_id.trim().is_empty() || operation_id.len() > 160 || block_id.trim().is_empty() {
        return Err(CollabError::InvalidModel);
    }
    if base_text.len() > MAX_MODEL_BYTES
        || replacement.len() > MAX_MODEL_BYTES
        || base_text.len().saturating_add(replacement.len()) > MAX_MODEL_BYTES
    {
        return Err(CollabError::ModelTooLarge);
    }
    let mut record = read_record(store, key).await?;
    require(&record.permissions.matrix, role, Capability::Edit)?;

    if let Some(previous) = record
        .model
        .operations
        .iter()
        .find(|operation| operation.operation_id == operation_id)
    {
        if previous.actor == author
            && previous.base_version == base_version
            && previous.block_id == block_id
            && previous.base_text == base_text
            && previous.replacement == replacement
        {
            return Ok(record);
        }
        return Err(CollabError::OperationIdReuse {
            operation_id: operation_id.to_string(),
        });
    }

    // Retain the head the operation was authored against.  This is done for
    // typed edits too (not only legacy PUTs), otherwise a second offline edit
    // based on the same revision could not find its rebase snapshot.
    if record.model.version > 0 && !record.model.model.is_null()
        && !record.model.history.iter().any(|revision| revision.version == record.model.version)
    {
        record.model.history.push(ModelRevision {
            version: record.model.version,
            model: record.model.model.clone(),
        });
        trim_history(&mut record.model.history);
    }

    let base_model = if base_version == record.model.version {
        Some(&record.model.model)
    } else {
        record
            .model
            .history
            .iter()
            .find(|revision| revision.version == base_version)
            .map(|revision| &revision.model)
    };
    let Some(base_model) = base_model else {
        return Err(CollabError::OperationConflict {
            kind: "missing_history",
            current_version: record.model.version,
            block_id: block_id.to_string(),
            current_text: None,
            base_text: base_text.to_string(),
            proposed_text: replacement.to_string(),
        });
    };
    let base_value = block_text(base_model, block_id);
    if base_value.is_none() {
        return Err(CollabError::OperationConflict {
            kind: "missing_target",
            current_version: record.model.version,
            block_id: block_id.to_string(),
            current_text: block_text(&record.model.model, block_id),
            base_text: base_text.to_string(),
            proposed_text: replacement.to_string(),
        });
    }
    if base_value.as_deref() != Some(base_text) {
        return Err(CollabError::OperationConflict {
            kind: "base_mismatch",
            current_version: record.model.version,
            block_id: block_id.to_string(),
            current_text: block_text(&record.model.model, block_id),
            base_text: base_text.to_string(),
            proposed_text: replacement.to_string(),
        });
    }
    let current_value = block_text(&record.model.model, block_id);
    if current_value.is_none() {
        return Err(CollabError::OperationConflict {
            kind: "missing_target",
            current_version: record.model.version,
            block_id: block_id.to_string(),
            current_text: None,
            base_text: base_text.to_string(),
            proposed_text: replacement.to_string(),
        });
    }
    if current_value.as_deref() != Some(base_text) {
        return Err(CollabError::OperationConflict {
            kind: "same_block",
            current_version: record.model.version,
            block_id: block_id.to_string(),
            current_text: current_value,
            base_text: base_text.to_string(),
            proposed_text: replacement.to_string(),
        });
    }
    if !replace_block_text(&mut record.model.model, block_id, replacement) {
        return Err(CollabError::OperationConflict {
            kind: "missing_target",
            current_version: record.model.version,
            block_id: block_id.to_string(),
            current_text: None,
            base_text: base_text.to_string(),
            proposed_text: replacement.to_string(),
        });
    }
    record.model.version += 1;
    record.model.updated_at = super::model::timestamp(now);
    record.model.updated_by = author.to_string();
    record.model.operations.push(AppliedOperation {
        operation_id: operation_id.to_string(),
        actor: author.to_string(),
        base_version,
        block_id: block_id.to_string(),
        base_text: base_text.to_string(),
        replacement: replacement.to_string(),
        resulting_version: record.model.version,
    });
    trim_operations(&mut record.model.operations);
    persist(store, key, &record).await?;
    Ok(record)
}

fn trim_history(history: &mut Vec<ModelRevision>) {
    const LIMIT: usize = 64;
    if history.len() > LIMIT {
        history.drain(0..history.len() - LIMIT);
    }
}

fn trim_operations(operations: &mut Vec<AppliedOperation>) {
    const LIMIT: usize = 256;
    if operations.len() > LIMIT {
        operations.drain(0..operations.len() - LIMIT);
    }
}

fn block_text(model: &serde_json::Value, block_id: &str) -> Option<String> {
    let blocks = model
        .get("blocks")
        .or_else(|| model.get("doc").and_then(|doc| doc.get("blocks")))?
        .as_array()?;
    blocks.iter().find_map(|block| {
        (block.get("id")?.as_str()? == block_id)
            .then(|| block.get("text").and_then(serde_json::Value::as_str).unwrap_or_default().to_string())
    })
}

fn replace_block_text(model: &mut serde_json::Value, block_id: &str, replacement: &str) -> bool {
    let blocks_value = if model.get("blocks").is_some() {
        model.get_mut("blocks")
    } else {
        model.get_mut("doc").and_then(|doc| doc.get_mut("blocks"))
    };
    let Some(blocks) = blocks_value.and_then(serde_json::Value::as_array_mut) else {
        return false;
    };
    let Some(block) = blocks.iter_mut().find(|block| block.get("id").and_then(serde_json::Value::as_str) == Some(block_id)) else {
        return false;
    };
    if let Some(text) = block.get_mut("text") {
        *text = serde_json::Value::String(replacement.to_string());
    } else if let Some(object) = block.as_object_mut() {
        object.insert("text".to_string(), serde_json::Value::String(replacement.to_string()));
    }
    true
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
