//! `POST /api/sheet/print-report` — a print area rendered as a real PDF
//! (#3200).
//!
//! The print-and-report workspace used to be a local render that never reached
//! the server. This endpoint turns its print areas and page setup into PDF
//! bytes produced by the workbook layout engine, with typed refusals the client
//! can branch on:
//!
//! | Situation | Status | `code` |
//! |-----------|--------|--------|
//! | workbook not saved or not loadable | 404 | `sheet_not_found` |
//! | range is not a single A1 area | 422 | `invalid_range` |
//! | worksheet index does not exist | 422 | `invalid_worksheet` |
//!
//! Policy gates mirror the export path (#3197/#3198): classification refusals
//! win, the audit trail records the print, and the PDF carries the watermark.

use crate::auth::{resolve_user_id, resolve_user_name, SheetError, SheetUser};
use crate::handlers::admission::{admit, sheet_payload_bytes};
use crate::handlers::policy::{
    audits_exports, deny_export, export_watermark, persist_policy, record_export,
};
use crate::pdf::{render_report, Paper, ReportError, ReportOptions, ReportRange, ScaleMode};
use crate::state::SheetState;
use crate::types::{PrintReportRequest, Spreadsheet, Worksheet};
use axum::{
    extract::{Extension, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    Json,
};
use botcore::WorkClass;
use std::sync::Arc;

/// Refuses absurd print areas before a page is laid out: 200k cells is far
/// beyond any printable range and protects the renderer from a one-cell range
/// over the whole grid.
const MAX_REPORT_CELLS: u64 = 200_000;

fn not_found(message: &str) -> SheetError {
    (
        StatusCode::NOT_FOUND,
        Json(serde_json::json!({ "error": message, "code": "sheet_not_found" })),
    )
}

fn unprocessable(error: ReportError) -> SheetError {
    (
        StatusCode::UNPROCESSABLE_ENTITY,
        Json(serde_json::json!({ "error": error.message(), "code": error.code() })),
    )
}

fn internal(error: &str) -> SheetError {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(serde_json::json!({
            "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(
                error,
                "botsheet::handlers::print_report",
                None
            ),
            "code": "report_render_failed",
        })),
    )
}

pub async fn handle_print_report(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Json(req): Json<PrintReportRequest>,
) -> Result<(HeaderMap, Vec<u8>), SheetError> {
    let user_id = resolve_user_id(user.as_deref())?;
    let user_name = resolve_user_name(user.as_deref())?;

    let sheet_id = botsheet_core::state::resolve_sheet_id(&state, &user_id, &req.id).await;
    if sheet_id.is_empty() {
        return Err(not_found("Save the workbook before printing it"));
    }
    let session = state
        .sessions
        .get_or_load(&state, &user_id, &sheet_id)
        .await
        .map_err(|error| {
            log::warn!("print report: workbook {sheet_id} not loadable: {error}");
            not_found("The workbook could not be loaded")
        })?;

    let range = ReportRange::parse(&req.range).map_err(unprocessable)?;
    if range.cell_count() > MAX_REPORT_CELLS {
        log::warn!(
            "print report: range {} covers {} cells, refused",
            range.to_a1(),
            range.cell_count()
        );
        return Err(unprocessable(ReportError::InvalidRange));
    }
    if let Some(error) = deny_export(&sheet_id, "pdf") {
        return Err(error);
    }

    let sheet = session.sheet.read().await.clone();
    let index = req.worksheet.unwrap_or(0);
    let worksheet = sheet
        .worksheets
        .get(index)
        .ok_or_else(|| unprocessable(ReportError::InvalidWorksheet))?;

    let permit = admit(
        WorkClass::OfficeExport,
        sheet_payload_bytes(&sheet),
        Some(&user_id),
    )
    .await?;
    log::debug!("print report admitted: class={}", permit.class().as_str());

    let options = report_options(&req, worksheet, export_watermark(&sheet.id));
    let pdf = render_report(worksheet, range, &options).map_err(|error| internal(&error))?;

    if audits_exports(&sheet_id) {
        record_export(&sheet_id, &user_name, "pdf")?;
        persist_policy(&state, &user_id, &session).await?;
    }

    pdf_download(&sheet, range, pdf)
}

