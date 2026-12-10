//! Goals import handlers (#3214).
//!
//! `POST /api/goals/import` accepts a CSV, JSON or spreadsheet document either
//! as the raw body (`Content-Type: text/csv` / `application/json` /
//! `application/vnd.openxmlformats-officedocument.spreadsheetml.sheet`) or
//! wrapped in a JSON envelope
//! (`{"format":"sheet","dry_run":false,"content_base64":"..."}`). It is a dry
//! run by default: the response is a row-level report and nothing is written
//! until the caller sends `dry_run=false`. A committed import returns a batch
//! id that `POST /api/goals/import/undo` accepts as its token.
//!
//! Partial-error policy: a row that fails validation is reported and skipped;
//! every valid row of the same document is written in a single transaction, so
//! a commit never leaves half a file behind. A dry run writes nothing at all.

use super::import_apply::apply_plan;
use super::import_parse::{normalise_period, parse_document_bytes};
use super::import_plan::plan_import;
use super::import_state::{load_existing, resolve_owners};
use super::import_types::{
    GoalsImportQuery, ImportFormat, ImportReport, UndoImportRequest, UndoReport,
};
use super::import_undo::undo_batch;
use super::*;
use axum::body::Bytes;
use axum::http::{header, HeaderMap};
use base64::Engine as _;
use std::collections::BTreeSet;

struct DecodedImport {
    format: ImportFormat,
    payload: Vec<u8>,
    worksheet: Option<String>,
    dry_run: bool,
}

fn sniff_format(text: &str) -> ImportFormat {
    let head = text.trim_start();
    if head.starts_with('{') || head.starts_with('[') {
        ImportFormat::Json
    } else {
        ImportFormat::Csv
    }
}

fn envelope_format(query_format: Option<ImportFormat>, value: &serde_json::Value) -> Option<ImportFormat> {
    query_format.or_else(|| {
        value
            .get("format")
            .and_then(|format| format.as_str())
            .and_then(ImportFormat::parse)
    })
}

fn envelope_worksheet(query: &GoalsImportQuery, value: &serde_json::Value) -> Option<String> {
    query
        .worksheet
        .clone()
        .or_else(|| {
            value
                .get("worksheet")
                .or_else(|| value.get("sheet"))
                .and_then(|name| name.as_str())
                .map(str::to_string)
        })
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty())
}

/// Decide the format, the payload and the dry-run flag. Query parameters win,
/// then fields inside a JSON envelope, then the content type, then the file
/// signature and finally the first character of the document.
fn decode_body(
    headers: &HeaderMap,
    body: &[u8],
    query: &GoalsImportQuery,
) -> Result<DecodedImport, GoalsError> {
    if body.is_empty() {
        return Err(GoalsError::Validation(
            "the import body is empty".to_string(),
        ));
    }
    let content_type = headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok());
    let query_format = query.format.as_deref().and_then(ImportFormat::parse);
    let dry_run = query.dry_run.unwrap_or(true);

    // A binary workbook signature is authoritative: never try to read the
    // body as text first.
    if let Some(format) = ImportFormat::from_magic(body) {
        return Ok(DecodedImport {
            format,
            payload: body.to_vec(),
            worksheet: envelope_worksheet(query, &serde_json::Value::Null),
            dry_run,
        });
    }

    // Non-UTF-8 bytes can only be a binary document.
    let Ok(text) = std::str::from_utf8(body) else {
        return Err(GoalsError::Validation(
            "the import body must be UTF-8 text or a spreadsheet file".to_string(),
        ));
    };
    if text.trim().is_empty() {
        return Err(GoalsError::Validation(
            "the import body is empty".to_string(),
        ));
    }

    if query_format == Some(ImportFormat::Sheet) {
        return Ok(DecodedImport {
            format: ImportFormat::Sheet,
            payload: body.to_vec(),
            worksheet: envelope_worksheet(query, &serde_json::Value::Null),
            dry_run,
        });
    }
    if query_format == Some(ImportFormat::Csv) {
        // An explicit `format=csv` always means "this body is CSV", even when a
        // file picker labelled it JSON.
        return Ok(DecodedImport {
            format: ImportFormat::Csv,
            payload: body.to_vec(),
            worksheet: None,
            dry_run,
        });
    }

    if ImportFormat::from_content_type(content_type) == Some(ImportFormat::Json) {
        let value: serde_json::Value = serde_json::from_str(text)
            .map_err(|error| GoalsError::Validation(format!("invalid JSON body: {error}")))?;
        if let Some(content) = value.get("content").and_then(|content| content.as_str()) {
            let format = envelope_format(query_format, &value)
                .unwrap_or_else(|| sniff_format(content));
            let dry_run = query
                .dry_run
                .or_else(|| value.get("dry_run").and_then(|flag| flag.as_bool()))
                .unwrap_or(true);
            return Ok(DecodedImport {
                format,
                payload: content.as_bytes().to_vec(),
                worksheet: envelope_worksheet(query, &value),
                dry_run,
            });
        }
        if let Some(encoded) = value
            .get("content_base64")
            .and_then(|content| content.as_str())
        {
            let payload = base64::engine::general_purpose::STANDARD
                .decode(encoded.trim())
                .map_err(|_| {
                    GoalsError::Validation(
                        "the envelope's content_base64 is not valid base64".to_string(),
                    )
                })?;
            let format = envelope_format(query_format, &value)
                .or_else(|| ImportFormat::from_magic(&payload))
                .ok_or_else(|| {
                    GoalsError::Validation(
                        "the envelope must name format=csv, json or sheet for a base64 body"
                            .to_string(),
                    )
                })?;
            let dry_run = query
                .dry_run
                .or_else(|| value.get("dry_run").and_then(|flag| flag.as_bool()))
                .unwrap_or(true);
            return Ok(DecodedImport {
                format,
                payload,
                worksheet: envelope_worksheet(query, &value),
                dry_run,
            });
        }
        let dry_run = query
            .dry_run
            .or_else(|| value.get("dry_run").and_then(|flag| flag.as_bool()))
            .unwrap_or(true);
        return Ok(DecodedImport {
            format: ImportFormat::Json,
            payload: body.to_vec(),
            worksheet: None,
            dry_run,
        });
    }

    let format = query_format
        .or_else(|| ImportFormat::from_content_type(content_type))
        .unwrap_or_else(|| sniff_format(text));
    Ok(DecodedImport {
        format,
        payload: body.to_vec(),
        worksheet: envelope_worksheet(query, &serde_json::Value::Null),
        dry_run,
    })
}

