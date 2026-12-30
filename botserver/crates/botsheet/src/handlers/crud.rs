use crate::auth::{resolve_user_id, SheetUser};
use crate::handlers::admission::admit;
use crate::state::{
    delete_sheet_from_drive, list_sheets_for, load_sheet_from_drive,
    persist_sheet_to_drive, SheetState,
};
use crate::storage::import::{
    create_new_spreadsheet, parse_csv_to_worksheets, parse_xlsx_to_worksheets,
};
use crate::storage::retains_snapshot;
use crate::types::{
    LoadQuery, SaveRequest, SearchQuery, ShareRequest, Spreadsheet,
    SpreadsheetMetadata,
};
use crate::ui_fragments::Lang;
use axum::{
    extract::{Extension, Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use botcore::WorkClass;
use chrono::Utc;
use sha2::Digest;

use std::collections::HashMap;
use std::sync::Arc;
use uuid::Uuid;

mod drive_xlsb;

/// #2530 — cheap estimate of a full-snapshot JSON save: each cell counts as
/// 128 bytes (the same convention as `sheet_payload_bytes` in the admission
/// bridge) plus the literal name. Measuring the request by re-serializing it
/// would allocate the buffer the gate exists to bound, so we never do that.
pub(crate) fn save_payload_bytes(req: &SaveRequest) -> u64 {
    let cells: usize = req.worksheets.iter().map(|sheet| sheet.data.len()).sum();
    let name_bytes = req.name.as_deref().map_or(0, str::len);
    (cells as u64)
        .saturating_mul(128)
        .saturating_add(name_bytes as u64)
}

pub async fn handle_new_sheet(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
) -> Result<Json<Spreadsheet>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = resolve_user_id(user.as_deref())?;
    let sheet = create_new_spreadsheet(&user_id);
    // An unsaved workbook has no Drive object yet, so `get_or_load` would
    // answer 404 for the first `/version`, `/window` and `/range` read and the
    // collaboration socket could not address it. Register the in-memory
    // session (tenant-scoped by user id) now; the first write or save
    // persists the same document.
    state
        .sessions
        .insert(&user_id, &sheet.id, sheet.clone())
        .await;
    Ok(Json(sheet))
}

pub async fn handle_list_sheets(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
) -> Result<Json<Vec<SpreadsheetMetadata>>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = resolve_user_id(user.as_deref())?;
    let user_name = user
        .as_deref()
        .map(|value| value.name.clone())
        .unwrap_or_default();

    match list_sheets_for(&state, &user_id, &user_name).await {
        Ok(sheets) => Ok(Json(sheets)),
        Err(e) => {
            log::error!("Failed to list sheets: {e}");
            Ok(Json(Vec::new()))
        }
    }
}

pub async fn handle_search_sheets(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Query(query): Query<SearchQuery>,
) -> Result<Json<Vec<SpreadsheetMetadata>>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = resolve_user_id(user.as_deref())?;
    let user_name = user
        .as_deref()
        .map(|value| value.name.clone())
        .unwrap_or_default();

    let sheets = match list_sheets_for(&state, &user_id, &user_name).await {
        Ok(sheets) => sheets,
        Err(e) => {
            log::warn!("Failed to search sheets in drive: {e}");
            Vec::new()
        }
    };

    let filtered = if let Some(q) = query.q {
        let q_lower = q.to_lowercase();
        sheets
            .into_iter()
            .filter(|s| s.name.to_lowercase().contains(&q_lower))
            .collect()
    } else {
        sheets
    };

    Ok(Json(filtered))
}

pub async fn handle_load_sheet(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    headers: HeaderMap,
    Query(query): Query<LoadQuery>,
) -> Result<Json<Spreadsheet>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = resolve_user_id(user.as_deref())?;

    let sheet_id = query.id.as_deref().ok_or_else(|| {
        (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "error": "Sheet ID is required",
                "code": "sheet_id_required",
            })),
        )
    })?;

    let sheet_id = botsheet_core::state::resolve_sheet_id(&state, &user_id, sheet_id).await;
    if sheet_id.is_empty() {
        return Err((
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({
                "error": "Sheet not found",
                "code": "sheet_not_found",
            })),
        ));
    }

    let session = state
        .sessions
        .get_or_load(&state, &user_id, &sheet_id)
        .await
        // #3731 — a failed read must not look like a missing workbook: answer
        // a retryable storage error so the editor keeps the previous document.
        .map_err(crate::handlers::sheet_load_error)?;

    let mut sheet = session.sheet.read().await.clone();
    // #3701 — a first-viewport preview must not carry the retained 50 MB
    // package (or its server-only marker) back over the wire.
    #[cfg(feature = "xlsx")]
    crate::storage::xlsx_first_window::strip_preview_details(&mut sheet);
    botsheet_core::engine::formats::apply_formats_to_sheet_locale(
        &mut sheet,
        Lang::from_headers(&headers).number_locale(),
    );
    Ok(Json(sheet))
}

