//! Import a SharePoint list into a General Bots CSV (#3144).
//!
//! Provider → GB. The job reads the list page by page, projects the selected
//! columns onto a CSV header (the internal name), and writes one object into the
//! destination bucket. Each item is recorded in the idempotency ledger by its
//! provider id, so re-running the job only brings rows that were not imported
//! before — a rename in SharePoint must not create a second copy.
//!
//! The destination CSV follows the shared export decision: `skip` leaves an
//! existing object untouched, `overwrite` replaces it, `keep_both` writes a
//! deterministic second name. The report carries ids and row counts — never a
//! cell value.

use super::access::{self, SharepointAccess};
use super::sharepoint::{
    self,
    job::{self, ROW_PAGE_SIZE},
    types::{ColumnInfo, ColumnMapping, PageQuery},
};
use super::surface::{SurfaceCode, SurfaceError};
use super::transfer_rules::{decide_export, ConflictPolicy, ExportDecision, RemoteVersion};
use super::transfer_store::{self, Progress};
use botcore::shared::state::AppState;
use botlib::traits::DriveRepository;
use serde_json::Value;
use std::sync::Arc;
use uuid::Uuid;

/// One import job to run.
pub struct ImportRequest {
    /// Owning branch (tenant scope).
    pub branch_id: Uuid,
    /// SharePoint site id.
    pub site_id: String,
    /// List id.
    pub list_id: String,
    /// Destination GB bucket.
    pub destination_bucket: String,
    /// Destination key inside the bucket.
    pub destination_key: String,
    /// Columns to export; empty means every visible column.
    pub mappings: Vec<ColumnMapping>,
    /// What to do when the destination object exists.
    pub policy: ConflictPolicy,
    /// Validate and count without writing the object or the ledger.
    pub dry_run: bool,
    /// Job row created by the route.
    pub job_id: Uuid,
}

/// Run one import and always close the job row.
pub async fn run(state: Arc<AppState>, request: ImportRequest) {
    let mut runner = ImportRun {
        state: &state,
        request: &request,
        report: Vec::new(),
        processed: 0,
        imported: 0,
        skipped: 0,
        bytes: 0,
    };
    let outcome = runner.execute().await;
    let status = match &outcome {
        Ok(_) => "completed",
        Err(_) => "failed",
    };
    let error = match &outcome {
        Ok(_) => None,
        Err(failure) => {
            log::warn!(
                "sharepoint import job {} failed: code={} detail={:?}",
                request.job_id,
                failure.code().code(),
                failure.detail()
            );
            Some((failure.code().code(), failure.code().message()))
        }
    };
    if let Ok(mut conn) = super::db::conn(&state.conn) {
        let report = Value::Array(runner.report.clone());
        if let Err(e) =
            transfer_store::finish_job(&mut conn, request.job_id, status, error, None, &report)
        {
            log::warn!(
                "sharepoint import job {} could not be closed: {e}",
                request.job_id
            );
        }
    }
}

enum Outcome {
    Written,
    Skipped,
}

struct ImportRun<'a> {
    state: &'a AppState,
    request: &'a ImportRequest,
    report: Vec<Value>,
    processed: i64,
    imported: i64,
    skipped: i64,
    bytes: i64,
}

