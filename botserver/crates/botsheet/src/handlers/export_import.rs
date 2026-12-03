//! Export and import handlers (split from [`super::crud`]).

use crate::auth::{resolve_user_id, SheetUser};
use crate::export::{
    export_to_csv, export_to_html, export_to_json, export_to_markdown, export_to_ods,
    export_to_pdf_data, export_to_pdf_data_with,
};
use crate::handlers::admission::{admit, sheet_payload_bytes};
use crate::state::{save_sheet_to_drive, SheetState};
use crate::storage::import::import_spreadsheet_bytes;
use crate::types::ExportRequest;
use axum::{
    extract::{Extension, State},
    http::StatusCode,
    response::Html,
    Json,
};
use base64::Engine;
use botcore::WorkClass;
use botsecurity_core::upload_hostile::{macro_strip, password as password_guard};
use botsecurity_core::upload_policy::{self, UploadClass};
use std::sync::Arc;

use super::import_hardening::audit_hostile_upload;

/// Uniform content-type headers for the download arms; the xlsx arm adds its
/// fidelity marker on top (an array literal and a `HeaderMap` do not unify).
fn content_headers(content_type: &'static str) -> axum::http::HeaderMap {
    let mut headers = axum::http::HeaderMap::new();
    headers.insert(
        axum::http::header::CONTENT_TYPE,
        axum::http::HeaderValue::from_static(content_type),
    );
    headers
}

pub async fn handle_export_sheet(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Json(req): Json<ExportRequest>,
) -> Result<(axum::http::HeaderMap, Vec<u8>), (StatusCode, Json<serde_json::Value>)> {
    let format = req.format.clone();
    let started = std::time::Instant::now();
    let result = export_sheet_inner(State(state.clone()), user, Json(req)).await;
    // #2459 — export duration per sanitized format token.
    botcore::shared::analytics::track_office_export(
        state.metrics_collector.as_ref(),
        &format,
        started.elapsed().as_secs_f64() * 1000.0,
    )
    .await;
    result
}

