//! #3118 — People directory export.
//!
//! `GET /api/people/export` streams **every** row that matches the same
//! filters the grid uses (`?format=csv|zip`, default `csv`). The `.csv` and
//! `.zip` suffixed routes are the browser downloads: the `.csv` one prepends a
//! UTF-8 BOM so Excel opens accented names correctly, while the plain API
//! response stays BOM-free for scripts.
//!
//! CSV contract: RFC 4180, every field quoted, `\r\n` line endings, columns in
//! [`CSV_COLUMNS`] order, timestamps as RFC 3339 (`Z`).
//!
//! ZIP contract (`contacts.zip`): `contacts.csv` (the same file as the `.csv`
//! download, BOM included) and `people.json` — NDJSON, one full directory
//! record per line, including `custom_fields`. File names and entry order are
//! fixed, and archive entries carry a constant timestamp, so the pack diffs
//! cleanly between runs.

use super::*;
use crate::audit;
use crate::directory::{self, BoundFilters, DirectoryContact, DirectoryFilter};
use axum::http::{header, HeaderName};
use axum::response::{IntoResponse, Response};
use botlib::i18n::Locale;
use std::io::Write;

/// Rows fetched per `LIMIT`; the whole table is never loaded in one query.
const CHUNK: i64 = 1_000;
/// Default pack ceiling, overridable through `PEOPLE_EXPORT_MAX_ROWS`.
const DEFAULT_MAX_ROWS: i64 = 50_000;
const UTF8_BOM: &[u8] = b"\xEF\xBB\xBF";

/// Column order of `contacts.csv`. Kept next to the row mapping so a new
/// column cannot be added to one without the other (#3118).
pub(crate) const CSV_COLUMNS: [&str; 21] = [
    "id",
    "first_name",
    "last_name",
    "email",
    "phone",
    "mobile",
    "company",
    "job_title",
    "source",
    "status",
    "tags",
    "owner_id",
    "address_line1",
    "address_line2",
    "city",
    "state",
    "postal_code",
    "country",
    "notes",
    "created_at",
    "updated_at",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExportFormat {
    Csv,
    Zip,
}

impl ExportFormat {
    fn audit_action(self) -> &'static str {
        match self {
            ExportFormat::Csv => "export_csv",
            ExportFormat::Zip => "export_zip",
        }
    }

    fn label(self) -> &'static str {
        match self {
            ExportFormat::Csv => "csv",
            ExportFormat::Zip => "zip",
        }
    }
}

/// `GET /api/people/export` — API shape, no BOM.
pub async fn export_people(
    State(state): State<Arc<PeopleState>>,
    headers: HeaderMap,
    Query(filter): Query<DirectoryFilter>,
) -> Result<Response, ApiError> {
    let locale = locale_from_headers(&headers);
    let format = match filter.format.as_deref().map(str::trim) {
        None | Some("") | Some("csv") => ExportFormat::Csv,
        Some("zip") => ExportFormat::Zip,
        Some(_) => return Err(api_error(&locale, StatusCode::BAD_REQUEST, "error-http-400")),
    };
    run_export(&state, &headers, &filter, format, false)
}

/// `GET /api/people/export.csv` — Excel-friendly download (UTF-8 BOM).
pub async fn export_people_csv(
    State(state): State<Arc<PeopleState>>,
    headers: HeaderMap,
    Query(filter): Query<DirectoryFilter>,
) -> Result<Response, ApiError> {
    run_export(&state, &headers, &filter, ExportFormat::Csv, true)
}

/// `GET /api/people/export.zip` — CSV plus the NDJSON pack.
pub async fn export_people_zip(
    State(state): State<Arc<PeopleState>>,
    headers: HeaderMap,
    Query(filter): Query<DirectoryFilter>,
) -> Result<Response, ApiError> {
    run_export(&state, &headers, &filter, ExportFormat::Zip, true)
}

fn run_export(
    state: &PeopleState,
    headers: &HeaderMap,
    filter: &DirectoryFilter,
    format: ExportFormat,
    bom: bool,
) -> Result<Response, ApiError> {
    let locale = locale_from_headers(headers);
    let mut conn = state
        .pool
        .get()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let branch_id = tenant_branch(headers, &mut conn)?;
    let bound = filter.bound();
    let total = directory::count_rows(&mut conn, branch_id, &bound)
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let max = max_export_rows();
    if total > max {
        return Err(api_error_with_args(
            &locale,
            StatusCode::PAYLOAD_TOO_LARGE,
            "people-export-too-large",
            &[("count", total.to_string()), ("max", max.to_string())],
        ));
    }

    let rendered = render(
        &mut conn,
        branch_id,
        &bound,
        total,
        bom,
        format == ExportFormat::Zip,
        &locale,
    )?;

    audit::record(
        state,
        headers,
        branch_id,
        format.audit_action(),
        serde_json::json!({ "rows": total, "format": format.label() }),
    );

    let date = chrono::Utc::now().format("%Y-%m-%d").to_string();
    match format {
        ExportFormat::Csv => Ok((
            [
                (header::CONTENT_TYPE, "text/csv; charset=utf-8".to_string()),
                (
                    header::CONTENT_DISPOSITION,
                    format!("attachment; filename=\"contacts-{date}.csv\""),
                ),
                (HeaderName::from_static("x-total-count"), total.to_string()),
            ],
            rendered.csv,
        )
            .into_response()),
        ExportFormat::Zip => {
            let archive = build_zip(&rendered).map_err(|e| {
                log::error!("people export: zip build failed: {e}");
                api_error(&locale, StatusCode::INTERNAL_SERVER_ERROR, "error-http-500")
            })?;
            Ok((
                [
                    (header::CONTENT_TYPE, "application/zip".to_string()),
                    (
                        header::CONTENT_DISPOSITION,
                        "attachment; filename=\"contacts.zip\"".to_string(),
                    ),
                    (HeaderName::from_static("x-total-count"), total.to_string()),
                ],
                archive,
            )
                .into_response())
        }
    }
}

