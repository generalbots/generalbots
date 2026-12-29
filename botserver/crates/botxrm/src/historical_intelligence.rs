//! #4541 — deterministic import of historical proposals and contracts.
//!
//! The caller supplies a Drive inventory rather than file bytes. This keeps the
//! importer read-only by default and lets Drive remain the source of truth for
//! immutable originals. `apply` records the same inventory in XRM, keyed by the
//! normalized Drive path and the caller's branch so retries are idempotent and
//! tenants never share imported records.

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    Json,
};
use chrono::{NaiveDate, Utc};
use diesel::{prelude::*, result::Error as DieselError};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::sync::Arc;
use uuid::Uuid;

use crate::CrateState;

mod apply;
mod builders;
mod search;
pub use search::search_historical;
#[cfg(test)]
mod tests;

use apply::{apply_plan, db_error};
use builders::build_plans;

const MAX_FILES: usize = 2_000;
const MAX_ARCHIVE_BUCKET_CHARS: usize = 120;
const DEFAULT_ARCHIVE_BUCKET: &str = "gbarchive";
const IMPORT_SOURCE: &str = "historical_import";

/// Deterministic inventory used by fixtures and offline tests.
pub const SAMPLE_HISTORICAL_INVENTORY: &str =
    include_str!("../fixtures/historical_intelligence_sample.json");

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct HistoricalDocument {
    pub path: String,
    pub mime: Option<String>,
    pub size: Option<i64>,
    pub author: Option<String>,
    pub date: Option<NaiveDate>,
    pub version: Option<String>,
    pub confidentiality: Option<String>,
    pub summary: Option<String>,
    pub client: Option<String>,
    pub year: Option<i32>,
    pub kind: Option<String>,
    pub amount: Option<f64>,
    pub currency: Option<String>,
    pub services: Option<String>,
    pub segment: Option<String>,
    pub status: Option<String>,
    pub lost_reason: Option<String>,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ImportMode {
    #[default]
    DryRun,
    Apply,
}

#[derive(Debug, Deserialize)]
pub struct HistoricalImportRequest {
    #[serde(default)]
    pub mode: ImportMode,
    pub files: Vec<HistoricalDocument>,
    pub archive_bucket: Option<String>,
}

#[derive(Debug, Default, Serialize)]
pub struct HistoricalImportReport {
    pub mode: ImportMode,
    pub scanned: usize,
    pub planned: usize,
    pub applied: usize,
    pub already_imported: usize,
    pub unmatched: Vec<String>,
    pub duplicates: Vec<String>,
    pub sensitive: Vec<String>,
    pub errors: Vec<String>,
    pub records: Vec<ImportedRecord>,
    pub proposals: Vec<ProposedRecord>,
}

#[derive(Debug, Serialize)]
pub struct ProposedRecord {
    pub path: String,
    pub account: String,
    pub deal: String,
    pub needs_review: bool,
}

#[derive(Debug, Serialize)]
pub struct ImportedRecord {
    pub path: String,
    pub account_id: Uuid,
    pub deal_id: Uuid,
    pub attachment_id: Uuid,
    pub confidential: bool,
}

#[derive(Debug, Clone)]
struct Plan {
    document: HistoricalDocument,
    path: String,
    account: String,
    year: Option<i32>,
    kind: String,
    key: String,
    confidential: bool,
}

#[derive(Debug, Clone, Copy)]
struct ScopeContext {
    branch_id: Uuid,
    tenant_org_id: Uuid,
    bot_id: Uuid,
}

enum ApplyOutcome {
    Applied(ImportedRecord),
    AlreadyImported,
}

/// Normalize a Drive path without changing the original path stored in the
/// record. This is the idempotency key and prevents `a//b` and `a/b` dupes.
pub fn normalize_path(path: &str) -> String {
    path.split('/')
        .map(str::trim)
        .filter(|part| !part.is_empty() && *part != ".")
        .collect::<Vec<_>>()
        .join("/")
}

fn path_is_safe(path: &str) -> bool {
    path.len() <= 1024
        && !path.contains('\\')
        && !path.contains('\0')
        && !path.split('/').any(|part| part == "..")
}

fn path_parts(path: &str) -> Option<(String, Option<i32>, String)> {
    let parts: Vec<&str> = path
        .split('/')
        .filter(|part| !part.is_empty())
        .collect();
    let clients = parts
        .iter()
        .position(|part| part.eq_ignore_ascii_case("clients"))?;
    let account = parts.get(clients + 1)?.trim();
    if account.is_empty() {
        return None;
    }
    let kind = parts
        .get(clients + 2)
        .map(|value| value.to_ascii_lowercase())?;
    let kind = match kind.as_str() {
        "proposals" => "proposal",
        "contracts" => "contract",
        _ => return None,
    };
    let year = parts
        .get(clients + 3)
        .and_then(|value| value.parse::<i32>().ok())
        .filter(|value| valid_year(*value));
    Some((account.to_string(), year, kind.to_string()))
}

fn valid_year(year: i32) -> bool {
    (1900..=2200).contains(&year)
}

pub(super) fn normalize_kind(kind: &str) -> Option<String> {
    match kind.trim().to_ascii_lowercase().as_str() {
        "proposal" | "proposals" | "quote" | "quotes" => Some("proposal".to_string()),
        "contract" | "contracts" | "agreement" | "agreements" => {
            Some("contract".to_string())
        }
        _ => None,
    }
}

pub(super) fn is_confidential(document: &HistoricalDocument) -> bool {
    document
        .confidentiality
        .as_deref()
        .map(|value| {
            matches!(
                value.trim().to_ascii_lowercase().as_str(),
                "restricted"
                    | "confidential"
                    | "private"
                    | "personal"
                    | "secret"
                    | "highly confidential"
                    | "highly_confidential"
            )
        })
        .unwrap_or(false)
}

pub(super) fn clean_text(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

pub(super) fn truncate_chars(value: &str, max_chars: usize) -> String {
    if value.chars().count() <= max_chars {
        return value.to_string();
    }
    value.chars().take(max_chars).collect()
}

fn path_key(branch_id: Uuid, path: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(branch_id.as_bytes());
    hasher.update(b"\0");
    hasher.update(path.as_bytes());
    format!("historical:{:x}", hasher.finalize())
}

pub(super) fn deterministic_uuid(value: &str) -> Uuid {
    let mut hasher = Sha256::new();
    hasher.update(value.as_bytes());
    let digest = hasher.finalize();
    let mut bytes = [0_u8; 16];
    bytes.copy_from_slice(&digest[..16]);
    bytes[6] = (bytes[6] & 0x0f) | 0x50;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    Uuid::from_bytes(bytes)
}

fn plan(branch_id: Uuid, request: &HistoricalImportRequest) -> HistoricalImportReport {
    build_plans(branch_id, request).0
}

/// Parse the deterministic sample fixture shipped with the crate.
pub fn sample_request() -> Result<HistoricalImportRequest, serde_json::Error> {
    serde_json::from_str(SAMPLE_HISTORICAL_INVENTORY)
}

fn archived_bucket(raw: Option<&str>) -> Result<&str, (StatusCode, String)> {
    match raw {
        Some(value) => {
            let bucket = value.trim();
            if valid_bucket(bucket) {
                Ok(bucket)
            } else {
                Err(bucket_error())
            }
        }
        None => Ok(DEFAULT_ARCHIVE_BUCKET),
    }
}

fn valid_bucket(bucket: &str) -> bool {
    !bucket.is_empty()
        && bucket.chars().count() <= MAX_ARCHIVE_BUCKET_CHARS
        && bucket
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-'))
}

fn resolve_branch(
    state: &CrateState,
    headers: &HeaderMap,
    conn: &mut PgConnection,
) -> Result<Uuid, (StatusCode, String)> {
    let branch_id = match crate::scope::branch_from_jwt(headers, conn) {
        Some(id) if !id.is_nil() => id,
        Some(_) => {
            return Err((
                StatusCode::FORBIDDEN,
                "branch scope is not authorized".to_string(),
            ))
        }
        None => state.get_bot_context(),
    };
    if branch_id.is_nil() {
        return Err((
            StatusCode::CONFLICT,
            "branch scope is required".to_string(),
        ));
    }
    Ok(branch_id)
}

pub async fn import_historical(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Json(request): Json<HistoricalImportRequest>,
) -> Result<Json<HistoricalImportReport>, (StatusCode, String)> {
    if request.files.len() > MAX_FILES {
        return Err((
            StatusCode::PAYLOAD_TOO_LARGE,
            format!("at most {MAX_FILES} files per import"),
        ));
    }
    let mut conn = state.db_pool.get().map_err(db_error)?;
    let branch_id = resolve_branch(&state, &headers, &mut conn)?;
    let (mut report, plans) = build_plans(branch_id, &request);
    if matches!(request.mode, ImportMode::DryRun) {
        return Ok(Json(report));
    }
    let bucket = archived_bucket(request.archive_bucket.as_deref())?;
    let org_id = state.org_for_branch(branch_id);
    let bot_id = state.bot_for_branch(branch_id);
    if org_id.is_nil() || bot_id.is_nil() {
        return Err((
            StatusCode::CONFLICT,
            "branch has no tenant context".to_string(),
        ));
    }
    let ctx = ScopeContext {
        branch_id,
        tenant_org_id: org_id,
        bot_id,
    };
    let now = Utc::now();
    conn.transaction::<(), DieselError, _>(|conn| {
        for item in &plans {
            match apply_plan(conn, ctx, item, bucket, now)? {
                ApplyOutcome::Applied(record) => {
                    report.applied += 1;
                    report.records.push(record);
                }
                ApplyOutcome::AlreadyImported => {
                    report.already_imported += 1;
                }
            }
        }
        Ok(())
    })
    .map_err(db_error)?;
    Ok(Json(report))
}

fn bucket_error() -> (StatusCode, String) {
    (
        StatusCode::BAD_REQUEST,
        format!(
            "archive_bucket must be 1..{MAX_ARCHIVE_BUCKET_CHARS} characters of letters, digits, '.', '_' or '-'"
        ),
    )
}
