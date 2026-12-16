use super::*;

fn download_response(
    content_type: &str,
    filename: &str,
    body: String,
    extra_header: Option<(&'static str, &'static str)>,
) -> axum::response::Response {
    let mut response = (
        [
            (
                axum::http::header::CONTENT_TYPE,
                content_type.to_string(),
            ),
            (
                axum::http::header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{filename}\""),
            ),
        ],
        body,
    )
        .into_response();
    if let Some((name, value)) = extra_header {
        if let (Ok(header_name), Ok(header_value)) = (
            axum::http::HeaderName::from_bytes(name.as_bytes()),
            axum::http::HeaderValue::from_str(value),
        ) {
            response.headers_mut().insert(header_name, header_value);
        }
    }
    response
}

/// Export a project to MS Project XML (default), CSV, or JSON as a file
/// download. `format=capabilities` reports separate read/write/XML support;
/// `format=mpp` is a native-only request and never silently returns XML.
pub async fn export_project(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(project_id): Path<Uuid>,
    Query(query): Query<ExportQuery>,
) -> Result<axum::response::Response, ApiError> {
    let project = require_project(&service, &user, project_id).await?;
    let tasks = service.get_tasks_for_project(project_id).await;
    let resources = service.get_resources_for_project(project_id).await;
    let assignments = service.get_assignments_for_project(project_id).await;

    let format = query
        .format
        .unwrap_or_else(|| "xml".to_string())
        .to_lowercase();
    let base = sanitize_filename(&project.name);

    match format.as_str() {
        "capabilities" => {
            return Ok(Json(export::mpp::capabilities_json()).into_response());
        }
        "mpp-preflight" | "mpp_preflight" => {
            let preflight = export::mpp::mpp_save_preflight(
                &project,
                &tasks,
                &resources,
                false,
            );
            let payload = serde_json::to_value(&preflight).unwrap_or_else(|_| {
                serde_json::json!({
                    "error": "preflight_unavailable",
                    "message": "Could not encode the MPP save preflight; nothing was written."
                })
            });
            return Ok(Json(payload).into_response());
        }
        "mpp" => {
            let error = export::mpp::MppWriteError::unsupported(project_id);
            let payload = serde_json::to_value(&error).unwrap_or_else(|_| {
                serde_json::json!({
                    "error": "unsupported_format",
                    "format": "mpp",
                    "read_supported": true,
                    "write_supported": false,
                    "message": export::mpp::MPP_NATIVE_WRITE_REASON
                })
            });
            return Ok((StatusCode::NOT_IMPLEMENTED, Json(payload)).into_response());
        }
        "xml" => {
            let body =
                export::export_ms_project_xml(&project, &tasks, &resources, &assignments);
            return Ok(download_response(
                "application/xml; charset=utf-8",
                &format!("{base}.xml"),
                body,
                Some(("x-gb-export-format", "ms-project-xml")),
            ));
        }
        "mpp-legacy-xml" | "mpp_xml_v1" => {
            // Versioned transition for documented consumers that used the old
            // format=mpp XML fallback. The response says XML in both filename
            // and headers; it is never presented as a native .mpp file.
            let body =
                export::export_ms_project_xml(&project, &tasks, &resources, &assignments);
            return Ok(download_response(
                "application/xml; charset=utf-8",
                &format!("{base}.xml"),
                body,
                Some(("x-gb-export-format", "ms-project-xml-legacy-v1")),
            ));
        }
        "csv" => {
            let body = export::export_csv(&project, &tasks);
            return Ok(download_response(
                "text/csv; charset=utf-8",
                &format!("{base}.csv"),
                body,
                None,
            ));
        }
        "json" => {
            let body = export::export_json(&project, &tasks);
            return Ok(download_response(
                "application/json; charset=utf-8",
                &format!("{base}.json"),
                body,
                None,
            ));
        }
        _ => Err(bad_request(
            "Unsupported export format (use xml, csv, json, or capabilities; native mpp requires a verified writer)",
        )),
    }
}
pub(super) fn sanitize_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "project".to_string()
    } else {
        cleaned
    }
}