/// Body of `POST /api/sheet/load-from-drive`.
///
/// `path` names the file; `bucket` names the Drive bucket the user selected.
/// The bucket is a request, never an authority: it is resolved against the
/// caller's tenant by [`crate::tenant_access`] and a foreign bucket answers
/// `403` (#3173).
#[derive(serde::Deserialize)]
pub struct LoadFromDriveBody {
    #[serde(default)]
    bucket: Option<String>,
    path: String,
}

pub async fn handle_load_from_drive(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    headers: HeaderMap,
    Json(req): Json<LoadFromDriveBody>,
) -> Result<Response, (StatusCode, Json<serde_json::Value>)> {
    let user_id = resolve_user_id(user.as_deref())?;
    // #3173 — resolve (and validate) the bucket BEFORE the repository read.
    let bucket = crate::tenant_access::resolve_tenant_bucket(&user_id, req.bucket.as_deref())?;
    crate::tenant_access::ensure_owner_path(&user_id, &req.path)?;

    let drive = state.drive.as_ref().ok_or_else(|| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({ "error": "Drive not available" })),
        )
    })?;

    let file_name = req.path.rsplit('/').next().unwrap_or("Spreadsheet");
    // `report.xlsx` -> "report"; `rsplit('.').next_back()` returned the
    // extension ("xlsx"), which then became the workbook and CSV tab name.
    let sheet_name = file_name
        .rsplit_once('.')
        .map(|(stem, _)| stem)
        .unwrap_or(file_name)
        .to_string();

    // Deterministic working-copy id: SHA-256(bucket|path) truncated to a v4
    // UUID, so reopening the same source reuses its prior edits.
    let digest = sha2::Sha256::digest(format!("{}|{}", bucket, req.path).as_bytes());
    let mut id_bytes = [0u8; 16];
    id_bytes.copy_from_slice(&digest[..16]);
    let sheet_id = Uuid::from_bytes(id_bytes).to_string();

    // Reuse an existing working copy (with any prior edits) BEFORE fetching the
    // source package. A valid edited copy is authoritative: old source cells
    // must never replace newer edits, and the source GET is wasted work.
    let locale = Lang::from_headers(&headers).number_locale();
    if let Ok(mut existing) =
        load_sheet_from_drive(&state, &user_id, &Some(sheet_id.clone())).await
    {
        #[cfg(feature = "xlsx")]
        crate::storage::xlsx_first_window::strip_preview_details(&mut existing);
        botsheet_core::engine::formats::apply_formats_to_sheet_locale(&mut existing, locale);
        return Ok(Json(existing).into_response());
    }

    let bytes = drive.get_object(&bucket, &req.path).await.map_err(|e| {
        // The drive error names the bucket and object path — log it and answer
        // with the lookup result only.
        log::warn!(
            "sheet load: drive read of {}/{} failed: {}",
            bucket,
            req.path,
            e
        );
        (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "File not found" })),
        )
    })?;

    let ext = drive_xlsb::drive_format(file_name, &bytes);

    // #3701 — a workbook above the import budget is answered as a bounded first
    // viewport instead of failing the open or materialising every cell. The
    // response names the truncation and where the next window starts; the full
    // package stays server-side and `/window` streams later rectangles.
    let budget = crate::handlers::admission::import_budget(WorkClass::SheetsImport);
    let is_xlsx = matches!(ext.as_str(), "xlsx" | "xlsm");
    // Large previews retain the compressed package and a bounded viewport.
    // Price them using the Drive payload limit. Full parsing reserves the
    // higher Sheets expansion allowance from the same process-wide ledger.
    let admission_class = if is_xlsx && bytes.len() as u64 > budget.max_bytes {
        WorkClass::DriveUpload
    } else {
        WorkClass::SheetsImport
    };
    let _permit = admit(admission_class, bytes.len() as u64, Some(&user_id)).await?;
    let mut preflight_passed = false;
    #[cfg(feature = "xlsx")]
    if is_xlsx {
        if crate::storage::xlsx_first_window::needs_first_window(
            &bytes,
            budget.max_bytes,
            budget.max_rows,
        )
        .map_err(|error| (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "error": error }))))?
        {
            let range = crate::storage::xlsx_first_window::XlsxWindowRange::first_viewport();
            let (preview, window) = crate::storage::xlsx_first_window::build_preview_sheet(
                bytes,
                range,
                sheet_id.clone(),
                sheet_name.clone(),
                user_id.clone(),
                bucket.clone(),
                req.path.clone(),
            )
            .map_err(|e| {
                (
                    StatusCode::BAD_REQUEST,
                    Json(serde_json::json!({ "error": e })),
                )
            })?;
            let mut preview = preview;
            // Keep the retained package only in the session; the response must
            // not carry a base64 copy of a 50 MB workbook.
            let retained = preview.source_bytes.take();
            let mut response_sheet = preview.clone();
            preview.source_bytes = retained;
            crate::storage::xlsx_first_window::mark_preview(&mut preview);
            state
                .sessions
                .insert(&user_id, &sheet_id, preview)
                .await;
            log::info!(
                "Sheet open: first-viewport preview id={sheet_id} rows={} cells={} truncated={} pending={}",
                window.rows_examined,
                window.cells_examined,
                window.truncated,
                window.pending
            );
            crate::storage::xlsx_first_window::strip_preview_details(&mut response_sheet);
            botsheet_core::engine::formats::apply_formats_to_sheet_locale(
                &mut response_sheet,
                locale,
            );
            let mut body = serde_json::to_value(&response_sheet).map_err(|e| {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(serde_json::json!({ "error": format!("Failed to encode preview: {e}") })),
                )
            })?;
            if let Some(object) = body.as_object_mut() {
                object.insert(
                    "first_viewport".to_string(),
                    serde_json::json!({
                        "worksheet": window.worksheet_index,
                        "worksheet_name": window.worksheet_name,
                        "complete": window.complete(),
                        "truncated": window.truncated,
                        "pending": window.pending,
                        "status": window.status(),
                        "range": {
                            "start_row": range.start_row,
                            "start_col": range.start_col,
                            "end_row": range.end_row,
                            "end_col": range.end_col,
                        },
                        "rows_examined": window.rows_examined,
                        "cells_examined": window.cells_examined,
                        "shared_strings_examined": window.shared_strings_examined,
                        "continuation": {
                            "next_row": window.continuation.next_row,
                            "next_col": window.continuation.next_col,
                        },
                    }),
                );
            }
            return Ok((StatusCode::PARTIAL_CONTENT, Json(body)).into_response());
        }
        preflight_passed = true;
    }

    let mut import_report = None;
    let mut worksheets = match ext.as_str() {
        "csv" | "tsv" => {
            let delimiter = if ext == "tsv" { b'\t' } else { b',' };
            parse_csv_to_worksheets(&bytes, delimiter, &sheet_name).map_err(|e| {
                (
                    StatusCode::BAD_REQUEST,
                    Json(serde_json::json!({ "error": e })),
                )
            })?
        }
        "xlsx" | "xlsm" if preflight_passed => {
            crate::storage::import::parse_xlsx_to_worksheets_after_preflight(&bytes, &ext)
                .map_err(|e| {
                    (
                        StatusCode::BAD_REQUEST,
                        Json(serde_json::json!({ "error": e })),
                    )
                })?
        }
        "xlsb" => {
            let import = drive_xlsb::read(&bytes, file_name, &headers)?;
            import_report = Some(import.report);
            import.worksheets
        }
        "xlsx" | "xls" | "ods" | "xlsm" => parse_xlsx_to_worksheets(&bytes, &ext)
            .map_err(|e| {
                (
                    StatusCode::BAD_REQUEST,
                    Json(serde_json::json!({ "error": e })),
                )
            })?,
        _ => {
            return Err((
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": format!("Unsupported format: .{ext}") })),
            ));
        }
    };

    if matches!(ext.as_str(), "xlsx" | "xlsm") {
        crate::storage::xlsx_rules_context::resolve_workbook_rules(&bytes, &mut worksheets);
    }

    let sheet = Spreadsheet {
        id: sheet_id.clone(),
        name: sheet_name,
        owner_id: user_id.clone(),
        worksheets,
        created_at: Utc::now(),
        updated_at: Utc::now(),
        named_ranges: None,
        external_links: None,
        source_bucket: Some(bucket.clone()),
        source_path: Some(req.path.clone()),
        // Retain the original package for the save-back merge (#788).
        // #2043 — keep it for .ods/.xls too: the snapshot is what makes the
        // loss explicit (a non-OOXML package cannot be patched, so the save
        // writes a named sibling instead of overwriting the source), and a
        // future format-aware patcher can use it. `csv`/`tsv` have no package.
        source_bytes: if retains_snapshot(&ext) {
            Some(bytes)
        } else {
            None
        },
        acl: HashMap::new(),
    };

    // Persist (no export hook — opening must not rewrite the source).
    if let Err(e) = persist_sheet_to_drive(&state, &user_id, &sheet).await {
        log::warn!("Sheet open: failed to persist working copy: {e}");
    }

    // Return display-formatted metadata + cells only; the persisted model
    // keeps raw values and the retained package for save-back.
    let mut response = sheet;
    #[cfg(feature = "xlsx")]
    crate::storage::xlsx_first_window::strip_preview_details(&mut response);
    botsheet_core::engine::formats::apply_formats_to_sheet_locale(&mut response, locale);
    if let Some(report) = import_report {
        response.source_bytes = None;
        return crate::import_notice::with_notices_and_report(response, Vec::new(), Some(report))
            .map(IntoResponse::into_response);
    }
    Ok(Json(response).into_response())
}

