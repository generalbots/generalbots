//! Persistence gate and source-version reconciliation for accepted Slides
//! imports (#2927, #3576, #4201).
//!
//! Both the new-deck path and the re-opened-Drive-source path go through this
//! module so a sanitized package can never be stored without its metadata row
//! (or vice versa), a failed new import leaves nothing behind, and a re-open
//! never silently mixes two revisions of the same Drive object.

use super::import_source::{
    import_storage_read_rejection, source_conflict_rejection, IncomingSource,
};
use crate::storage::{
    load_presentation_by_id, load_presentation_pptx_checked, load_source_binding,
    save_presentation_pptx, save_presentation_to_drive, save_source_binding,
    storage_failure_kind, DriveOps, StorageFailureKind, PRESENTATION_NOT_FOUND,
};
use crate::types::{presentation_revision, Presentation, SourceBinding, SourceConflict};
use axum::{http::StatusCode, Json};
use botsecurity_core::error_sanitizer::log_and_sanitize_json;
use chrono::Utc;

type Rejection = (StatusCode, Json<serde_json::Value>);

/// Storage failures are infrastructure errors: log the cause server-side and
/// answer with the shared sanitized envelope, never with a raw Drive error.
fn storage_rejection(error: &str, context: &str) -> Rejection {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(serde_json::json!({
            "error": log_and_sanitize_json(&error, context, None),
            "code": "slides_import_write_failed",
            "retryable": true
        })),
    )
}

/// Reconciles an incoming Drive-sourced import against an existing stable-id
/// deck. Returns `Ok(None)` when the id is genuinely new (caller creates it).
pub(super) async fn reopen_source<D: DriveOps>(
    drive: &D,
    user_id: &str,
    incoming: &Presentation,
    source: &IncomingSource,
    pptx_bytes: Option<&[u8]>,
    notices: Vec<crate::import_notice::SecurityNotice>,
) -> Result<Option<Json<serde_json::Value>>, Rejection> {
    let existing = match load_presentation_by_id(drive, user_id, &source.id).await {
        Ok(existing) => existing,
        Err(error) if error == PRESENTATION_NOT_FOUND => return Ok(None),
        // #3734 — a re-open that cannot read the edited deck must not rebuild
        // it from the original package and overwrite the edits.
        Err(error) => {
            log::warn!(
                "botslides::import: refusing to replace deck {}: read failed: {error}",
                source.id
            );
            return Err(import_storage_read_rejection(error));
        }
    };
    let current_revision = presentation_revision(&existing);
    let stored_binding = match load_source_binding(drive, user_id, &source.id).await {
        Ok(binding) => binding,
        Err(error) => {
            log::warn!(
                "botslides::import: source state unreadable for {}: {error}",
                source.id
            );
            return Err(import_storage_read_rejection(error));
        }
    };
    let adopted_legacy = stored_binding.is_none();
    let mut binding = match stored_binding {
        Some(binding) => binding,
        None => SourceBinding {
            bucket: existing
                .source_bucket
                .clone()
                .unwrap_or_else(|| source.bucket.clone()),
            path: existing
                .source_path
                .clone()
                .unwrap_or_else(|| source.path.clone()),
            model_revision: Some(current_revision),
            baseline_revision: Some(current_revision),
            // A legacy deck has no recorded baseline to prove it is clean.
            pending_edits: true,
            imported_at: Some(Utc::now()),
            ..SourceBinding::default()
        },
    };
    let recorded = binding.source_version();
    let changed = recorded.differs_from(&source.version);
    let pending = binding.has_pending_edits(current_revision);
    if changed && pending {
        log::warn!(
            "botslides::import: source {} changed with pending edits for deck {}",
            source.path,
            source.id
        );
        return Err(source_conflict_rejection(SourceConflict::for_reopen(
            &source.id,
            &source.bucket,
            &source.path,
            &recorded,
            &source.version,
            current_revision,
            binding.baseline_revision,
        )));
    }
    let now = Utc::now();
    binding.bucket = source.bucket.clone();
    binding.path = source.path.clone();
    if changed {
        binding.version = source.version.version.clone();
        binding.etag = source.version.etag.clone();
        binding.digest = source.version.digest.clone();
    } else {
        // Same content: keep older markers the incoming upload did not carry.
        if source.version.version.is_some() {
            binding.version = source.version.version.clone();
        }
        if source.version.etag.is_some() {
            binding.etag = source.version.etag.clone();
        }
        if source.version.digest.is_some() {
            binding.digest = source.version.digest.clone();
        }
    }
    binding.imported_at = binding.imported_at.or(Some(now));
    binding.updated_at = Some(now);
    binding.bytes_transferred = Some(source.bytes_transferred);
    binding.elapsed_ms = Some(source.elapsed_ms);
    binding.resolved_server_side = source.resolved_server_side;

    if changed {
        // Changed clean source: refresh the deck and its sanitized package.
        let mut refreshed = existing;
        let previous = refreshed.updated_at;
        refreshed.updated_at = if now.timestamp_millis() > previous.timestamp_millis() {
            now
        } else {
            previous + chrono::Duration::milliseconds(1)
        };
        refreshed.name = incoming.name.clone();
        refreshed.slides = incoming.slides.clone();
        refreshed.theme = incoming.theme.clone();
        refreshed.slide_size = incoming.slide_size;
        refreshed.classification = incoming.classification.clone();
        refreshed.sections = incoming.sections.clone();
        refreshed.source_bucket = Some(source.bucket.clone());
        refreshed.source_path = Some(source.path.clone());
        let new_revision = presentation_revision(&refreshed);
        binding.model_revision = Some(new_revision);
        binding.baseline_revision = Some(new_revision);
        binding.pending_edits = false;
        persist_import_with_source(
            Some(drive),
            user_id,
            &refreshed,
            pptx_bytes,
            notices,
            false,
            Some(&binding),
            "refreshed",
            true,
        )
        .await
        .map(Some)
    } else {
        // Same version: resume existing edits and preserve the kept package.
        let existing_package = match load_presentation_pptx_checked(drive, user_id, &source.id).await
        {
            Ok(package) => package,
            Err(error) => {
                log::warn!(
                    "botslides::import: preserved package unreadable for {}: {error}",
                    source.id
                );
                return Err(import_storage_read_rejection(error));
            }
        };
        let mut resumed = existing;
        if resumed.source_bucket.is_none() || resumed.source_path.is_none() {
            resumed.source_bucket = Some(source.bucket.clone());
            resumed.source_path = Some(source.path.clone());
        }
        if resumed.name.trim().is_empty() || resumed.name == "Untitled Presentation" {
            resumed.name = source.name.clone();
        }
        let stored_pptx = match pptx_bytes {
            Some(bytes) if existing_package.is_none() => Some(bytes),
            _ => None,
        };
        if adopted_legacy {
            binding.baseline_revision = Some(current_revision);
            binding.model_revision = Some(current_revision);
            binding.pending_edits = true;
        } else {
            let pending_now = binding.has_pending_edits(current_revision);
            if binding.baseline_revision.is_none() {
                binding.baseline_revision = Some(current_revision);
            }
            binding.model_revision = Some(current_revision);
            binding.pending_edits = pending_now;
        }
        persist_import_with_source(
            Some(drive),
            user_id,
            &resumed,
            stored_pptx,
            notices,
            false,
            Some(&binding),
            "resumed",
            false,
        )
        .await
        .map(Some)
    }
}

