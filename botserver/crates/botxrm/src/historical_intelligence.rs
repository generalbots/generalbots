//! #4541 — deterministic import of historical proposals and contracts.
//!
//! The caller supplies a Drive inventory rather than file bytes. This keeps the
//! importer read-only by default and lets Drive remain the source of truth for
//! immutable originals. `apply` records the same inventory in XRM, keyed by the
//! normalized Drive path so retries are idempotent.

use axum::{extract::State, http::{HeaderMap, StatusCode}, Json};
use chrono::{NaiveDate, Utc};
use diesel::{prelude::*, result::Error as DieselError, sql_types::{BigInt, Text, Uuid as SqlUuid}};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::sync::Arc;
use uuid::Uuid;

use crate::{models::{XrmAccount, XrmActivity, XrmDeal}, schema::{xrm_accounts, xrm_activities, xrm_deals, xrm_links}, CrateState};
use crate::content_meta::XrmLink;

const MAX_FILES: usize = 2_000;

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

#[derive(Debug, Clone, Copy, Deserialize, Serialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ImportMode { #[default] DryRun, Apply }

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

/// Normalize a Drive path without changing the original path stored in the
/// record. This is the idempotency key and prevents `a//b` and `a/b` dupes.
pub fn normalize_path(path: &str) -> String {
    path.split('/').filter(|part| !part.is_empty() && *part != ".")
        .map(str::trim).collect::<Vec<_>>().join("/")
}

fn path_parts(path: &str) -> Option<(String, Option<i32>, String)> {
    let parts: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
    let clients = parts.iter().position(|part| part.eq_ignore_ascii_case("clients"))?;
    let account = parts.get(clients + 1)?.trim();
    if account.is_empty() { return None; }
    let kind = parts.get(clients + 2).map(|value| value.to_ascii_lowercase())?;
    let kind = match kind.as_str() {
        "proposals" => "proposal",
        "contracts" => "contract",
        _ => return None,
    };
    let year = parts.get(clients + 3).and_then(|value| value.parse::<i32>().ok())
        .filter(|value| (1900..=2200).contains(value));
    Some((account.to_string(), year, kind.to_string()))
}

fn is_confidential(document: &HistoricalDocument) -> bool {
    document.confidentiality.as_deref().map(|value| {
        matches!(value.trim().to_ascii_lowercase().as_str(), "restricted" | "confidential" | "private" | "personal")
    }).unwrap_or(false)
}

fn path_key(branch_id: Uuid, path: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(branch_id.as_bytes());
    hasher.update(path.as_bytes());
    format!("historical:{:x}", hasher.finalize())
}

fn deterministic_uuid(value: &str) -> Uuid {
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
    let mut report = HistoricalImportReport { mode: request.mode, ..Default::default() };
    report.scanned = request.files.len();
    let mut seen = HashSet::new();
    for document in request.files.iter().take(MAX_FILES) {
        let path = normalize_path(&document.path);
        if path.is_empty() { report.unmatched.push(document.path.clone()); continue; }
        if !seen.insert(path.clone()) { report.duplicates.push(path); continue; }
        let Some((path_account, path_year, kind)) = path_parts(&path) else {
            report.unmatched.push(path); continue;
        };
        let account = document.client.clone().filter(|value| !value.trim().is_empty()).unwrap_or(path_account);
        let confidential = is_confidential(document);
        if confidential { report.sensitive.push(path.clone()); }
        let _ = (branch_id, account, path_year, kind, confidential);
        report.planned += 1;
    }
    if request.files.len() > MAX_FILES { report.errors.push(format!("file inventory exceeds {MAX_FILES} items")); }
    report
}

fn make_plans(branch_id: Uuid, request: &HistoricalImportRequest) -> Vec<Plan> {
    let mut seen = HashSet::new();
    request.files.iter().take(MAX_FILES).filter_map(|document| {
        let path = normalize_path(&document.path);
        let (path_account, path_year, kind) = path_parts(&path)?;
        if path.is_empty() || !seen.insert(path.clone()) { return None; }
        let account = document.client.clone().filter(|value| !value.trim().is_empty()).unwrap_or(path_account);
        Some(Plan { key: path_key(branch_id, &path), path, account, year: document.year.or(path_year), kind,
            confidential: is_confidential(document), document: document.clone() })
    }).collect()
}

fn db_error(error: impl std::fmt::Display) -> (StatusCode, String) { (StatusCode::INTERNAL_SERVER_ERROR, format!("historical import: {error}")) }