mod handle_save_sheet;
pub use handle_save_sheet::*;
mod handle_sheet_access;
pub use handle_sheet_access::*;

mod sheet_ops;
pub use sheet_ops::*;

#[cfg(test)]
mod tests {
    use super::*;
    use botcore::{CgroupMemory, CgroupSource, MemoryAdmission, MemoryPolicy};
    use botsheet_core::types::Worksheet;

    const MIB: u64 = 1024 * 1024;

    fn request(cells: usize, name: &str) -> SaveRequest {
        let mut worksheet = Worksheet::default();
        for index in 0..cells {
            worksheet
                .data
                .insert(format!("A{index}"), Default::default());
        }
        SaveRequest {
            id: None,
            name: Some(name.to_string()),
            worksheets: vec![worksheet],
            action: None,
        }
    }

    #[test]
    fn save_payload_counts_cells_and_name() {
        assert_eq!(save_payload_bytes(&request(10, "abc")), 10 * 128 + 3);
        assert_eq!(save_payload_bytes(&request(0, "")), 0);
    }

    #[test]
    fn json_save_over_the_eight_mib_cap_is_a_typed_413() {
        let ceiling = CgroupMemory {
            limit_bytes: 4096 * MIB,
            current_bytes: None,
            source: CgroupSource::V2,
        };
        let gate = MemoryAdmission::new(MemoryPolicy::from_ceiling(ceiling));
        let payload = save_payload_bytes(&request(70_000, "salaries"));
        let result = gate.try_admit(WorkClass::OfficeJsonSave, payload);
        assert!(result.is_err());
        if let Err(error) = result {
            assert_eq!(error.status_code(), StatusCode::PAYLOAD_TOO_LARGE);
            assert_eq!(error.code(), "office_payload_too_large");
            let body = error.json_body().to_string();
            assert!(!body.contains("salaries"));
        }
    }

    #[test]
    fn json_save_under_the_cap_is_admitted() {
        let ceiling = CgroupMemory {
            limit_bytes: 4096 * MIB,
            current_bytes: None,
            source: CgroupSource::V2,
        };
        let gate = MemoryAdmission::new(MemoryPolicy::from_ceiling(ceiling));
        let payload = save_payload_bytes(&request(10, "Budget"));
        let result = gate.try_admit(WorkClass::OfficeJsonSave, payload);
        assert!(result.is_ok());
        if let Ok(permit) = result {
            assert_eq!(permit.class(), WorkClass::OfficeJsonSave);
        }
    }
}