/// Resolves the dialog's page setup, preferring the request over the
/// worksheet's stored `<pageSetup>`/`<pageMargins>`.
fn report_options(
    req: &PrintReportRequest,
    worksheet: &Worksheet,
    watermark: Option<String>,
) -> ReportOptions {
    let setup = worksheet.print_setup.as_ref();
    let landscape = match req.orientation.as_deref() {
        Some(value) => value.eq_ignore_ascii_case("landscape"),
        None => setup
            .and_then(|setup| setup.orientation.as_deref())
            .is_some_and(|value| value.eq_ignore_ascii_case("landscape")),
    };
    let paper = req
        .paper
        .as_deref()
        .map(Paper::parse)
        .or_else(|| setup.and_then(|setup| setup.paper_size).map(paper_from_code))
        .unwrap_or(Paper::A4);
    let scale = match req.scale_mode.as_deref() {
        Some(mode) if mode.eq_ignore_ascii_case("percent") => {
            ScaleMode::Percent(req.percent.unwrap_or(100).clamp(10, 200))
        }
        Some(_) => ScaleMode::Fit(req.fit_to_width.unwrap_or(1).min(20)),
        None => match setup {
            Some(setup) if setup.fit_to_page == Some(true) => {
                let width = setup.fit_to_width.unwrap_or(1);
                let width = if width == 0 { 1 } else { width.min(20) };
                ScaleMode::Fit(width)
            }
            Some(setup) if setup.fit_to_page == Some(false) => match setup.scale {
                Some(percent) if percent > 0 => ScaleMode::Percent(percent.clamp(10, 200)),
                _ => match setup.fit_to_width {
                    Some(width) => ScaleMode::Fit(width.min(20)),
                    None => ScaleMode::Fit(1),
                },
            },
            _ => match setup.and_then(|setup| setup.fit_to_width) {
                Some(width) => ScaleMode::Fit(width.min(20)),
                None => ScaleMode::Fit(1),
            },
        },
    };
    let repeat_rows = req
        .repeat_rows
        .as_deref()
        .and_then(parse_row_span)
        .or_else(|| {
            setup
                .and_then(|setup| setup.print_titles.as_ref())
                .and_then(|titles| titles.rows.as_deref())
                .and_then(parse_row_span)
        });

    ReportOptions {
        landscape,
        paper,
        scale,
        repeat_rows,
        gridlines: req.gridlines.unwrap_or(false),
        page_numbers: req.page_numbers.unwrap_or(true),
        title: req.title.clone(),
        watermark,
    }
}

/// Excel paper-size code to paper: 1 Letter, 5 Legal, 8 A3, 9 A4.
fn paper_from_code(code: u32) -> Paper {
    match code {
        1 => Paper::Letter,
        5 => Paper::Legal,
        8 => Paper::A3,
        _ => Paper::A4,
    }
}

/// Parses the 1-based row span of a repeated title (`1:3` or `2`).
fn parse_row_span(text: &str) -> Option<(u32, u32)> {
    let raw = text.trim();
    if raw.is_empty() {
        return None;
    }
    let (first, last) = raw.split_once(':').map_or((raw, raw), |pair| pair);
    let first: u32 = first.trim().parse().ok()?;
    let last: u32 = last.trim().parse().ok()?;
    if first == 0 || last < first || last - first > 50 {
        return None;
    }
    Some((first - 1, last - 1))
}

/// `application/pdf` with a download name, its byte length and the range it
/// printed, so the client never guesses what it received.
fn pdf_download(
    sheet: &Spreadsheet,
    range: ReportRange,
    pdf: Vec<u8>,
) -> Result<(HeaderMap, Vec<u8>), SheetError> {
    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/pdf"),
    );
    let name = download_name(&sheet.name, range);
    match HeaderValue::from_str(&format!("attachment; filename=\"{name}\"")) {
        Ok(value) => {
            headers.insert(header::CONTENT_DISPOSITION, value);
        }
        Err(error) => {
            log::warn!("print report: filename {name:?} rejected: {error}");
            headers.insert(
                header::CONTENT_DISPOSITION,
                HeaderValue::from_static("attachment; filename=\"report.pdf\""),
            );
        }
    }
    match HeaderValue::from_str(&pdf.len().to_string()) {
        Ok(value) => {
            headers.insert(header::CONTENT_LENGTH, value);
        }
        Err(error) => log::warn!("print report: content length rejected: {error}"),
    }
    headers.insert(
        "x-gb-sheet-print-range",
        HeaderValue::from_str(&range.to_a1())
            .unwrap_or_else(|_| HeaderValue::from_static("unknown")),
    );
    Ok((headers, pdf))
}

/// ASCII-safe `<workbook>-<range>.pdf`; anything outside `[a-z0-9_-]` becomes
/// an underscore so the header value is always valid.
fn download_name(workbook: &str, range: ReportRange) -> String {
    let mut slug = String::with_capacity(workbook.len() + 12);
    for ch in workbook.chars() {
        match ch {
            'a'..='z' | '0'..='9' => slug.push(ch),
            'A'..='Z' => slug.push(ch.to_ascii_lowercase()),
            _ => slug.push('_'),
        }
    }
    let slug = slug.trim_matches('_').to_string();
    let slug = if slug.is_empty() {
        "report".to_string()
    } else {
        slug
    };
    let area = range.to_a1().to_ascii_lowercase().replace(':', "-");
    format!("{slug}-{area}.pdf")
}

#[cfg(test)]
#[path = "print_report_tests.rs"]
mod tests;
