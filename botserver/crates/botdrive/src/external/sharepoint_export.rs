//! Export a General Bots CSV into SharePoint list items (#3144).
//!
//! GB → provider. Every CSV row is mapped onto the list's internal names,
//! validated against the live column types, then created or updated through
//! Graph. Idempotency is a ledger keyed by the row **fingerprint** (the key
//! columns), so re-running the same file updates the same items instead of
//! appending duplicates.
//!
//! Conflict policy is the shared one: `skip` leaves an existing row untouched,
//! `overwrite` patches it — guarded by `If-Match` on the version the ledger
//! remembers — and `keep_both` creates a second row. A row whose version moved
//! since the ledger was written is reported as a conflict instead of being
//! silently replaced. `dry_run` performs all checks and writes nothing.

use super::access::{self, SharepointAccess};
use super::sharepoint::{
    self, job,
    types::{ColumnInfo, ColumnMapping, MappingError},
};
use super::surface::{SurfaceCode, SurfaceError};
use super::transfer_rules::{decide_export, ConflictPolicy, ExportDecision, RemoteVersion};
use super::transfer_store::{self, Progress, RowImport};
use botcore::shared::state::AppState;
use serde_json::{json, Value};
use std::sync::Arc;
use uuid::Uuid;

/// One export job to run.
pub struct ExportRequest {
    /// Owning branch (tenant scope).
    pub branch_id: Uuid,
    /// Source GB bucket.
    pub bucket: String,
    /// Source key (the CSV).
    pub key: String,
    /// SharePoint site id.
    pub site_id: String,
    /// List id.
    pub list_id: String,
    /// Caller mapping; empty means "match the CSV headers to columns".
    pub mappings: Vec<ColumnMapping>,
    /// What to do when the row already exists.
    pub policy: ConflictPolicy,
    /// Version the caller expects, for a deliberate overwrite.
    pub expected_version: Option<String>,
    /// Validate only; write no row and no ledger entry.
    pub dry_run: bool,
    /// Job row created by the route.
    pub job_id: Uuid,
}

/// Run one export and always close the job row.
pub async fn run(state: Arc<AppState>, request: ExportRequest) {
    let mut runner = ExportRun {
        state: &state,
        request: &request,
        report: Vec::new(),
        processed: 0,
        imported: 0,
        skipped: 0,
        failed: 0,
        conflicts: 0,
        conflict: None,
    };
    let outcome = runner.execute().await;
    let status = match &outcome {
        Err(_) => "failed",
        Ok(()) if runner.conflicts > 0 => "conflict",
        Ok(()) if runner.failed > 0 => "partial",
        Ok(()) => "completed",
    };
    let error = match &outcome {
        Ok(()) => None,
        Err(failure) => {
            log::warn!(
                "sharepoint export job {} failed: code={} detail={:?}",
                request.job_id,
                failure.code().code(),
                failure.detail()
            );
            Some((failure.code().code(), failure.code().message()))
        }
    };
    if let Ok(mut conn) = super::db::conn(&state.conn) {
        let report = Value::Array(runner.report.clone());
        if let Err(e) = transfer_store::finish_job(
            &mut conn,
            request.job_id,
            status,
            error,
            runner.conflict.as_ref(),
            &report,
        ) {
            log::warn!(
                "sharepoint export job {} could not be closed: {e}",
                request.job_id
            );
        }
    }
}

struct ExportRun<'a> {
    state: &'a AppState,
    request: &'a ExportRequest,
    report: Vec<Value>,
    processed: i64,
    imported: i64,
    skipped: i64,
    failed: i64,
    conflicts: i64,
    conflict: Option<Value>,
}

/// One CSV row plus everything needed to map it onto the list.
struct RowInput<'a> {
    columns: &'a [ColumnInfo],
    mappings: &'a [ColumnMapping],
    headers: &'a [String],
    index: usize,
    row: &'a [String],
}