impl ImportRun<'_> {
    async fn execute(&mut self) -> Result<Outcome, SurfaceError> {
        let access = access::sharepoint(self.state, self.request.branch_id).await?;
        let drive = self
            .state
            .drive
            .clone()
            .ok_or_else(|| SurfaceError::new(SurfaceCode::DriveUnavailable))?;
        let columns = sharepoint::fetch_columns(
            &access.http,
            &access.token,
            &self.request.site_id,
            &self.request.list_id,
        )
        .await?;
        let exported = self.select_columns(&columns);
        if exported.is_empty() {
            return Err(SurfaceError::with_detail(
                SurfaceCode::InvalidMapping,
                "the list has no column selected for export",
            ));
        }
        let key = match self.target_key(drive.as_ref()).await? {
            Some(key) => key,
            None => {
                job::push_entry(
                    &mut self.report,
                    job::entry("", "skipped", "destination_exists"),
                );
                return Ok(Outcome::Skipped);
            }
        };
        let rows = self.collect_rows(&access, &exported).await?;
        let total = self.processed;
        self.store_total(total)?;
        if self.request.dry_run {
            for (id, _) in &rows {
                job::push_entry(&mut self.report, job::entry(id, "planned", "dry_run"));
            }
            self.write_progress();
            return Ok(Outcome::Written);
        }
        let headers = job::export_headers(&exported);
        let table_rows: Vec<Vec<String>> = rows.iter().map(|(_, cells)| cells.clone()).collect();
        let bytes = sharepoint::csv_io::render(&headers, &table_rows).map_err(|error| {
            SurfaceError::with_detail(SurfaceCode::InvalidRequest, error.code())
        })?;
        if bytes.len() > sharepoint::csv_io::MAX_CSV_BYTES {
            return Err(SurfaceError::new(SurfaceCode::TooLarge));
        }
        let old_size = drive
            .get_object_metadata(&self.request.destination_bucket, &key)
            .await
            .ok()
            .flatten()
            .map(|metadata| metadata.size)
            .unwrap_or(0);
        let reservation = crate::storage_ledger::reserve_write_for_branch(
            &self.state.conn,
            self.request.branch_id,
            &self.request.destination_bucket,
            &key,
            bytes.len() as u64,
            old_size,
        )
        .map_err(|error| {
            let code = match error {
                crate::storage_ledger::StorageQuotaError::Exceeded { .. } => {
                    SurfaceCode::StorageQuotaExceeded
                }
                _ => SurfaceCode::DriveUnavailable,
            };
            SurfaceError::with_detail(code, error.to_string())
        })?;
        if let Err(error) = drive
            .put_object(
                &self.request.destination_bucket,
                &key,
                bytes.clone(),
                Some("text/csv; charset=utf-8"),
            )
            .await
        {
            crate::storage_ledger::abort_write_best_effort(&self.state.conn, &reservation);
            return Err(SurfaceError::with_detail(
                SurfaceCode::DriveUnavailable,
                error,
            ));
        }
        crate::storage_ledger::commit_write_best_effort(&self.state.conn, &reservation);
        self.bytes = bytes.len() as i64;
        self.record_rows(&rows, &key);
        Ok(Outcome::Written)
    }

    /// Columns the CSV carries: the mapped ones when the caller sent a mapping,
    /// otherwise every visible column.
    fn select_columns(&self, columns: &[ColumnInfo]) -> Vec<ColumnInfo> {
        if self.request.mappings.is_empty() {
            return job::export_columns(columns);
        }
        columns
            .iter()
            .filter(|column| {
                !column.hidden
                    && self
                        .request
                        .mappings
                        .iter()
                        .any(|mapping| mapping.target.eq_ignore_ascii_case(&column.internal_name))
            })
            .cloned()
            .collect()
    }

    /// Apply the shared export decision to an existing destination object.
    async fn target_key(
        &self,
        drive: &dyn DriveRepository,
    ) -> Result<Option<String>, SurfaceError> {
        let key = self.request.destination_key.clone();
        let name = key.rsplit('/').next().unwrap_or(&key).to_string();
        let exists = drive
            .object_exists(&self.request.destination_bucket, &key)
            .await
            .map_err(|e| SurfaceError::with_detail(SurfaceCode::DriveUnavailable, e.to_string()))?;
        if !exists {
            return Ok(Some(key));
        }
        let existing = RemoteVersion {
            remote_id: key.clone(),
            name: name.clone(),
            version: None,
        };
        match decide_export(self.request.policy, Some(&existing), None, &name) {
            ExportDecision::Skip { .. } => Ok(None),
            ExportDecision::Update { .. } => Ok(Some(key)),
            ExportDecision::Create { name: kept } => {
                let parent = match key.rsplit_once('/') {
                    Some((parent, _)) => format!("{parent}/"),
                    None => String::new(),
                };
                Ok(Some(format!("{parent}{kept}")))
            }
            // A versionless local object cannot produce a version conflict, but
            // the arm keeps the contract total.
            ExportDecision::Conflict { .. } => Err(SurfaceError::new(SurfaceCode::Conflict)),
        }
    }

    /// Walk the list up to the row cap, skipping rows already imported.
    async fn collect_rows(
        &mut self,
        access: &SharepointAccess,
        exported: &[ColumnInfo],
    ) -> Result<Vec<(String, Vec<String>)>, SurfaceError> {
        let tag = job::destination_tag(&self.request.site_id, &self.request.list_id);
        let mut page_token: Option<String> = None;
        let mut rows: Vec<(String, Vec<String>)> = Vec::new();
        for _ in 0..job::MAX_ROW_PAGES {
            let query = PageQuery {
                page_token: page_token.clone(),
                page_size: ROW_PAGE_SIZE,
            };
            let page = sharepoint::fetch_rows(
                &access.http,
                &access.token,
                &self.request.site_id,
                &self.request.list_id,
                &query,
            )
            .await?;
            for row in page.items {
                if !super::transfer_control::proceed(
                    self.state,
                    self.request.branch_id,
                    self.request.job_id,
                )
                .await
                {
                    return Ok(rows);
                }
                self.processed += 1;
                if rows.len() >= sharepoint::csv_io::MAX_CSV_ROWS {
                    return Err(SurfaceError::new(SurfaceCode::TooLarge));
                }
                if self.was_imported(&row.id, &tag)? {
                    self.skipped += 1;
                    job::push_entry(
                        &mut self.report,
                        job::entry(&row.id, "skipped", "duplicate"),
                    );
                    continue;
                }
                let cells = job::export_cells(exported, &row);
                rows.push((row.id, cells));
            }
            match page.next_page_token {
                Some(token) => page_token = Some(token),
                None => break,
            }
        }
        Ok(rows)
    }

    fn record_rows(&mut self, rows: &[(String, Vec<String>)], key: &str) {
        let tag = job::destination_tag(&self.request.site_id, &self.request.list_id);
        for (id, _) in rows {
            match self.record_import(id, &tag, key) {
                Ok(true) => {
                    self.imported += 1;
                    job::push_entry(&mut self.report, job::entry(id, "imported", ""));
                }
                Ok(false) => {
                    self.skipped += 1;
                    job::push_entry(&mut self.report, job::entry(id, "skipped", "duplicate"));
                }
                Err(e) => {
                    log::warn!("sharepoint import ledger write failed: {e}");
                    job::push_entry(&mut self.report, job::entry(id, "failed", "provider_error"));
                }
            }
        }
        self.write_progress();
    }

    fn was_imported(&self, id: &str, tag: &str) -> Result<bool, SurfaceError> {
        let mut conn = super::db::conn(&self.state.conn)
            .map_err(|e| SurfaceError::with_detail(SurfaceCode::ProviderError, e))?;
        transfer_store::already_imported(
            &mut conn,
            self.request.branch_id,
            sharepoint::PROVIDER,
            id,
            tag,
        )
        .map_err(|e| SurfaceError::with_detail(SurfaceCode::ProviderError, e))
    }

    fn record_import(&self, id: &str, tag: &str, key: &str) -> Result<bool, String> {
        let mut conn = super::db::conn(&self.state.conn)?;
        transfer_store::record_import(
            &mut conn,
            self.request.branch_id,
            sharepoint::PROVIDER,
            id,
            tag,
            key,
            0,
        )
    }

    fn store_total(&self, total: i64) -> Result<(), SurfaceError> {
        let mut conn = super::db::conn(&self.state.conn)
            .map_err(|e| SurfaceError::with_detail(SurfaceCode::ProviderError, e))?;
        transfer_store::set_total(&mut conn, self.request.job_id, total)
            .map_err(|e| SurfaceError::with_detail(SurfaceCode::ProviderError, e))
    }

    fn write_progress(&self) {
        let Ok(mut conn) = super::db::conn(&self.state.conn) else {
            return;
        };
        let report = Value::Array(self.report.clone());
        let progress = Progress {
            processed: self.processed,
            imported: self.imported,
            skipped: self.skipped,
            failed: 0,
            bytes: self.bytes,
            report: &report,
        };
        if let Err(e) = transfer_store::update_progress(&mut conn, self.request.job_id, progress) {
            log::warn!("sharepoint import progress write failed: {e}");
        }
    }
}
