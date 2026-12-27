//! Retained-source export responses (original, preserved and their info).

use super::super::*;
use super::download_bytes_response;

pub(super) fn original_info_response(
    project: &Project,
    project_id: Uuid,
    retained_source: &Option<RetainedProjectSource>,
) -> Result<axum::response::Response, ApiError> {
    let payload = match retained_source.as_ref() {
        Some(record) => match record.decode_bytes() {
            Ok(_) => {
                let mut metadata = record.metadata_json();
                if let Some(object) = metadata.as_object_mut() {
                    let preserved_available = record
                        .candidate
                        .as_ref()
                        .map(|candidate| {
                            candidate.revision == project.revision
                                && candidate.decode_bytes().is_ok()
                        })
                        .unwrap_or(false);
                    object.insert(
                        "preserved_available".to_string(),
                        serde_json::json!(preserved_available),
                    );
                    object.insert(
                        "preserved_download_format".to_string(),
                        serde_json::json!("preserved"),
                    );
                    object.insert(
                        "regenerated_fallback_format".to_string(),
                        serde_json::json!("xml"),
                    );
                }
                metadata
            }
            Err(error) => {
                log::warn!(
                    "retained project source integrity failure project={project_id}: {error}"
                );
                serde_json::json!({
                    "available": false,
                    "reason": "retained_source_corrupt",
                    "preserved_available": false,
                    "preserved_download_format": "preserved",
                    "regenerated_fallback_format": "xml",
                    "message": "The retained original source failed integrity verification and will not be served; export the regenerated Project XML copy instead."
                })
            }
        },
        None => serde_json::json!({
            "available": false,
            "reason": "original_source_not_retained",
            "preserved_available": false,
            "preserved_download_format": "preserved",
            "regenerated_fallback_format": "xml",
            "message": "The original uploaded source bytes were not retained for this project; export the regenerated Project XML copy instead."
        }),
    };
    return Ok(Json(payload).into_response());
}

pub(super) fn original_response(
    project: &Project,
    project_id: Uuid,
    base: &str,
    retained_source: &Option<RetainedProjectSource>,
) -> Result<axum::response::Response, ApiError> {
    let Some(record) = retained_source.as_ref() else {
        return Ok((
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({
                "error": "original_source_not_retained",
                "format": "original",
                "retained_source_available": false,
                "message": "The original uploaded source bytes were not retained for this project; export the regenerated Project XML copy instead."
            })),
        )
            .into_response());
    };
    let bytes = match record.decode_bytes() {
        Ok(bytes) => bytes,
        Err(error) => {
            log::warn!(
                "retained project source integrity failure project={project_id}: {error}"
            );
            return Ok((
                StatusCode::CONFLICT,
                Json(serde_json::json!({
                    "error": "retained_source_corrupt",
                    "format": "original",
                    "retained_source_available": false,
                    "message": "The retained original source failed integrity verification and will not be served; export the regenerated Project XML copy instead."
                })),
            )
                .into_response());
        }
    };
    let filename = if record.filename.trim().is_empty() {
        format!(
            "{}.{}",
            base,
            extension_for_source_kind(&record.source_kind)
        )
    } else {
        record.filename.clone()
    };
    let content_type = if record.content_type.trim().is_empty() {
        canonical_content_type(&record.source_kind)
    } else {
        record.content_type.as_str()
    };
    return Ok(download_bytes_response(
        content_type,
        &filename,
        bytes,
        Some(("x-gb-export-format", "original-retained-source")),
    ));
}

pub(super) fn preserved_response(
    project: &Project,
    project_id: Uuid,
    base: &str,
    retained_source: &Option<RetainedProjectSource>,
) -> Result<axum::response::Response, ApiError> {
    const FALLBACK: &str = "Export Project XML (format=xml) instead; it is regenerated from the project model and is not byte-for-byte preserved.";
    let Some(record) = retained_source.as_ref() else {
        return Ok((
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({
                "error": "preserved_xml_unavailable",
                "code": "byte_preserving_rename_unavailable",
                "reason": "missing_source",
                "fallback_format": "xml",
                "fallback_is_regenerated": true,
                "message": "No retained Project XML source exists for this project. Export Project XML (format=xml) instead; it is regenerated from the project model and is not byte-for-byte preserved."
            })),
        )
            .into_response());
    };
    if record.source_kind != "ms_project_xml" {
        return Ok((
            StatusCode::CONFLICT,
            Json(serde_json::json!({
                "error": "preserved_xml_unavailable",
                "code": "byte_preserving_rename_unavailable",
                "reason": "unsupported_source_kind",
                "fallback_format": "xml",
                "fallback_is_regenerated": true,
                "message": format!(
                    "The retained source is {} rather than standalone Project XML, so no byte-preserving candidate exists. {}",
                    record.source_kind, FALLBACK
                )
            })),
        )
            .into_response());
    }
    let Some(candidate) = record.candidate.as_ref() else {
        return Ok((
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({
                "error": "preserved_xml_unavailable",
                "code": "preserved_xml_missing",
                "reason": "no_preserved_candidate",
                "fallback_format": "xml",
                "fallback_is_regenerated": true,
                "message": "No byte-preserving XML rename candidate exists for this project yet. Export Project XML (format=xml) instead; it is regenerated from the project model and is not byte-for-byte preserved."
            })),
        )
            .into_response());
    };
    let bytes = match candidate.decode_bytes() {
        Ok(bytes) => bytes,
        Err(error) => {
            log::warn!(
                "retained project candidate integrity failure project={project_id}: {error}"
            );
            return Ok((
                StatusCode::CONFLICT,
                Json(serde_json::json!({
                    "error": "retained_source_corrupt",
                    "code": "retained_source_corrupt",
                    "reason": "retained_source_corrupt",
                    "fallback_format": "xml",
                    "fallback_is_regenerated": true,
                    "message": "The retained Project XML candidate failed integrity verification and will not be served. Export Project XML (format=xml) instead; it is regenerated from the project model.",
                })),
            )
                .into_response());
        }
    };
    if candidate.revision != project.revision {
        return Ok((
            StatusCode::CONFLICT,
            Json(serde_json::json!({
                "error": "preserved_xml_unavailable",
                "code": "xml_source_stale",
                "reason": "stale_source",
                "project_revision": project.revision,
                "source_revision": candidate.revision,
                "fallback_format": "xml",
                "fallback_is_regenerated": true,
                "message": "The byte-preserving Project XML candidate is stale for the current project revision. Export Project XML (format=xml) instead; it is regenerated from the project model and is not byte-for-byte preserved."
            })),
        )
            .into_response());
    }
    let filename = if record.filename.trim().is_empty() {
        format!(
            "{}.{}",
            base,
            extension_for_source_kind(&record.source_kind)
        )
    } else {
        record.filename.clone()
    };
    let content_type = if record.content_type.trim().is_empty() {
        canonical_content_type(&record.source_kind)
    } else {
        record.content_type.as_str()
    };
    return Ok(download_bytes_response(
        content_type,
        &filename,
        bytes,
        Some(("x-gb-export-format", "ms-project-xml-preserved")),
    ));
}