impl ExportRun<'_> {
    async fn execute(&mut self) -> Result<(), SurfaceError> {
        let access = access::sharepoint(self.state, self.request.branch_id).await?;
        if !access.connection.can_write() {
            return Err(SurfaceError::new(SurfaceCode::MissingWriteScope));
        }
        let drive = self
            .state
            .drive
            .clone()
            .ok_or_else(|| SurfaceError::new(SurfaceCode::DriveUnavailable))?;
        let bytes = drive
            .get_object(&self.request.bucket, &self.request.key)
            .await
            .map_err(|e| SurfaceError::with_detail(SurfaceCode::NotFound, e.to_string()))?;
        if bytes.len() > sharepoint::csv_io::MAX_CSV_BYTES {
            return Err(SurfaceError::new(SurfaceCode::TooLarge));
        }
        let table = sharepoint::csv_io::parse(&bytes).map_err(|error| {
            SurfaceError::with_detail(SurfaceCode::InvalidRequest, error.code())
        })?;
        let columns = sharepoint::fetch_columns(
            &access.http,
            &access.token,
            &self.request.site_id,
            &self.request.list_id,
        )
        .await?;
        let mappings = job::resolve_mappings(&columns, &self.request.mappings, &table.headers)
            .map_err(mapping_failure)?;
        self.store_total(table.len() as i64)?;
        for (index, row) in table.rows.iter().enumerate() {
            if !super::transfer_control::proceed(
                self.state,
                self.request.branch_id,
                self.request.job_id,
            )
            .await
            {
                return Ok(());
            }
            self.export_one(
                &access,
                RowInput {
                    columns: &columns,
                    mappings: &mappings,
                    headers: &table.headers,
                    index,
                    row,
                },
            )
            .await;
        }
        self.write_progress();
        Ok(())
    }

    async fn export_one(&mut self, access: &SharepointAccess, input: RowInput<'_>) {
        let RowInput {
            columns,
            mappings,
            headers,
            index,
            row,
        } = input;
        self.processed += 1;
        let fields = match sharepoint::build_fields(columns, mappings, headers, row) {
            Ok(fields) => fields,
            Err(errors) => {
                self.failed += 1;
                let detail = describe(&errors);
                job::push_entry(
                    &mut self.report,
                    job::entry(&format!("row:{index}"), "failed", &detail),
                );
                return;
            }
        };
        let fingerprint = sharepoint::row_fingerprint(mappings, headers, row);
        let existing = self.existing(&fingerprint);
        let existing_version = existing.as_ref().map(|row| RemoteVersion {
            remote_id: row.remote_id.clone(),
            name: fingerprint.clone(),
            version: row.remote_version.clone(),
        });
        let decision = decide_export(
            self.request.policy,
            existing_version.as_ref(),
            self.request.expected_version.as_deref(),
            &fingerprint,
        );
        if self.request.dry_run {
            job::push_entry(
                &mut self.report,
                job::entry(
                    &format!("row:{index}"),
                    "planned",
                    decision_label(&decision),
                ),
            );
            return;
        }
        match decision {
            ExportDecision::Create { .. } => self.create(access, &fields, &fingerprint).await,
            ExportDecision::Update {
                remote_id,
                remote_version,
                ..
            } => {
                self.update(
                    access,
                    &remote_id,
                    fields,
                    &fingerprint,
                    remote_version.as_deref(),
                )
                .await
            }
            ExportDecision::Skip { remote_id, .. } => {
                self.skipped += 1;
                job::push_entry(
                    &mut self.report,
                    job::entry(&remote_id, "skipped", "duplicate"),
                );
            }
            ExportDecision::Conflict {
                remote_id,
                expected_version,
                remote_version,
            } => {
                self.conflicts += 1;
                if self.conflict.is_none() {
                    self.conflict = Some(json!({
                        "remote_id": remote_id,
                        "expected_version": expected_version,
                        "remote_version": remote_version,
                    }));
                }
                job::push_entry(
                    &mut self.report,
                    job::entry(&remote_id, "conflict", "version_conflict"),
                );
            }
        }
    }

    async fn create(
        &mut self,
        access: &SharepointAccess,
        fields: &serde_json::Map<String, Value>,
        fingerprint: &str,
    ) {
        match sharepoint::create_row(
            &access.http,
            &access.token,
            &self.request.site_id,
            &self.request.list_id,
            fields,
        )
        .await
        {
            Ok((id, version)) => {
                self.imported += 1;
                if let Err(e) = self.record(fingerprint, &id, version.as_deref()) {
                    log::warn!("sharepoint export ledger write failed: {e}");
                }
                job::push_entry(&mut self.report, job::entry(&id, "imported", "created"));
            }
            Err(error) => {
                self.failed += 1;
                job::push_entry(
                    &mut self.report,
                    job::entry(fingerprint, "failed", error.code().code()),
                );
            }
        }
    }

    async fn update(
        &mut self,
        access: &SharepointAccess,
        remote_id: &str,
        fields: serde_json::Map<String, Value>,
        fingerprint: &str,
        version: Option<&str>,
    ) {
        match sharepoint::update_row_fields(
            &access.http,
            &access.token,
            &self.request.site_id,
            &self.request.list_id,
            remote_id,
            &fields,
            version,
        )
        .await
        {
            Ok(new_version) => {
                self.imported += 1;
                if let Err(e) = self.record(
                    fingerprint,
                    remote_id,
                    new_version.or(version.map(String::from)).as_deref(),
                ) {
                    log::warn!("sharepoint export ledger update failed: {e}");
                }
                job::push_entry(
                    &mut self.report,
                    job::entry(remote_id, "imported", "updated"),
                );
            }
            Err(error) if error.code() == SurfaceCode::Conflict => {
                self.conflicts += 1;
                if self.conflict.is_none() {
                    self.conflict = Some(json!({
                        "remote_id": remote_id,
                        "expected_version": version,
                        "remote_version": null,
                    }));
                }
                job::push_entry(
                    &mut self.report,
                    job::entry(remote_id, "conflict", "version_conflict"),
                );
            }
            Err(error) => {
                self.failed += 1;
                job::push_entry(
                    &mut self.report,
                    job::entry(remote_id, "failed", error.code().code()),
                );
            }
        }
    }

    fn existing(&self, fingerprint: &str) -> Option<RowImport> {
        let tag = job::destination_tag(&self.request.site_id, &self.request.list_id);
        let mut conn = match super::db::conn(&self.state.conn) {
            Ok(conn) => conn,
            Err(e) => {
                log::warn!("sharepoint export ledger lookup failed: {e}");
                return None;
            }
        };
        match transfer_store::get_row_import(
            &mut conn,
            self.request.branch_id,
            sharepoint::PROVIDER,
            fingerprint,
            &tag,
        ) {
            Ok(row) => row,
            Err(e) => {
                log::warn!("sharepoint export ledger lookup failed: {e}");
                None
            }
        }
    }

    fn record(
        &self,
        fingerprint: &str,
        remote_id: &str,
        version: Option<&str>,
    ) -> Result<(), String> {
        let tag = job::destination_tag(&self.request.site_id, &self.request.list_id);
        let mut conn = super::db::conn(&self.state.conn)?;
        if transfer_store::record_row_import(
            &mut conn,
            self.request.branch_id,
            sharepoint::PROVIDER,
            fingerprint,
            &tag,
            remote_id,
            version,
        )? {
            return Ok(());
        }
        transfer_store::update_row_import(
            &mut conn,
            self.request.branch_id,
            sharepoint::PROVIDER,
            fingerprint,
            &tag,
            remote_id,
            version,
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
            failed: self.failed,
            bytes: 0,
            report: &report,
        };
        if let Err(e) = transfer_store::update_progress(&mut conn, self.request.job_id, progress) {
            log::warn!("sharepoint export progress write failed: {e}");
        }
    }
}

/// Turn a mapping failure into a typed `422 invalid_mapping` failure whose
/// detail (for the log) names fields and codes, never values.
fn mapping_failure(errors: Vec<MappingError>) -> SurfaceError {
    SurfaceError::with_detail(SurfaceCode::InvalidMapping, describe(&errors))
}

fn describe(errors: &[MappingError]) -> String {
    errors
        .iter()
        .map(|error| format!("{}:{}", error.field, error.reason.code()))
        .take(20)
        .collect::<Vec<String>>()
        .join(",")
}

fn decision_label(decision: &ExportDecision) -> &'static str {
    match decision {
        ExportDecision::Create { .. } => "would_create",
        ExportDecision::Update { .. } => "would_update",
        ExportDecision::Skip { .. } => "would_skip",
        ExportDecision::Conflict { .. } => "conflict",
    }
}