/// `POST /api/goals/import` — parse, validate, plan and (optionally) commit.
pub async fn import_goals(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    headers: HeaderMap,
    Query(query): Query<GoalsImportQuery>,
    body: Bytes,
) -> Result<Json<ImportReport>, GoalsError> {
    let decoded = decode_body(&headers, &body, &query)?;
    let format = decoded.format;
    let dry_run = decoded.dry_run;
    let document = parse_document_bytes(format, &decoded.payload, decoded.worksheet.as_deref())?;
    if document.objectives.is_empty() {
        return Err(GoalsError::Validation(
            "the document contains no objectives".to_string(),
        ));
    }

    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let actor_id = user.user_id;
    let is_admin = user.is_admin();
    let bot_id = bot_for_branch(&pool, branch_id);

    let periods: Vec<String> = document
        .objectives
        .iter()
        .filter_map(|input| normalise_period(&input.period).ok())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let owner_names: Vec<String> = document
        .objectives
        .iter()
        .filter_map(|input| input.owner.as_deref())
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .collect();

    let wrote = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        let existing = load_existing(&mut conn, org_id, branch_id, &periods)?;
        let owners = resolve_owners(&mut conn, &owner_names)?;
        let plan = plan_import(
            &document,
            &existing.objectives,
            &owners,
            actor_id,
            is_admin,
            dry_run,
        );
        if dry_run {
            return Ok::<_, GoalsError>((plan, None));
        }
        // A re-import of the same document changes nothing. Writing a batch
        // row for it would create an undo token with no targets and make the
        // idempotent path look like a commit, so the transaction is skipped.
        if plan.summary.writes == 0 {
            return Ok::<_, GoalsError>((plan, None));
        }
        let context = super::activity::ActivityContext::new(org_id, bot_id, branch_id, actor_id);
        let applied =
            conn.transaction::<super::import_apply::AppliedBatch, GoalsError, _>(|conn| {
                apply_plan(conn, &plan, context)
            })?;
        Ok((plan, Some(applied)))
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))??;

    let (plan, applied) = wrote;
    let batch_id = applied.as_ref().map(|applied| applied.batch_id);
    if let Some(batch_id) = batch_id {
        info!("Imported goals batch {batch_id} ({format:?})");
    }
    Ok(Json(plan.report(batch_id, format)))
}

/// `POST /api/goals/import/undo` — delete exactly the objectives a batch
/// created. Key results and check-ins cascade; later edits are untouched.
pub async fn undo_import(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Json(request): Json<UndoImportRequest>,
) -> Result<Json<UndoReport>, GoalsError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let caller_id = user.user_id;
    let is_admin = user.is_admin();

    let report = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        conn.transaction::<UndoReport, GoalsError, _>(|conn| {
            undo_batch(
                conn,
                org_id,
                branch_id,
                request.undo_token,
                caller_id,
                is_admin,
            )
        })
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))??;

    info!("Undid goals batch {}", report.batch_id);
    Ok(Json(report))
}
