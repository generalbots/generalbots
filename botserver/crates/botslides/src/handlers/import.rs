use crate::auth::SlidesUser;
use crate::storage::DriveOps;
use crate::types::{presentation_revision, Presentation, SourceBinding, SourceVersion};
use crate::utils::{create_default_theme, slides_from_markdown};
use crate::SlidesState;
use axum::{extract::State, http::StatusCode, Json};
use botcore::WorkClass;
use botdrive::document_import::{DocumentImportKind, ImportGuard};
use botsecurity_core::upload_hostile::{macro_strip, password as password_guard};
use botsecurity_core::upload_policy::{self, UploadClass};
use chrono::Utc;
use std::sync::Arc;
use std::time::Instant;
use uuid::Uuid;

#[path = "import_persist.rs"]
mod import_persist;
#[path = "import_source.rs"]
mod import_source;
#[cfg(test)]
use import_persist::persist_import;

/// Test-only hostile-file gate inspection used by the offline corpus tests.
///
/// `upload_policy::validate_upload` applies this gate centrally to every
/// import; the request path relies on that single pass so the payload is never
/// scanned twice (#2927). This helper keeps the refusal contract assertable
/// without a live scanner and never leaks archive internals to the client.
#[cfg(test)]
fn audit_hostile_upload(
    bytes: &[u8],
    filename: &str,
    headers: &axum::http::HeaderMap,
    context: &str,
    policy: &upload_policy::HostileFilePolicy,
) -> Result<(), (StatusCode, Json<serde_json::Value>)> {
    // Mirror `validate_upload`: only a zip package has OOXML parts.
    let is_package = filename
        .rsplit('.')
        .next()
        .and_then(upload_policy::mime_for_extension)
        .is_some_and(upload_policy::is_zip_container);
    if !is_package {
        return Ok(());
    }

    audit_hostile_upload_with_scanner(bytes, filename, headers, context, policy, None)
}

/// Test seam: an explicit scanner makes the fail-closed assertion independent
/// of whatever hook another test installed process-wide.
#[cfg(test)]
fn audit_hostile_upload_with_scanner(
    bytes: &[u8],
    filename: &str,
    headers: &axum::http::HeaderMap,
    context: &str,
    policy: &upload_policy::HostileFilePolicy,
    scanner: Option<&botsecurity_core::upload_hostile::MalwareScanner>,
) -> Result<(), (StatusCode, Json<serde_json::Value>)> {
    let report = botsecurity_core::upload_hostile::inspect_hostile_upload_with_scanner(
        bytes, filename, policy, scanner,
    )
    .map_err(|error| {
        log::warn!(
            "{context}: hostile-file gate refused upload: {}",
            error.log_detail()
        );
        upload_policy::rejection_json(&error, headers)
    })?;

    if report.malware_scan == upload_policy::MalwareScanDecision::NotConfigured {
        log::warn!(
            "{context}: no malware scanner configured — scan result is NotConfigured, not clean"
        );
    }
    log::info!(
        "{context}: hostile-file gate: entries={}, compressed={}, uncompressed={}, ratio={}, malware={:?}",
        report.entry_count,
        report.compressed_bytes,
        report.uncompressed_bytes,
        report.compression_ratio,
        report.malware_scan,
    );
    Ok(())
}

/// Deterministic deck id for a Drive source object (FNV-1a 64-bit). A
/// cryptographic hash buys nothing here: the id only needs to be stable and
/// collision-resistant enough for one user's presentations.
fn stable_source_id(bucket: &str, path: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in format!("gb-slides:{bucket}/{path}").bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("source-{hash:016x}")
}