fn max_export_rows() -> i64 {
    std::env::var("PEOPLE_EXPORT_MAX_ROWS")
        .ok()
        .and_then(|value| value.trim().parse::<i64>().ok())
        .filter(|value| *value > 0)
        .unwrap_or(DEFAULT_MAX_ROWS)
}

struct Rendered {
    csv: Vec<u8>,
    json: Vec<u8>,
}

/// Pages the directory in [`CHUNK`] sized queries and renders both payloads in
/// one pass, so `contacts.csv` and `people.json` can never disagree.
fn render(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    filter: &BoundFilters,
    total: i64,
    bom: bool,
    with_json: bool,
    locale: &Locale,
) -> Result<Rendered, ApiError> {
    let mut csv = Vec::with_capacity(total.max(0) as usize * 96 + 256);
    if bom {
        csv.extend_from_slice(UTF8_BOM);
    }
    csv.extend_from_slice(csv_header().as_bytes());

    let mut json = Vec::new();
    let mut offset = 0i64;
    while offset < total {
        let rows = directory::page_rows(conn, branch_id, filter, CHUNK, offset)
            .map_err(|e| api_error_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
        if rows.is_empty() {
            break;
        }
        offset += rows.len() as i64;
        for row in &rows {
            push_csv_row(&mut csv, row);
            if with_json {
                let record = contact_json(row);
                let line = serde_json::to_vec(&record).map_err(|e| {
                    log::error!("people export: record serialization failed: {e}");
                    api_error(locale, StatusCode::INTERNAL_SERVER_ERROR, "error-http-500")
                })?;
                json.extend_from_slice(&line);
                json.push(b'\n');
            }
        }
    }

    Ok(Rendered { csv, json })
}

fn csv_header() -> String {
    let fields: Vec<String> = CSV_COLUMNS.iter().map(|name| csv_field(name)).collect();
    format!("{}\r\n", fields.join(","))
}

/// RFC 4180 quoting: always quoted, `"` doubled. Always quoting also covers
/// commas, CR/LF and leading/trailing spaces without a per-field decision.
pub(crate) fn csv_field(value: &str) -> String {
    let value = botsecurity_core::csv::spreadsheet_text(value);
    format!("\"{}\"", value.replace('"', "\"\""))
}

fn opt(value: &Option<String>) -> String {
    value.clone().unwrap_or_default()
}

fn tags_text(tags: &Option<Vec<Option<String>>>) -> String {
    tags.as_ref()
        .map(|list| {
            list.iter()
                .filter_map(|tag| tag.clone())
                .filter(|tag| !tag.is_empty())
                .collect::<Vec<String>>()
                .join(";")
        })
        .unwrap_or_default()
}

fn timestamp(value: &DateTime<Utc>) -> String {
    value.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

fn push_csv_row(out: &mut Vec<u8>, row: &DirectoryContact) {
    let fields: [String; 21] = [
        row.id.to_string(),
        opt(&row.first_name),
        opt(&row.last_name),
        opt(&row.email),
        opt(&row.phone),
        opt(&row.mobile),
        opt(&row.company),
        opt(&row.job_title),
        opt(&row.source),
        row.status.clone(),
        tags_text(&row.tags),
        row.owner_id.map(|id| id.to_string()).unwrap_or_default(),
        opt(&row.address_line1),
        opt(&row.address_line2),
        opt(&row.city),
        opt(&row.state),
        opt(&row.postal_code),
        opt(&row.country),
        opt(&row.notes),
        timestamp(&row.created_at),
        timestamp(&row.updated_at),
    ];
    let quoted: Vec<String> = fields.iter().map(|value| csv_field(value)).collect();
    out.extend_from_slice(quoted.join(",").as_bytes());
    out.extend_from_slice(b"\r\n");
}

/// One NDJSON record: every directory column, `tags` as a string array.
pub(crate) fn contact_json(row: &DirectoryContact) -> serde_json::Value {
    let tags: Vec<String> = row
        .tags
        .as_ref()
        .map(|list| {
            list.iter()
                .filter_map(|tag| tag.clone())
                .filter(|tag| !tag.is_empty())
                .collect()
        })
        .unwrap_or_default();

    serde_json::json!({
        "id": row.id,
        "first_name": row.first_name,
        "last_name": row.last_name,
        "email": row.email,
        "phone": row.phone,
        "mobile": row.mobile,
        "company": row.company,
        "job_title": row.job_title,
        "source": row.source,
        "status": row.status,
        "tags": tags,
        "owner_id": row.owner_id,
        "address_line1": row.address_line1,
        "address_line2": row.address_line2,
        "city": row.city,
        "state": row.state,
        "postal_code": row.postal_code,
        "country": row.country,
        "notes": row.notes,
        "custom_fields": row.custom_fields,
        "created_at": timestamp(&row.created_at),
        "updated_at": timestamp(&row.updated_at),
    })
}

/// `contacts.zip` with `contacts.csv` and `people.json`, stored (no
/// compression) so the pack never needs an optional zip backend.
fn build_zip(rendered: &Rendered) -> std::io::Result<Vec<u8>> {
    let mut buffer = std::io::Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut buffer);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored)
            .unix_permissions(0o644);
        writer.start_file("contacts.csv", options)?;
        writer.write_all(&rendered.csv)?;
        writer.start_file("people.json", options)?;
        writer.write_all(&rendered.json)?;
        writer.finish()?;
    }
    Ok(buffer.into_inner())
}

#[cfg(test)]
#[path = "export_tests.rs"]
mod export_tests;