async fn export_sheet_inner(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Json(req): Json<ExportRequest>,
) -> Result<(axum::http::HeaderMap, Vec<u8>), (StatusCode, Json<serde_json::Value>)> {
    let user_id = resolve_user_id(user.as_deref())?;

    let session = state
        .sessions
        .get_or_load(&state, &user_id, &req.id)
        .await
        .map_err(|e| {
            (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "error": e })),
            )
        })?;
    let sheet = session.sheet.read().await.clone();
    // #2530 — bound the peak heap of the export that follows; RAII releases it.
    let permit = admit(
        WorkClass::OfficeExport,
        sheet_payload_bytes(&sheet),
        Some(&user_id),
    )
    .await?;
    log::debug!("sheet export admitted: class={}", permit.class().as_str());

    match req.format.as_str() {
        "csv" => {
            let csv = export_to_csv(&sheet);
            Ok((content_headers("text/csv"), csv.into_bytes()))
        }
        "xlsx" => {
            // #2043 — export takes the same route as save-back: patch the
            // retained package when one exists so charts, comments,
            // conditional formats and images survive; rebuild only when there
            // is nothing to patch, and label the result so the loss is never
            // silent.
            let produced = crate::storage::produce_xlsx(&sheet).map_err(|e| {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(serde_json::json!({ "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(&e, "botsheet::handlers::export_import", None)})),
                )
            })?;
            if let Some(reason) = produced.plan.regenerate_reason() {
                log::warn!(
                    "sheet export regenerated from the model: {}",
                    reason.description()
                );
            }
            let mut headers = content_headers(
                "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            );
            headers.insert(
                "x-gb-xlsx-fidelity",
                axum::http::HeaderValue::from_static(produced.plan.as_str()),
            );
            headers.insert(
                "x-gb-xlsx-fidelity-reason",
                axum::http::HeaderValue::from_static(
                    produced
                        .plan
                        .regenerate_reason()
                        .map(crate::storage::RegenerateReason::as_str)
                        .unwrap_or("none"),
                ),
            );
            return Ok((headers, produced.bytes));
        }
        "json" => {
            let json = export_to_json(&sheet);
            Ok((content_headers("application/json"), json.into_bytes()))
        }
        "html" => {
            let html = export_to_html(&sheet);
            Ok((content_headers("text/html"), html.into_bytes()))
        }
        "ods" => {
            let ods = export_to_ods(&sheet).map_err(|e| {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(serde_json::json!({ "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(&e, "botsheet::handlers::export_import", None)})),
                )
            })?;
            Ok((
                content_headers("application/vnd.oasis.opendocument.spreadsheet"),
                ods,
            ))
        }
        "md" | "markdown" => {
            let md = export_to_markdown(&sheet);
            Ok((content_headers("text/markdown"), md.into_bytes()))
        }
        "pdf" => {
            let pdf = export_to_pdf_data(&sheet).map_err(|e| {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(serde_json::json!({ "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(&e, "botsheet::handlers::export_import", None)})),
                )
            })?;
            // Stream the bytes: the download UI saves the response body as a
            // file, so returning base64 here produced a corrupt PDF. The print
            // preview builds its own data URL from `export_to_pdf_data_with`.
            Ok((content_headers("application/pdf"), pdf))
        }
        _ => Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Unsupported format" })),
        )),
    }
}

/// Print preview as an HTML modal with the PDF embedded as a data URL: the
/// export endpoint streams bytes, which htmx cannot render into a modal.
pub async fn handle_print_preview(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Json(req): Json<ExportRequest>,
) -> Result<Html<String>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = resolve_user_id(user.as_deref())?;
    let session = state
        .sessions
        .get_or_load(&state, &user_id, &req.id)
        .await
        .map_err(|error| {
            (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "error": error })),
            )
        })?;
    let sheet = session.sheet.read().await.clone();
    // #2530 — the print preview renders a full PDF; gate it like any export.
    let permit = admit(
        WorkClass::OfficeExport,
        sheet_payload_bytes(&sheet),
        Some(&user_id),
    )
    .await?;
    log::debug!(
        "sheet print preview admitted: class={}",
        permit.class().as_str()
    );
    let landscape = req
        .orientation
        .as_deref()
        .map(|value| value.eq_ignore_ascii_case("landscape") || value == "horizontal")
        .unwrap_or(false);
    let scale = req
        .scale
        .as_deref()
        .and_then(|value| value.trim().trim_end_matches('%').parse::<f32>().ok())
        .map(|value| if value > 10.0 { value / 100.0 } else { value })
        .unwrap_or(1.0);
    let pdf = export_to_pdf_data_with(&sheet, landscape, scale).map_err(|error| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(&error, "botsheet::handlers::export_import", None)})),
        )
    })?;
    let encoded = base64::engine::general_purpose::STANDARD.encode(&pdf);
    Ok(Html(format!(
        r##"<div class="ss-modal" id="print-preview-modal" style="position:fixed;inset:0;background:rgba(0,0,0,.7);z-index:1000;display:flex;align-items:center;justify-content:center;"><div style="background:#1e293b;border:1px solid #334155;border-radius:8px;width:92%;max-width:1100px;height:88vh;display:flex;flex-direction:column;"><div style="display:flex;justify-content:space-between;align-items:center;padding:12px 16px;border-bottom:1px solid #334155;"><h3 style="margin:0;color:#f8fafc;font-size:15px;">Print preview</h3><button onclick="this.closest('.ss-modal').remove()" style="background:none;border:none;color:#94a3b8;font-size:20px;cursor:pointer;">×</button></div><iframe title="Print preview" src="data:application/pdf;base64,{encoded}" style="flex:1;width:100%;border:0;border-radius:0 0 8px 8px;"></iframe></div></div>"##
    )))
}

/// JSON branch of `POST /api/sheet/import`; no bucket, the server resolves it (#3174).
#[derive(serde::Deserialize, Default)]
struct ImportPathRequest {
    path: Option<String>,
    file: Option<String>,
    file_path: Option<String>,
}

fn content_type_for_sheet_path(path: &str) -> &'static str {
    match std::path::Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "csv" => "text/csv",
        "json" => "application/json",
        "ods" => "application/vnd.oasis.opendocument.spreadsheet",
        "tsv" => "text/tab-separated-values",
        _ => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    }
}