pub async fn handle_import_presentation<D: DriveOps>(
    State(state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
    headers: axum::http::HeaderMap,
    mut multipart: axum::extract::Multipart,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    // #2132 — refuse an oversized body before it is buffered.
    if let Err(error) =
        upload_policy::check_declared_length(UploadClass::PresentationImport, &headers)
    {
        return Err(upload_policy::rejection_json(&error, &headers));
    }
    let import_started = Instant::now();
    let mut file_bytes: Option<Vec<u8>> = None;
    let mut filename = "import.pptx".to_string();
    let mut content_type = String::new();
    let mut source_bucket = String::new();
    let mut source_path = String::new();
    let mut version_field = String::new();
    let mut etag_field = String::new();

    while let Ok(Some(field)) = multipart.next_field().await {
        match field.name() {
            Some("file") => {
                filename = field.file_name().unwrap_or("import.pptx").to_string();
                // A multipart field may legitimately omit its content type;
                // `validate_upload` below inspects the bytes instead.
                content_type = match field.content_type() {
                    Some(content_type) => content_type.to_string(),
                    None => String::new(),
                };
                if let Ok(bytes) = field.bytes().await {
                    file_bytes = Some(bytes.to_vec());
                }
            }
            // The Drive opener sends the object identity so repeated opens of
            // the same file resolve to the same deck (#1710).
            Some("bucket") => {
                source_bucket = match field.text().await {
                    Ok(text) => text,
                    Err(e) => {
                        log::warn!("slides import: unreadable bucket field: {e}");
                        String::new()
                    }
                };
            }
            Some("path") => {
                source_path = match field.text().await {
                    Ok(text) => text,
                    Err(e) => {
                        log::warn!("slides import: unreadable path field: {e}");
                        String::new()
                    }
                };
            }
            Some("version") | Some("source_version") => {
                version_field = field.text().await.unwrap_or_default();
            }
            Some("etag") | Some("source_etag") => {
                etag_field = field.text().await.unwrap_or_default();
            }
            _ => {}
        }
    }

    let source_bucket = source_bucket.trim().to_string();
    let source_path = source_path.trim().to_string();
    // #4201 — resolve a Drive reference server-side when no browser upload was
    // attached. The fetched bytes still pass through every upload/admission
    // gate below.
    let (bytes, server_version) = match file_bytes {
        Some(bytes) => (bytes, None),
        None if !source_bucket.is_empty() && !source_path.is_empty() => {
            let resolved = import_source::resolve_source_from_drive(
                &state,
                &user.id,
                &source_bucket,
                &source_path,
            )
            .await?;
            filename = source_path
                .rsplit('/')
                .next()
                .unwrap_or("import.pptx")
                .to_string();
            if content_type.is_empty() {
                let ext = filename.rsplit('.').next().unwrap_or("").to_lowercase();
                content_type = upload_policy::mime_for_extension(&ext)
                    .unwrap_or("application/octet-stream")
                    .to_string();
            }
            (resolved.bytes, Some(resolved.version))
        }
        None => {
            return Err((
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": "No file uploaded" })),
            ))
        }
    };
    // #3576 — shared size/count/time gate; `load_pptx` re-checks the slide count.
    let guard = ImportGuard::new(DocumentImportKind::Slides);
    if let Err(error) = guard.check_bytes(bytes.len() as u64) {
        log::warn!("botslides::import: import gate refused: {}", error.code());
        return Err((error.status_code(), Json(error.json_body())));
    }
    // #2522 — strip executable parts *before* the shared gate so a
    // macro-enabled deck imports with macros removed and the caller receives a
    // machine-readable notice. The original bytes are never modified.
    let stripped = match macro_strip::strip_executable_parts(&bytes) {
        Ok(result) => result,
        Err(error) => {
            log::warn!(
                "botslides::import: macro stripping failed: {}",
                error.log_detail()
            );
            return Err(upload_policy::rejection_json(&error, &headers));
        }
    };
    let mut notices = Vec::new();
    let effective: &[u8] = match &stripped {
        Some(result) => {
            log::warn!(
                "botslides::import: removed {} executable part(s) before conversion",
                result.removed_count
            );
            notices.push(crate::import_notice::macro_notice(
                result.removed_parts.clone(),
                result.removed_count,
            ));
            &result.bytes
        }
        None => &bytes,
    };

    // #2132 — the extension, the declared type and the magic bytes must agree.
    // `validate_upload` runs the hostile-file gate (including the malware
    // scan) exactly once; auditing it again below used to scan a second time.
    let upload = match upload_policy::validate_upload(
        UploadClass::PresentationImport,
        &filename,
        &content_type,
        effective,
    ) {
        Ok(upload) => upload,
        Err(error) => {
            log::warn!(
                "botslides::import: upload policy refused: {}",
                error.log_detail()
            );
            if password_guard::is_encrypted_rejection(&error) {
                return Err(password_guard::actionable_rejection(&error, &headers));
            }
            return Err(upload_policy::rejection_json(&error, &headers));
        }
    };
    log::info!(
        "botslides::import: hostile-file gate passed: bytes={}, malware={:?}",
        upload.size,
        upload.malware_scan
    );
    let filename = upload.filename;
    // #2530 — admit before any format parser materialises the deck. The permit
    // is held for the parse below and released by RAII on every exit.
    let permit = crate::handlers::admission::admit(
        WorkClass::SlidesImport,
        effective.len() as u64,
        Some(user.id.as_str()),
    )
    .await?;
    log::debug!("slides import admitted: class={}", permit.class().as_str());

    let ext = filename.rsplit('.').next().unwrap_or("").to_lowercase();
    let mut theme = create_default_theme();

    let slides = match ext.as_str() {
        "md" | "markdown" => {
            let content = String::from_utf8_lossy(effective);
            slides_from_markdown(&content)
        }
        "json" => {
            let pres: Result<Presentation, _> = serde_json::from_slice(effective);
            match pres {
                Ok(p) => {
                    theme = p.theme;
                    p.slides
                }
                Err(e) => {
                    // A parse error carries the reader's offsets and internals;
                    // the client is told which input was rejected. Detail: log.
                    log::warn!("slides import: JSON parse failed: {e}");
                    return Err((
                        StatusCode::BAD_REQUEST,
                        Json(serde_json::json!({ "error": "Invalid JSON" })),
                    ));
                }
            }
        }
        "pptx" => {
            // #4198 — keep the deck's own theme (name, palette, fonts) instead
            // of replacing it with the application default on open.
            let imported = crate::pptx::load_pptx(effective).map_err(|e| {
                log::warn!("slides import: PPTX parse failed: {e}");
                (
                    StatusCode::BAD_REQUEST,
                    Json(serde_json::json!({ "error": "Invalid PPTX" })),
                )
            })?;
            theme = imported.theme;
            imported.slides
        }
        _ => {
            return Err((
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": format!("Unsupported format: {ext}") })),
            ))
        }
    };

    let name = filename
        .rsplit('/')
        .next()
        .unwrap_or(&filename)
        .rsplit('.')
        .next_back()
        .unwrap_or(&filename)
        .to_string();
    let source_name = name.clone();

    let source_digest = crate::storage::content_digest(&bytes);
    let bytes_transferred = bytes.len() as u64;
    let elapsed_ms = import_started.elapsed().as_millis() as u64;
    let resolved_server_side = server_version.is_some();
    // A server-resolved object's version markers are authoritative; client
    // form fields may only describe a browser upload that has no server read.
    let mut incoming_version = server_version.unwrap_or_else(|| SourceVersion {
        version: Some(version_field.trim().to_string()).filter(|value| !value.is_empty()),
        etag: Some(etag_field.trim().to_string()).filter(|value| !value.is_empty()),
        digest: None,
    });
    incoming_version.digest = Some(source_digest);

    // #3576 — fail closed when the parse overran its budget.
    if let Err(error) = guard.check_time() {
        log::warn!(
            "botslides::import: time budget refused after {} ms: {}",
            guard.elapsed_ms(),
            error.code()
        );
        return Err((error.status_code(), Json(error.json_body())));
    }

    let user_id = user.owner_id().to_string();
    // Stable per-source identity: opening the same Drive object twice must
    // not create a duplicate deck (and must keep edits made in the first).
    let source_id = if source_bucket.is_empty() || source_path.is_empty() {
        None
    } else {
        Some(stable_source_id(&source_bucket, &source_path))
    };
    // #2522 — this is the sanitized package; the macro-bearing original is
    // never persisted on either the new-deck or the re-open path.
    let pptx_bytes: Option<&[u8]> = if ext == "pptx" { Some(effective) } else { None };

    let presentation = Presentation {
        id: source_id
            .clone()
            .unwrap_or_else(|| Uuid::new_v4().to_string()),
        name,
        owner_id: user_id.clone(),
        slides,
        theme,
        created_at: Utc::now(),
        updated_at: Utc::now(),
        source_bucket: Some(source_bucket.clone()).filter(|value| !value.is_empty()),
        source_path: Some(source_path.clone()).filter(|value| !value.is_empty()),
        slide_size: pptx_bytes
            .and_then(crate::pptx::read_pptx_slide_size)
            .map(|(width, height)| crate::types::SlideSize::new(width, height)),
        // #3718 — the imported package keeps its own label.
        // #4261 — a device-uploaded package without classification metadata
        // (for example Apache POI chart/SmartArt fixtures) gets the explicit
        // app default (Internal, export allowed) instead of failing every
        // export with `classification_missing`.
        classification: pptx_bytes
            .and_then(|bytes| {
                botsecurity_core::artifact_classification::read_ooxml_classification(bytes).ok()
            })
            .and_then(|classification| serde_json::to_value(classification).ok())
            .or_else(|| {
                source_id.is_none().then(|| {
                    serde_json::json!({
                        "level": "internal",
                        "label": "Internal",
                        "exportAuthorized": true,
                        "shareable": false
                    })
                })
            }),
    };

    let incoming_source = source_id.as_ref().map(|id| import_source::IncomingSource {
        id: id.clone(),
        name: source_name,
        bucket: source_bucket.clone(),
        path: source_path.clone(),
        version: incoming_version.clone(),
        bytes_transferred,
        elapsed_ms,
        resolved_server_side,
    });

    if let (Some(source), Some(drive)) = (incoming_source.as_ref(), state.drive.as_ref()) {
        if let Some(response) = import_persist::reopen_source(
            drive,
            &user_id,
            &presentation,
            source,
            pptx_bytes,
            notices.clone(),
        )
        .await?
        {
            return Ok(response);
        }
    }

    let binding = incoming_source.map(|source| {
        let revision = presentation_revision(&presentation);
        let now = Utc::now();
        SourceBinding {
            bucket: source.bucket,
            path: source.path,
            version: source.version.version,
            etag: source.version.etag,
            digest: source.version.digest,
            model_revision: Some(revision),
            baseline_revision: Some(revision),
            pending_edits: false,
            imported_at: Some(now),
            updated_at: Some(now),
            bytes_transferred: Some(source.bytes_transferred),
            elapsed_ms: Some(source.elapsed_ms),
            resolved_server_side: source.resolved_server_side,
            ..SourceBinding::default()
        }
    });
    let source_state = if binding.is_some() { "created" } else { "" };
    import_persist::persist_import_with_source(
        state.drive.as_ref(),
        &user_id,
        &presentation,
        pptx_bytes,
        notices,
        true,
        binding.as_ref(),
        source_state,
        false,
    )
    .await
}

#[cfg(test)]
#[path = "import_tests.rs"]
mod hostile_import_tests;
