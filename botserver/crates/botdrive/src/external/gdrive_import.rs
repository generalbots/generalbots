//! Import a Google Drive file or folder tree into a General Bots bucket
//! (#3142).
//!
//! The job walks the selected folder with the same paged `files.list` the
//! browse endpoint uses, keeps the folder structure as the destination key
//! prefix, exports Google-native items to a concrete format and downloads
//! blobs byte for byte. Every item is recorded in the idempotency ledger, so a
//! rerun of the same folder skips what was already brought over instead of
//! duplicating it.
//!
//! Progress is written after each item, which is what the transfer poll
//! endpoint reports; the job never keeps the whole report in memory beyond a
//! bounded number of entries.

use super::access;
use super::gdrive::{
    self,
    transfer::{self, MAX_FOLDER_DEPTH, MAX_IMPORT_ITEMS, MAX_TRANSFER_BYTES},
    BrowseItem, BrowseQuery,
};
use super::surface::{SurfaceCode, SurfaceError};
use super::transfer_store::{self, Progress};
use botcore::shared::state::AppState;
use botlib::traits::DriveRepository;
use serde_json::{json, Value};
use std::sync::Arc;
use uuid::Uuid;

/// Pages one folder may take before the walk is considered stuck.
const MAX_PAGES_PER_FOLDER: u32 = 200;
/// Per-item report entries kept for the poll response.
const MAX_REPORT_ENTRIES: usize = 200;

/// One import job to run.
pub struct ImportRequest {
    /// Owning branch (tenant scope).
    pub branch_id: Uuid,
    /// Google Drive file or folder id to import.
    pub remote_id: String,
    /// Destination GB bucket.
    pub destination_bucket: String,
    /// Destination prefix inside the bucket.
    pub destination_prefix: String,
    /// Export format for Google-native items (docx/xlsx/pptx/pdf/…).
    pub format: Option<String>,
    /// Count and report without writing.
    pub dry_run: bool,
    /// Job row created by the route.
    pub job_id: Uuid,
}

/// A file queued for import, with its path relative to the selected folder.
struct ImportItem {
    item: BrowseItem,
    relative_path: String,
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
        failed: 0,
        bytes: 0,
    };
    let outcome = runner.execute().await;
    let status = match &outcome {
        Ok(()) if runner.failed > 0 => "partial",
        Ok(()) => "completed",
        Err(_) => "failed",
    };
    let error = match &outcome {
        Ok(()) => None,
        Err(failure) => {
            log::warn!(
                "gdrive import job {} failed: code={} detail={:?}",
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
                "gdrive import job {} could not be closed: {e}",
                request.job_id
            );
        }
    }
}

struct ImportRun<'a> {
    state: &'a AppState,
    request: &'a ImportRequest,
    report: Vec<Value>,
    processed: i64,
    imported: i64,
    skipped: i64,
    failed: i64,
    bytes: i64,
}