#[derive(QueryableByName)]
struct ExistingRow { #[diesel(sql_type = SqlUuid)] id: Uuid }

fn existing_deal(conn: &mut PgConnection, branch_id: Uuid, key: &str) -> Result<Option<Uuid>, DieselError> {
    diesel::sql_query("SELECT id FROM xrm_deals WHERE branch_id = $1 AND custom_fields ->> 'historical_import_key' = $2 LIMIT 1")
        .bind::<SqlUuid, _>(branch_id).bind::<Text, _>(key).get_result::<ExistingRow>(conn)
        .optional()
        .map(|row| row.map(|value| value.id))
}

fn account_for(conn: &mut PgConnection, state: &CrateState, branch_id: Uuid, name: &str) -> Result<Uuid, DieselError> {
    if let Some(id) = xrm_accounts::table.filter(xrm_accounts::branch_id.eq(branch_id))
        .filter(xrm_accounts::name.ilike(name)).select(xrm_accounts::id).first::<Uuid>(conn).optional()? { return Ok(id); }
    let id = deterministic_uuid(&format!("historical-account:{branch_id}:{}", name.to_ascii_lowercase()));
    let now = Utc::now();
    let account = XrmAccount { id, org_id: state.org_for_branch(branch_id), bot_id: state.bot_for_branch(branch_id), name: name.to_string(),
        website: None, industry: None, employees_count: None, annual_revenue: None, phone: None, email: None,
        address_line1: None, address_line2: None, city: None, state: None, postal_code: None, country: None,
        description: Some("Imported from historical proposal/contract inventory".to_string()), tags: Some(vec![]),
        custom_fields: Some(json!({"historical_import": true})), owner_id: None, created_at: now, updated_at: now,
        branch_id, category_slug: None };
    diesel::insert_into(xrm_accounts::table).values(&account).on_conflict_do_nothing().execute(conn)?;
    Ok(id)
}

fn apply_plan(conn: &mut PgConnection, state: &CrateState, branch_id: Uuid, plan: &Plan, bucket: &str) -> Result<ImportedRecord, String> {
    if let Some(id) = existing_deal(conn, branch_id, &plan.key).map_err(|e| e.to_string())? {
        return Ok(ImportedRecord { path: plan.path.clone(), account_id: Uuid::nil(), deal_id: id, attachment_id: Uuid::nil(), confidential: plan.confidential });
    }
    let account_id = account_for(conn, state, branch_id, &plan.account).map_err(|e| e.to_string())?;
    let deal_id = deterministic_uuid(&format!("historical-deal:{branch_id}:{}", plan.key));
    let attachment_id = deterministic_uuid(&format!("historical-attachment:{branch_id}:{}", plan.key));
    let now = Utc::now();
    let status = plan.document.status.as_deref().unwrap_or("open").to_ascii_lowercase();
    let (stage, won) = match status.as_str() { "won" => ("won", Some(true)), "lost" => ("lost", Some(false)), _ => ("proposal", None) };
    let metadata = json!({"historical_import_key": plan.key, "original_path": plan.document.path, "year": plan.year,
        "document_kind": plan.kind, "services": plan.document.services, "segment": plan.document.segment,
        "version": plan.document.version, "confidential": plan.confidential, "summary": plan.document.summary});
    let deal = XrmDeal { id: deal_id, org_id: state.org_for_branch(branch_id), bot_id: state.bot_for_branch(branch_id), contact_id: None,
        account_id: Some(account_id), am_id: None, owner_id: None, lead_id: None,
        title: Some(format!("{} — {} {}", plan.account, plan.kind, plan.year.map(|v| v.to_string()).unwrap_or_else(|| "unknown year".to_string()))),
        name: None, description: plan.document.summary.clone(), value: plan.document.amount, currency: plan.document.currency.clone(),
        stage_id: None, stage: Some(stage.to_string()), probability: Some(if won == Some(true) { 100 } else { 0 }), won,
        source: Some("historical_import".to_string()), segment_id: None, expected_close_date: None,
        actual_close_date: plan.document.date, period: plan.year, deal_date: plan.document.date, closed_at: None,
        created_at: Some(now), updated_at: Some(now), notes: None, tags: Some(vec![Some("historical".to_string()), Some(plan.kind.clone())]),
        custom_fields: Some(metadata), department_id: None, lost_reason: plan.document.lost_reason.clone(), branch_id, category_slug: None };
    diesel::insert_into(xrm_deals::table).values(&deal).execute(conn).map_err(|e| e.to_string())?;
    diesel::sql_query("INSERT INTO xrm_attachments (id, opportunity_id, branch_id, name, bucket, object_key, mime, size, uploaded_by) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)")
        .bind::<SqlUuid, _>(attachment_id).bind::<SqlUuid, _>(deal_id).bind::<SqlUuid, _>(branch_id)
        .bind::<Text, _>(plan.path.rsplit('/').next().unwrap_or(&plan.path)).bind::<Text, _>(bucket)
        .bind::<Text, _>(&plan.path).bind::<Text, _>(plan.document.mime.clone().unwrap_or_else(|| "application/octet-stream".to_string()))
        .bind::<BigInt, _>(plan.document.size.unwrap_or(0).max(0)).bind::<Text, _>(plan.document.author.clone().unwrap_or_default())
        .execute(conn).map_err(|e| e.to_string())?;
    let link = XrmLink { id: deterministic_uuid(&format!("historical-link:{branch_id}:{}", plan.key)), org_id: branch_id,
        branch_id, from_type: "deal".to_string(), from_id: deal_id, to_type: "attachment".to_string(), to_id: attachment_id,
        relation: "historical_source".to_string(), created_at: now };
    diesel::insert_into(xrm_links::table).values(&link).on_conflict_do_nothing().execute(conn).map_err(|e| e.to_string())?;
    let activity = XrmActivity { id: deterministic_uuid(&format!("historical-activity:{branch_id}:{}", plan.key)), org_id: state.org_for_branch(branch_id),
        bot_id: state.bot_for_branch(branch_id), contact_id: None, lead_id: None, opportunity_id: Some(deal_id), account_id: Some(account_id),
        activity_type: "historical_import".to_string(), subject: Some(format!("Imported {}", plan.kind)), description: plan.document.summary.clone(),
        due_date: None, completed_at: Some(now), outcome: Some("imported".to_string()), owner_id: None, created_at: now, branch_id };
    diesel::insert_into(xrm_activities::table).values(&activity).execute(conn).map_err(|e| e.to_string())?;
    Ok(ImportedRecord { path: plan.path.clone(), account_id, deal_id, attachment_id, confidential: plan.confidential })
}

pub async fn import_historical(
    State(state): State<Arc<CrateState>>, headers: HeaderMap, Json(request): Json<HistoricalImportRequest>,
) -> Result<Json<HistoricalImportReport>, (StatusCode, String)> {
    if request.files.len() > MAX_FILES { return Err((StatusCode::PAYLOAD_TOO_LARGE, format!("at most {MAX_FILES} files per import"))); }
    let mut conn = state.db_pool.get().map_err(db_error)?;
    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn).unwrap_or_else(|| state.get_bot_context());
    let mut report = plan(branch_id, &request);
    if matches!(request.mode, ImportMode::DryRun) { return Ok(Json(report)); }
    let plans = make_plans(branch_id, &request);
    let bucket = request.archive_bucket.as_deref().unwrap_or("gbarchive").trim();
    if bucket.is_empty() || bucket.len() > 120 { return Err((StatusCode::BAD_REQUEST, "archive_bucket must be 1..120 characters".to_string())); }
    conn.transaction::<_, DieselError, _>(|conn| {
        for item in plans {
            match existing_deal(conn, branch_id, &item.key)? {
                Some(_) => report.already_imported += 1,
                None => match apply_plan(conn, &state, branch_id, &item, bucket) {
                    Ok(record) => { report.applied += 1; report.records.push(record); }
                    Err(error) => report.errors.push(format!("{}: {error}", item.path)),
                },
            }
        }
        Ok(())
    }).map_err(db_error)?;
    Ok(Json(report))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_paths_for_idempotency() { assert_eq!(normalize_path("/Clients//Acme/Proposals/2019/a.pdf"), "Clients/Acme/Proposals/2019/a.pdf"); }