pub async fn handle_import_sheet(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    headers: axum::http::HeaderMap,
    req: axum::extract::Request,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = resolve_user_id(user.as_deref())?;

    // #2132 — refuse an oversized body before it is buffered.
    if let Err(error) =
        upload_policy::check_declared_length(UploadClass::SpreadsheetImport, &headers)
    {
        return Err(upload_policy::rejection_json(&error, &headers));
    }

    let is_json = headers
        .get(axum::http::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|v| v.to_ascii_lowercase().starts_with("application/json"))
        .unwrap_or(false);

    let (bytes, filename, content_type) = if is_json {
        let body = axum::body::to_bytes(
            req.into_body(),
            upload_policy::max_bytes(UploadClass::SpreadsheetImport),
        )
        .await
        .map_err(|_| {
            (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": "Invalid JSON body" })),
            )
        })?;
        let payload: ImportPathRequest = match serde_json::from_slice(&body) {
            Ok(payload) => payload,
            Err(error) => {
                log::warn!("botsheet::import: invalid JSON import request: {error}");
                ImportPathRequest::default()
            }
        };
        let path = payload
            .path
            .or(payload.file)
            .or(payload.file_path)
            .unwrap_or_else(|| {
                log::warn!("botsheet::import: JSON import request has no path field");
                String::new()
            });
        let path = path.trim().trim_start_matches('/').to_string();
        if path.is_empty() {
            return Err((
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": "Missing file path for import" })),
            ));
        }
        crate::tenant_access::ensure_owner_path(&user_id, &path)?; // #3174
        let drive = state.drive.as_ref().ok_or_else(|| {
            (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(serde_json::json!({ "error": "Drive not available" })),
            )
        })?;
        let bucket = crate::tenant_access::SHEET_BUCKET;
        let file_bytes = drive.get_object(bucket, &path).await.map_err(|e| {
            log::warn!("sheet import: drive read of {bucket}/{path} failed: {e}");
            (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "error": "Failed to read import file" })),
            )
        })?;
        let name = std::path::Path::new(&path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("import.xlsx")
            .to_string();
        let ct = content_type_for_sheet_path(&path).to_string();
        (file_bytes, name, ct)
    } else {
        use axum::extract::FromRequest;
        let mut multipart = axum::extract::Multipart::from_request(req, &state)
            .await
            .map_err(|_| {
                (
                    StatusCode::BAD_REQUEST,
                    Json(serde_json::json!({ "error": "Invalid multipart body" })),
                )
            })?;

        let mut file_bytes: Option<Vec<u8>> = None;
        let mut filename = "import.xlsx".to_string();
        let mut content_type = String::new();

        while let Ok(Some(field)) = multipart.next_field().await {
            if field.name() == Some("file") {
                filename = field.file_name().unwrap_or("import.xlsx").to_string();
                match field.content_type() {
                    Some(declared) => content_type = declared.to_string(),
                    None => log::warn!(
                        "botsheet::import: multipart file has no content type; relying on magic bytes"
                    ),
                }
                if let Ok(bytes) = field.bytes().await {
                    file_bytes = Some(bytes.to_vec());
                }
            }
        }

        let bytes = file_bytes.ok_or_else(|| {
            (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": "No file uploaded" })),
            )
        })?;
        (bytes, filename, content_type)
    };

    // #2530 — admit before macro stripping, validation and the parser; the
    // permit is held through the whole import and released by RAII.
    let permit = admit(WorkClass::SheetsImport, bytes.len() as u64, Some(&user_id)).await?;
    log::debug!("sheet import admitted: class={}", permit.class().as_str());

    // #2522 — strip executable parts before the shared gate so a
    // macro-enabled workbook imports with macros removed. A machine-readable
    // notice is returned to the caller; the original bytes stay untouched.
    let stripped = match macro_strip::strip_executable_parts(&bytes) {
        Ok(result) => result,
        Err(error) => {
            log::warn!(
                "botsheet::import: macro stripping failed: {}",
                error.log_detail()
            );
            return Err(upload_policy::rejection_json(&error, &headers));
        }
    };
    let mut notices = Vec::new();
    let effective: &[u8] = match &stripped {
        Some(result) => {
            log::warn!(
                "botsheet::import: removed {} executable part(s) before conversion",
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
    let upload = match upload_policy::validate_upload(
        UploadClass::SpreadsheetImport,
        &filename,
        &content_type,
        effective,
    ) {
        Ok(upload) => upload,
        Err(error) => {
            log::warn!(
                "botsheet::import: upload policy refused: {}",
                error.log_detail()
            );
            if password_guard::is_encrypted_rejection(&error) {
                return Err(password_guard::actionable_rejection(&error, &headers));
            }
            return Err(upload_policy::rejection_json(&error, &headers));
        }
    };

    // #2522 — inspect and audit before the parser runs. The helper skips
    // CSV/TSV and legacy XLS, which are not packages.
    audit_hostile_upload(
        effective,
        &upload.filename,
        &headers,
        "botsheet::import",
        &upload_policy::HostileFilePolicy::default(),
    )?;

    let mut sheet =
        import_spreadsheet_bytes(effective, &upload.filename, &user_id).map_err(|e| {
            (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": e })),
            )
        })?;

    sheet.owner_id = user_id.clone();

    if let Err(e) = save_sheet_to_drive(&state, &user_id, &sheet).await {
        return Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(
                serde_json::json!({ "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(&e, "botsheet::handlers::export_import", None)}),
            ),
        ));
    }

    crate::import_notice::with_notices(sheet, notices)
}

#[cfg(test)]
#[cfg(feature = "xlsx")]
#[path = "hostile_import_tests.rs"]
mod hostile_import_tests;