async fn restore_or_remove_package<D: DriveOps>(
    drive: &D,
    user_id: &str,
    presentation_id: &str,
    previous_package: Option<(String, Vec<u8>)>,
    had_new_package: bool,
) {
    if let Some((path, existing)) = previous_package {
        if let Err(restore) = drive
            .put_object(
                "gbo",
                &path,
                existing,
                "application/vnd.openxmlformats-officedocument.presentationml.presentation",
            )
            .await
        {
            log::error!("botslides::import: could not restore previous package {path}: {restore}");
        }
    } else if had_new_package {
        let path = crate::storage::get_presentation_pptx_path(user_id, presentation_id);
        if let Err(cleanup) = drive.delete_object("gbo", &path).await {
            log::warn!("botslides::import: could not remove partial {path}: {cleanup}");
        }
    }
}

/// The one persistence gate for every accepted import (#2927, #3576, #4201).
pub(super) async fn persist_import_with_source<D: DriveOps>(
    drive: Option<&D>,
    user_id: &str,
    presentation: &Presentation,
    pptx_bytes: Option<&[u8]>,
    notices: Vec<crate::import_notice::SecurityNotice>,
    create: bool,
    binding: Option<&SourceBinding>,
    source_state: &str,
    source_changed: bool,
) -> Result<Json<serde_json::Value>, Rejection> {
    if let Some(drive) = drive {
        if create {
            // #3734 — snapshot a pre-existing package before writing so cleanup
            // only removes an object this import created.
            let previous_package = if pptx_bytes.is_some() {
                let path = crate::storage::get_presentation_pptx_path(user_id, &presentation.id);
                match drive.get_object("gbo", &path).await {
                    Ok(existing) => Some((path, existing)),
                    Err(error) if storage_failure_kind(&error) == StorageFailureKind::Missing => {
                        None
                    }
                    Err(error) => {
                        log::error!(
                            "botslides::import: cannot read package state for {path}: {error}"
                        );
                        return Err(storage_rejection(
                            &error,
                            "botslides::handlers::import::package",
                        ));
                    }
                }
            } else {
                None
            };
            if let Some(bytes) = pptx_bytes {
                save_presentation_pptx(drive, user_id, &presentation.id, bytes)
                    .await
                    .map_err(|error| {
                        log::error!("botslides::import: package save failed: {error}");
                        storage_rejection(&error, "botslides::handlers::import::package")
                    })?;
            }
            if let Some(binding) = binding {
                if let Err(error) =
                    save_source_binding(drive, user_id, &presentation.id, binding).await
                {
                    restore_or_remove_package(
                        drive,
                        user_id,
                        &presentation.id,
                        previous_package,
                        pptx_bytes.is_some(),
                    )
                    .await;
                    log::error!("botslides::import: source binding save failed: {error}");
                    return Err(storage_rejection(
                        &error,
                        "botslides::handlers::import::source",
                    ));
                }
            }
            if let Err(error) = save_presentation_to_drive(drive, user_id, presentation).await {
                if binding.is_some() {
                    let path = crate::storage::get_presentation_source_path(user_id, &presentation.id);
                    if let Err(cleanup) = drive.delete_object("gbo", &path).await {
                        log::warn!("botslides::import: could not remove partial {path}: {cleanup}");
                    }
                }
                restore_or_remove_package(
                    drive,
                    user_id,
                    &presentation.id,
                    previous_package,
                    pptx_bytes.is_some(),
                )
                .await;
                log::error!("botslides::import: metadata save failed: {error}");
                return Err(storage_rejection(
                    &error,
                    "botslides::handlers::import::metadata",
                ));
            }
        } else {
            save_presentation_to_drive(drive, user_id, presentation)
                .await
                .map_err(|error| {
                    log::error!("botslides::import: metadata save failed: {error}");
                    storage_rejection(&error, "botslides::handlers::import::metadata")
                })?;
            if let Some(bytes) = pptx_bytes {
                save_presentation_pptx(drive, user_id, &presentation.id, bytes)
                    .await
                    .map_err(|error| {
                        log::error!("botslides::import: package save failed: {error}");
                        storage_rejection(&error, "botslides::handlers::import::package")
                    })?;
            }
            if let Some(binding) = binding {
                save_source_binding(drive, user_id, &presentation.id, binding)
                    .await
                    .map_err(|error| {
                        log::error!("botslides::import: source binding save failed: {error}");
                        storage_rejection(&error, "botslides::handlers::import::source")
                    })?;
            }
        }
    }
    let Json(mut value) = crate::import_notice::with_notices(presentation, notices)?;
    if let Some(map) = value.as_object_mut() {
        let warnings = crate::import_notice::compatibility_warnings(presentation);
        if !warnings.is_empty() {
            map.insert(
                "compatibility_warnings".to_string(),
                serde_json::json!(warnings),
            );
        }
        if !source_state.is_empty() {
            map.insert(
                "source_state".to_string(),
                serde_json::json!(source_state),
            );
            map.insert(
                "source_changed".to_string(),
                serde_json::json!(source_changed),
            );
        }
        if let Some(binding) = binding {
            insert_optional(map, "source_version", &binding.version);
            insert_optional(map, "source_etag", &binding.etag);
            insert_optional(map, "source_digest", &binding.digest);
            insert_optional(map, "model_revision", &binding.model_revision);
            insert_optional(
                map,
                "source_baseline_revision",
                &binding.baseline_revision,
            );
            map.insert(
                "pending_edits".to_string(),
                serde_json::json!(binding.pending_edits),
            );
            insert_optional(map, "bytes_transferred", &binding.bytes_transferred);
            insert_optional(map, "elapsed_ms", &binding.elapsed_ms);
            map.insert(
                "source_resolved_server_side".to_string(),
                serde_json::json!(binding.resolved_server_side),
            );
        }
    }
    Ok(Json(value))
}

fn insert_optional<T: serde::Serialize>(
    map: &mut serde_json::Map<String, serde_json::Value>,
    key: &str,
    value: &Option<T>,
) {
    if let Some(value) = value {
        map.insert(key.to_string(), serde_json::json!(value));
    }
}

/// Legacy entry point kept for existing tests/import paths without a source
/// binding.
#[cfg(test)]
pub(super) async fn persist_import<D: DriveOps>(
    drive: Option<&D>,
    user_id: &str,
    presentation: &Presentation,
    pptx_bytes: Option<&[u8]>,
    notices: Vec<crate::import_notice::SecurityNotice>,
    create: bool,
) -> Result<Json<serde_json::Value>, Rejection> {
    persist_import_with_source(
        drive,
        user_id,
        presentation,
        pptx_bytes,
        notices,
        create,
        None,
        "",
        false,
    )
    .await
}
