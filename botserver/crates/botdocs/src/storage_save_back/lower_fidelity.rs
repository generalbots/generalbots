//! #4255 — a deliberate lower-fidelity DOCX rebuild is written as a distinct
//! sibling copy. The opened Drive source and its binding stay untouched so the
//! recoverable package is never replaced by regenerated text.

use super::payload::SaveBackOutcome;
use super::store::{SaveBackPolicy, SaveFidelity, object_version};
use super::write::{SaveBackPlan, SourceSaveBack};
use crate::storage_save_back_error::SaveBackError;
use crate::types_core::SaveTargetInfo;

/// Distinct sibling key for a lower-fidelity copy of `key`.
pub(super) fn regenerated_copy_key(key: &str) -> String {
    match key.rsplit_once('.') {
        Some((stem, extension))
            if !stem.is_empty() && !extension.is_empty() && !extension.contains('/') =>
        {
            format!("{stem}.regenerated.{extension}")
        }
        _ => format!("{key}.regenerated"),
    }
}

/// Write the explicitly requested rebuild to [`regenerated_copy_key`] without
/// touching the opened object or advancing its binding.
pub(super) async fn write_regenerated_copy(
    save_back: &SourceSaveBack<'_>,
    policy: &dyn SaveBackPolicy,
    plan: &SaveBackPlan,
) -> Result<SaveBackOutcome, SaveBackError> {
    let bucket = plan.binding.bucket.as_str();
    let source_key = plan.binding.key.as_str();
    let destination = regenerated_copy_key(source_key);
    let missing = SaveBackError::Missing {
        bucket: bucket.to_string(),
        key: source_key.to_string(),
    };
    // The source still has to exist and match the planned version: a rebuild
    // must never copy around a concurrent change to the opened file.
    let current = match save_back.store.metadata(bucket, source_key).await {
        Ok(Some(metadata)) => metadata,
        Ok(None) => return Err(missing),
        Err(error) => {
            log::warn!("docs save-back: metadata read failed for {bucket}/{source_key}: {error}");
            return Err(missing);
        }
    };
    let current_version = object_version(&current);
    if !plan.overwrite
        && !plan.previous_version.is_empty()
        && current_version != plan.previous_version
    {
        return Err(SaveBackError::Conflict {
            bucket: bucket.to_string(),
            key: source_key.to_string(),
            expected: plan.previous_version.clone(),
            current: current_version,
        });
    }

    policy.authorize(bucket, &destination)?;
    let previous_copy = save_back.store.metadata(bucket, &destination).await.ok().flatten();
    let previous_size = previous_copy.as_ref().map(|metadata| metadata.size).unwrap_or(0);
    let overwrote = previous_copy.is_some();
    policy.revoke(bucket, &destination).map_err(|error| {
        log::warn!("docs save-back: revoke failed for {bucket}/{destination}: {error}");
        SaveBackError::RevokeFailed {
            bucket: bucket.to_string(),
            key: destination.clone(),
        }
    })?;
    save_back
        .store
        .write(bucket, &destination, plan.bytes.clone(), plan.content_type)
        .await
        .map_err(|error| {
            log::warn!("docs save-back: write failed for {bucket}/{destination}: {error}");
            SaveBackError::WriteFailed {
                bucket: bucket.to_string(),
                key: destination.clone(),
            }
        })?;

    let stored = save_back.store.metadata(bucket, &destination).await.ok().flatten();
    let new_version = stored
        .as_ref()
        .map(object_version)
        .unwrap_or_else(|| format!("size:{}", plan.bytes.len()));
    let new_size = stored
        .as_ref()
        .map(|metadata| metadata.size)
        .unwrap_or(plan.bytes.len() as u64);
    let message = format!(
        "Saved a lower-fidelity copy to {destination} (rebuilt from the text model; formatting the model cannot express was not preserved); the opened file {source_key} was left untouched"
    );
    Ok(SaveBackOutcome {
        target: SaveTargetInfo {
            bucket: bucket.to_string(),
            path: destination,
            in_place: false,
        },
        overwrote,
        previous_size,
        new_size,
        previous_version: current_version,
        new_version,
        fidelity: SaveFidelity::Regenerated,
        fidelity_reason: plan.fidelity_reason.clone(),
        docx_patch: plan.patch.clone(),
        message,
    })
}