impl ImportRun<'_> {
    async fn execute(&mut self) -> Result<(), SurfaceError> {
        let access = access::gdrive(self.state, self.request.branch_id).await?;
        let drive = self
            .state
            .drive
            .clone()
            .ok_or_else(|| SurfaceError::new(SurfaceCode::DriveUnavailable))?;
        let root = gdrive::file_metadata(&access.http, &access.token, &self.request.remote_id)
            .await
            .map_err(|error| SurfaceError::from_sync(&error))?
            .ok_or_else(|| SurfaceError::new(SurfaceCode::NotFound))?;

        let mut items = Vec::new();
        if root.is_folder {
            self.collect_tree(&access, &root, &mut items).await?;
        } else {
            items.push(ImportItem {
                relative_path: root.name.clone(),
                item: root,
            });
        }
        self.store_total(items.len() as i64)?;
        if items.is_empty() {
            return Ok(());
        }
        if self.request.dry_run {
            for item in &items {
                self.processed += 1;
                self.bytes += item.item.size_bytes.max(0);
                self.push_report(&item.item.id, "planned", "dry-run");
            }
            self.write_progress();
            return Ok(());
        }
        for item in &items {
            if !super::transfer_control::proceed(
                self.state,
                self.request.branch_id,
                self.request.job_id,
            )
            .await
            {
                break;
            }
            self.import_one(&access, drive.as_ref(), item).await;
        }
        Ok(())
    }

    /// Walk the folder tree breadth-first with an explicit stack (a recursive
    /// async function would need boxing for no benefit).
    async fn collect_tree(
        &mut self,
        access: &access::GdriveAccess,
        root: &BrowseItem,
        out: &mut Vec<ImportItem>,
    ) -> Result<(), SurfaceError> {
        let mut stack: Vec<(String, String, u32)> = vec![(root.id.clone(), String::new(), 0)];
        while let Some((folder_id, parent_path, depth)) = stack.pop() {
            if depth > MAX_FOLDER_DEPTH {
                return Err(SurfaceError::with_detail(
                    SurfaceCode::TooLarge,
                    "folder tree exceeds the import depth limit",
                ));
            }
            let mut page_token: Option<String> = None;
            for _ in 0..MAX_PAGES_PER_FOLDER {
                let query = BrowseQuery {
                    parent_id: Some(folder_id.clone()),
                    page_token: page_token.clone(),
                    page_size: 200,
                    ..BrowseQuery::default()
                };
                let page = gdrive::list_children(&access.http, &access.token, &query)
                    .await
                    .map_err(|error| SurfaceError::from_sync(&error))?;
                for child in page.items {
                    let relative = super::gdrive_fetch::join_relative(&parent_path, &child.name)?;
                    if child.is_folder {
                        stack.push((child.id.clone(), relative, depth + 1));
                    } else {
                        out.push(ImportItem {
                            item: child,
                            relative_path: relative,
                        });
                        if out.len() > MAX_IMPORT_ITEMS {
                            return Err(SurfaceError::with_detail(
                                SurfaceCode::TooLarge,
                                "folder tree exceeds the import item limit",
                            ));
                        }
                    }
                }
                match page.next_page_token {
                    Some(token) => page_token = Some(token),
                    None => break,
                }
            }
        }
        Ok(())
    }

    async fn import_one(
        &mut self,
        access: &access::GdriveAccess,
        drive: &dyn DriveRepository,
        item: &ImportItem,
    ) {
        self.processed += 1;
        let bucket = &self.request.destination_bucket;
        let key = match transfer::safe_destination_key(
            &self.request.destination_prefix,
            &item.relative_path,
        ) {
            Ok(key) => key,
            Err(issue) => {
                self.failed += 1;
                self.push_report(&item.item.id, "failed", issue.code());
                self.write_progress();
                return;
            }
        };
        match self.was_imported(&item.item.id, bucket) {
            Ok(true) => {
                self.skipped += 1;
                self.push_report(&item.item.id, "skipped", "duplicate");
                self.write_progress();
                return;
            }
            Ok(false) => {}
            Err(e) => {
                log::warn!("gdrive import ledger check failed: {e}");
                self.failed += 1;
                self.push_report(&item.item.id, "failed", "provider_error");
                self.write_progress();
                return;
            }
        }
        if !item.item.google_native && item.item.size_bytes > MAX_TRANSFER_BYTES as i64 {
            self.failed += 1;
            self.push_report(&item.item.id, "failed", "too_large");
            self.write_progress();
            return;
        }
        let (url, name, mime) = match super::gdrive_fetch::download_target(
            &item.item,
            self.request.format.as_deref(),
        ) {
            Ok(target) => target,
            Err((code, detail)) => {
                log::warn!(
                    "gdrive import target refused: code={} detail={detail}",
                    code.code()
                );
                self.failed += 1;
                self.push_report(&item.item.id, "failed", code.code());
                self.write_progress();
                return;
            }
        };
        let content = match super::gdrive_fetch::download_with_retry(access, &url).await {
            Ok(content) => content,
            Err(error) => {
                let failure = SurfaceError::from_sync(&error);
                log::warn!(
                    "gdrive import download failed: code={} detail={:?}",
                    failure.code().code(),
                    failure.detail()
                );
                self.failed += 1;
                self.push_report(&item.item.id, "failed", failure.code().code());
                self.write_progress();
                return;
            }
        };
        if content.len() > MAX_TRANSFER_BYTES {
            self.failed += 1;
            self.push_report(&item.item.id, "failed", "too_large");
            self.write_progress();
            return;
        }
        let written = content.len() as i64;
        let old_size = drive
            .get_object_metadata(bucket, &key)
            .await
            .ok()
            .flatten()
            .map(|metadata| metadata.size)
            .unwrap_or(0);
        let reservation = match crate::storage_ledger::reserve_write_for_branch(
            &self.state.conn,
            self.request.branch_id,
            bucket,
            &key,
            content.len() as u64,
            old_size,
        ) {
            Ok(reservation) => reservation,
            Err(error) => {
                let detail = match &error {
                    crate::storage_ledger::StorageQuotaError::Exceeded { .. } => {
                        "storage_quota_exceeded"
                    }
                    _ => "storage_quota_unavailable",
                };
                log::warn!("gdrive import quota refused for {key}: {error}");
                self.failed += 1;
                self.push_report(&item.item.id, "failed", detail);
                self.write_progress();
                return;
            }
        };
        if let Err(e) = drive
            .put_object(bucket, &key, content, Some(mime.as_str()))
            .await
        {
            crate::storage_ledger::abort_write_best_effort(&self.state.conn, &reservation);
            log::warn!("gdrive import write failed for {key}: {e}");
            self.failed += 1;
            self.push_report(&item.item.id, "failed", "drive_unavailable");
            self.write_progress();
            return;
        }
        crate::storage_ledger::commit_write_best_effort(&self.state.conn, &reservation);
        match self.record_import(&item.item.id, bucket, &key, written) {
            Ok(true) => {
                self.imported += 1;
                self.bytes += written;
                self.push_report(&item.item.id, "imported", name.as_str());
            }
            Ok(false) => {
                // Another job recorded the same remote id between the check
                // and the write; the object is identical, so report a skip.
                self.skipped += 1;
                self.push_report(&item.item.id, "skipped", "duplicate");
            }
            Err(e) => {
                log::warn!("gdrive import ledger write failed: {e}");
                self.failed += 1;
                self.push_report(&item.item.id, "failed", "provider_error");
            }
        }
        self.write_progress();
    }

    fn was_imported(&self, remote_id: &str, bucket: &str) -> Result<bool, String> {
        let mut conn = super::db::conn(&self.state.conn)?;
        transfer_store::already_imported(
            &mut conn,
            self.request.branch_id,
            "gdrive",
            remote_id,
            bucket,
        )
    }

    fn record_import(
        &self,
        remote_id: &str,
        bucket: &str,
        key: &str,
        size: i64,
    ) -> Result<bool, String> {
        let mut conn = super::db::conn(&self.state.conn)?;
        transfer_store::record_import(
            &mut conn,
            self.request.branch_id,
            "gdrive",
            remote_id,
            bucket,
            key,
            size,
        )
    }

    fn store_total(&self, total: i64) -> Result<(), SurfaceError> {
        let mut conn = super::db::conn(&self.state.conn)
            .map_err(|e| SurfaceError::with_detail(SurfaceCode::ProviderError, e))?;
        transfer_store::set_total(&mut conn, self.request.job_id, total)
            .map_err(|e| SurfaceError::with_detail(SurfaceCode::ProviderError, e))
    }

    fn push_report(&mut self, remote_id: &str, status: &str, detail: &str) {
        if self.report.len() >= MAX_REPORT_ENTRIES {
            return;
        }
        self.report.push(json!({
            "remote_id": remote_id,
            "status": status,
            "detail": detail,
        }));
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
            bytes: self.bytes,
            report: &report,
        };
        if let Err(e) = transfer_store::update_progress(&mut conn, self.request.job_id, progress) {
            log::warn!("gdrive import progress write failed: {e}");
        }
    }
}
