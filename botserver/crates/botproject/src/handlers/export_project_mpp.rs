//! MPP preflight and native-save export responses.

use super::super::*;
use super::super::{bad_request, ApiError};
use super::download_bytes_response;

pub(super) fn mpp_preflight_response(
    project: &Project,
    tasks: &[ProjectTask],
    resources: &[Resource],
    source_present: bool,
) -> Result<axum::response::Response, ApiError> {
    let preflight = export::mpp::mpp_save_preflight(
        &project,
        &tasks,
        &resources,
        source_present,
    );
    let payload = serde_json::to_value(&preflight).unwrap_or_else(|_| {
        serde_json::json!({
            "error": "preflight_unavailable",
            "message": "Could not encode the MPP save preflight; nothing was written."
        })
    });
    return Ok(Json(payload).into_response());
}

pub(super) fn mpp_response(
    project: &Project,
    tasks: &[ProjectTask],
    resources: &[Resource],
    assignments: &[ResourceAssignment],
    project_id: Uuid,
    query: &ExportQuery,
    retained_available: bool,
    base: &str,
) -> Result<axum::response::Response, ApiError> {
    let save_mode = query
        .save_mode
        .as_deref()
        .unwrap_or("copy")
        .to_lowercase();
    if save_mode != "copy" && save_mode != "overwrite" {
        return Err(bad_request(
            "Unsupported MPP save mode (use save_mode=copy or save_mode=overwrite)",
        ));
    }
    let preflight = export::mpp::mpp_save_preflight(
        &project,
        &tasks,
        &resources,
        query.source_present.unwrap_or(false) || retained_available,
    );
    if save_mode == "overwrite" {
        if let Err(refusal) =
            export::mpp::ensure_destructive_overwrite_allowed(&preflight)
        {
            let source_bytes_preserved = preflight.source_bytes_preserved;
            let payload = serde_json::json!({
                "error": "destructive_overwrite_refused",
                "format": "mpp",
                "save_mode": "overwrite",
                "message": refusal,
                "source_bytes_preserved": source_bytes_preserved,
                "preflight": preflight,
            });
            return Ok((StatusCode::CONFLICT, Json(payload)).into_response());
        }
    }
    if export::mpp::native_write_verified() {
        let generated = match export::mpp::export_mpp_copy(
            project_id,
            &project,
            &tasks,
            &resources,
            &assignments,
        ) {
            Ok(bytes) => bytes,
            Err(error) => {
                let payload =
                    serde_json::to_value(&error).unwrap_or(serde_json::Value::Null);
                return Ok((StatusCode::NOT_IMPLEMENTED, Json(payload)).into_response());
            }
        };
        if let Err(error) = export::mpp::validate_mpp_copy_output(
            project_id,
            None,
            &generated,
            true,
        ) {
            let payload =
                serde_json::to_value(&error).unwrap_or(serde_json::Value::Null);
            return Ok((StatusCode::BAD_GATEWAY, Json(payload)).into_response());
        }
        if let Err(reason) =
            export::read_native_mpp_independently(&generated)
        {
            let source_bytes_preserved = preflight.source_bytes_preserved;
            let payload = serde_json::json!({
                "error": "not_native_mpp",
                "format": "mpp",
                "message": export::mpp::MPP_NATIVE_WRITE_REASON,
                "reason": reason,
                "source_bytes_preserved": source_bytes_preserved,
            });
            return Ok((StatusCode::BAD_GATEWAY, Json(payload)).into_response());
        }
        return Ok(download_bytes_response(
            "application/vnd.ms-project",
            &format!("{base}.mpp"),
            generated,
            Some(("x-gb-export-format", "ms-project-native-mpp")),
        ));
    }
    let error = export::mpp::MppWriteError::unsupported(project_id);
    let mut payload = serde_json::to_value(&error).unwrap_or_else(|_| {
        serde_json::json!({
            "error": "unsupported_format",
            "format": "mpp",
            "read_supported": true,
            "write_supported": false,
            "message": export::mpp::MPP_NATIVE_WRITE_REASON
        })
    });
    if let Some(object) = payload.as_object_mut() {
        object.insert("save_mode".to_string(), serde_json::json!(save_mode));
        object.insert(
            "unsupported_fields".to_string(),
            serde_json::to_value(&preflight.unsupported_fields)
                .unwrap_or(serde_json::Value::Null),
        );
        object.insert(
            "affected_total".to_string(),
            serde_json::json!(preflight.affected_total),
        );
        object.insert(
            "source_bytes_preserved".to_string(),
            serde_json::json!(preflight.source_bytes_preserved),
        );
        object.insert(
            "preflight".to_string(),
            serde_json::to_value(&preflight).unwrap_or(serde_json::Value::Null),
        );
    }
    return Ok((StatusCode::NOT_IMPLEMENTED, Json(payload)).into_response());
}