    #[test]
    fn dry_run_reports_unmatched_duplicates_and_sensitive_files() {
        let request = HistoricalImportRequest { mode: ImportMode::DryRun, archive_bucket: None, files: vec![
            HistoricalDocument { path: "Clients/Acme/Proposals/2019/a.pdf".into(), confidentiality: Some("confidential".into()), mime: None, size: None, author: None, date: None, version: None, summary: None, client: None, year: None, kind: None, amount: None, currency: None, services: None, segment: None, status: None, lost_reason: None },
            HistoricalDocument { path: "Clients/Acme/Proposals/2019/a.pdf".into(), confidentiality: None, mime: None, size: None, author: None, date: None, version: None, summary: None, client: None, year: None, kind: None, amount: None, currency: None, services: None, segment: None, status: None, lost_reason: None },
            HistoricalDocument { path: "Corporate/Legal/a.pdf".into(), confidentiality: None, mime: None, size: None, author: None, date: None, version: None, summary: None, client: None, year: None, kind: None, amount: None, currency: None, services: None, segment: None, status: None, lost_reason: None },
        ]};
        let report = plan(Uuid::nil(), &request);
        assert_eq!(report.planned, 1);
        assert_eq!(report.duplicates, vec!["Clients/Acme/Proposals/2019/a.pdf"]);
        assert_eq!(report.unmatched, vec!["Corporate/Legal/a.pdf"]);
        assert_eq!(report.sensitive, vec!["Clients/Acme/Proposals/2019/a.pdf"]);
    }

    #[test]
    fn path_metadata_infers_contract_year_and_account() {
        assert_eq!(path_parts("Clients/Acme/Contracts/2022/master.pdf"), Some(("Acme".into(), Some(2022), "contract".into())));
    }
}
