//! Byte rendering for the export formats (split from
//! [`super::export_import`] so that file can hold the admission, policy and
//! audit gates without passing the 450-line limit).
//!
//! Rendering never decides *whether* an export may happen: the caller has
//! already asked the workbook policy (#3197).

use crate::auth::SheetError;
use crate::export::{
    export_to_csv, export_to_html, export_to_json, export_to_markdown, export_to_ods,
    export_to_pdf_data_with_pages,
};
use crate::types::{ExportRequest, Spreadsheet};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::Json;

/// Uniform content-type headers for the download arms; the xlsx arm adds its
/// fidelity marker on top (an array literal and a `HeaderMap` do not unify).
fn content_headers(content_type: &'static str) -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    headers
}

/// Numeric fidelity counter as an ASCII header value (#3265).
fn header_number(value: usize) -> HeaderValue {
    HeaderValue::try_from(value.to_string()).unwrap_or_else(|_| HeaderValue::from_static("0"))
}

fn internal(error: String) -> SheetError {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(serde_json::json!({
            "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(
                &error,
                "botsheet::handlers::export_render",
                None
            ),
        })),
    )
}

/// Renders the workbook in the requested format. `watermark` is the text the
/// workbook policy requires (#3198): the rendered PDF carries it on every page,
/// text formats get it appended by [`super::policy::stamp_text_export`] and the
/// caller sets the `x-gb-sheet-watermark` header for every format.
pub fn render_export(
    sheet: &Spreadsheet,
    req: &ExportRequest,
    watermark: Option<&str>,
) -> Result<(HeaderMap, Vec<u8>), SheetError> {
    // #3701 — a first-viewport preview is not the whole workbook. Rendering it
    // would produce a download that silently omits every unloaded cell, so the
    // export is refused (and the source file stays untouched).
    #[cfg(feature = "xlsx")]
    if crate::storage::xlsx_first_window::is_preview_sheet(sheet) {
        return Err((
            StatusCode::CONFLICT,
            Json(serde_json::json!({
                "error": "This sheet is still a first-viewport preview; wait for the full workbook before exporting.",
                "code": "sheet_preview_incomplete",
            })),
        ));
    }

    match req.format.as_str() {
        "csv" => {
            let csv = export_to_csv(sheet);
            Ok((content_headers("text/csv"), csv.into_bytes()))
        }
        "xlsx" => {
            // #2043 — export takes the same route as save-back: patch the
            // retained package when one exists so charts, comments,
            // conditional formats and images survive; rebuild only when there
            // is nothing to patch, and label the result so the loss is never
            // silent.
            let produced = crate::storage::produce_xlsx(sheet).map_err(internal)?;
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
                HeaderValue::from_static(produced.plan.as_str()),
            );
            headers.insert(
                "x-gb-xlsx-fidelity-reason",
                HeaderValue::from_static(
                    produced
                        .plan
                        .regenerate_reason()
                        .map(crate::storage::RegenerateReason::as_str)
                        .unwrap_or("none"),
                ),
            );
            // #3265 — the Preserve path rewrites only the cells the save
            // changed; publish how many were kept byte-identical and how many
            // were re-emitted, plus the typed degradations.
            headers.insert(
                "x-gb-cells-preserved",
                header_number(produced.report.cells_preserved),
            );
            headers.insert(
                "x-gb-cells-reemitted",
                header_number(produced.report.cells_reemitted),
            );
            headers.insert(
                "x-gb-passthrough-warnings",
                header_number(produced.report.warnings.len()),
            );
            if produced.report.is_degraded() {
                if let Ok(codes) = HeaderValue::try_from(produced.report.warning_codes()) {
                    headers.insert("x-gb-passthrough-warning-codes", codes);
                }
            }
            // #3192 — pivot tables are modelled but only the Preserve path can
            // re-emit their package parts; a Regenerate save drops them and
            // says so here instead of losing them silently.
            if let Some(report) =
                botsheet_core::types::PivotReport::from_worksheets(&sheet.worksheets)
            {
                let preserved = produced.plan == crate::storage::XlsxPlan::Preserve;
                if !preserved {
                    log::warn!(
                        "sheet export regenerated without {} pivot table(s): {}",
                        report.pivots,
                        report.summary()
                    );
                }
                headers.insert(
                    "x-gb-xlsx-pivots",
                    HeaderValue::from_static(if preserved { "preserved" } else { "dropped" }),
                );
                headers.insert(
                    "x-gb-xlsx-pivot-badge",
                    HeaderValue::from_static(report.badge()),
                );
            } else {
                headers.insert("x-gb-xlsx-pivots", HeaderValue::from_static("none"));
            }
            Ok((headers, produced.bytes))
        }
        "json" => {
            let json = export_to_json(sheet);
            Ok((content_headers("application/json"), json.into_bytes()))
        }
        "html" => {
            let html = export_to_html(sheet);
            Ok((content_headers("text/html"), html.into_bytes()))
        }
        "ods" => {
            let ods = export_to_ods(sheet).map_err(internal)?;
            Ok((
                content_headers("application/vnd.oasis.opendocument.spreadsheet"),
                ods,
            ))
        }
        "md" | "markdown" => {
            let md = export_to_markdown(sheet);
            Ok((content_headers("text/markdown"), md.into_bytes()))
        }
        "pdf" => {
            // #3807 — the downloaded PDF uses the same orientation and scale
            // the dialog previewed; a preview that says landscape 150% must
            // produce a landscape 150% file, not the old portrait 100% default.
            let (landscape, scale) = super::print_scale::layout_from_request(
                req.orientation.as_deref(),
                req.scale.as_deref(),
            )?;
            let (pdf, _pages) =
                export_to_pdf_data_with_pages(sheet, landscape, scale, watermark).map_err(internal)?;
            // Stream the bytes: the download UI saves the response body as a
            // file, so returning base64 here produced a corrupt PDF. The print
            // preview builds its own data URL from the same renderer.
            Ok((content_headers("application/pdf"), pdf))
        }
        _ => Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Unsupported format" })),
        )),
    }
}
