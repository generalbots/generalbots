use super::*;

pub async fn export_document(
    State(state): State<Arc<AppState>>,
    Json(req): Json<ExportDocumentRequest>,
) -> Result<Json<DocumentResponse>, (StatusCode, Json<serde_json::Value>)> {
    let s3_client = state.drive.as_ref().ok_or_else(|| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({ "error": "S3 service not available" })),
        )
    })?;

    let bytes = s3_client
        .get_object(&req.bucket, &req.source_path)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(&e, "botdrive::document_processing::export_document", None) })),
            )
})?
    ;

    let content = String::from_utf8(bytes.to_vec()).map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(&e, "botdrive::document_processing::export_document", None) })),
        )
    })?;

    // #2624 — exported documents are an outbound surface: never let a stored
    // secret leave through pdf/docx/html/xml without the shared DLP gate.
    let content = botsecurity_core::dlp::redact_text(
        &content,
        botsecurity_core::dlp::ScanDirection::Outbound,
        None,
    )
    .await;
    let exported_content = match req.format.as_str() {
        "pdf" => {
            format!("PDF Export:\n{}", content)
        }
        "docx" => {
            format!("DOCX Export:\n{}", content)
        }
        "html" => {
            format!("<!DOCTYPE html>\n<html>\n<head><title>Exported Document</title></head>\n<body>\n<pre>{}</pre>\n</body>\n</html>", content)
        }
        "xml" => {
            format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<document>\n<content><![CDATA[{}]]></content>\n</document>", content)
        }
        _ => content,
    };

    Ok(Json(DocumentResponse {
        success: true,
        output_path: None,
        message: Some(format!("Document exported as {}", req.format)),
        metadata: Some(serde_json::json!({
            "format": req.format,
            "size": exported_content.len(),
            "content": exported_content
        })),
    }))
}
pub async fn import_document(
    State(state): State<Arc<AppState>>,
    user: Option<Extension<AuthenticatedUser>>,
    Json(req): Json<ImportDocumentRequest>,
) -> Result<Json<DocumentResponse>, (StatusCode, Json<serde_json::Value>)> {
    // #3576 — every document import shares the same size/count/time gate.
    let guard = crate::document_import::ImportGuard::new(
        crate::document_import::DocumentImportKind::Drive,
    );

    let s3_client = state.drive.as_ref().ok_or_else(|| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({ "error": "S3 service not available" })),
        )
    })?;

    let content = if let Some(url) = &req.source_url {
        // #2131 — `source_url` is caller-supplied. The shared guard restricts
        // the fetch to public http(s) targets, re-validates every redirect hop
        // and caps the body, so a request can never read Vault, OtterIO or the
        // cloud metadata endpoint and return it as document content.
        let policy = botsecurity_core::validation::FetchPolicy::default()
            .with_timeout(std::time::Duration::from_secs(30))
            .with_max_bytes(guard.max_bytes() as usize);
        let response = botsecurity_core::validation::fetch_user_url(url, &policy)
            .await
            .map_err(|e| {
                log::warn!(
                    "import_document: refused source_url ({}): {}",
                    e.kind().as_str(),
                    e.detail()
                );
                (
                    StatusCode::BAD_REQUEST,
                    Json(serde_json::json!({ "error": e.to_string() })),
                )
            })?;
        if !response.is_success() {
            return Err((
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({
                    "error": format!("source_url answered HTTP {}", response.status)
                })),
            ));
        }
        response.text()
    } else if let Some(data) = &req.source_data {
        if let Err(error) = guard.check_bytes(data.len() as u64) {
            log::warn!("import_document: import gate refused source_data: {}", error.code());
            return Err((error.status_code(), Json(error.json_body())));
        }
        data.clone()
    } else {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(
                serde_json::json!({ "error": "Either source_url or source_data must be provided" }),
            ),
        ));
    };

    let processed_content = match req.format.as_str() {
        "json" => {
            let parsed: serde_json::Value = serde_json::from_str(&content).map_err(|e| {
                (
                    StatusCode::BAD_REQUEST,
                    Json(serde_json::json!({ "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(&e, "botdrive::document_processing::export_document", None) })),
                )
            })?;
            serde_json::to_string_pretty(&parsed).unwrap_or(content)
        }
        // "xml", "csv", and any other format pass through unchanged
        _ => content,
    };

    if let Err(error) = guard.check_bytes(processed_content.len() as u64) {
        log::warn!("import_document: import gate refused content: {}", error.code());
        return Err((error.status_code(), Json(error.json_body())));
    }
    if let Err(error) = guard.check_time() {
        log::warn!(
            "import_document: time budget refused after {} ms: {}",
            guard.elapsed_ms(),
            error.code()
        );
        return Err((error.status_code(), Json(error.json_body())));
    }

    let output = processed_content.into_bytes();
    let size = output.len() as u64;
    let old_size = s3_client
        .get_object_metadata(&req.bucket, &req.output_path)
        .await
        .ok()
        .flatten()
        .map(|metadata| metadata.size)
        .unwrap_or(0);
    let user_ref = user.as_ref().map(|Extension(user)| user);
    let (identity_user, identity_email) = crate::storage_ledger::user_identity(user_ref);
    let reservation = crate::storage_ledger::reserve_write(
        &state.conn,
        &req.bucket,
        &req.output_path,
        identity_user.as_deref(),
        identity_email.as_deref(),
        None,
        size,
        old_size,
    )
    .map_err(crate::storage_ledger::quota_error_response)?;
    if let Err(e) = s3_client
        .put_object(&req.bucket, &req.output_path, output, None)
        .await
    {
        crate::storage_ledger::abort_write_best_effort(&state.conn, &reservation);
        return Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(&e, "botdrive::document_processing::export_document", None) })),
        ));
    }
    crate::storage_ledger::commit_write_best_effort(&state.conn, &reservation);

    Ok(Json(DocumentResponse {
        success: true,
        output_path: Some(req.output_path),
        message: Some("Document imported successfully".to_string()),
        metadata: Some(serde_json::json!({
            "format": req.format,
            "source_type": if req.source_url.is_some() { "url" } else { "data" }
        })),
    }))
}
