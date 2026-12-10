//! Export a General Bots file to a Google Drive folder (#3142).
//!
//! The job reads the object from Drive, decides what to do with the remote
//! counterpart under the caller's conflict policy and uploads. Three outcomes
//! are first-class:
//!
//! * `created` / `updated` — one file written, the job reports its id and link;
//! * `skipped` — the remote file was left untouched;
//! * `conflict` — the version the caller saw is no longer current, so both
//!   versions are reported instead of overwriting.
//!
//! A connection that consented to read only is refused before a job is even
//! created; the route checks the same grant, this runner checks it again so a
//! queued job cannot outlive a revoked write scope.

use super::access;
use super::gdrive::{
    self,
    transfer::{self, ConflictPolicy, ExportDecision, RemoteVersion, MAX_TRANSFER_BYTES},
};
use super::surface::{SurfaceCode, SurfaceError};
use super::transfer_store::{self, Progress};
use super::types::{ExternalFile, Provider};
use super::upload::{self, UploadError, UploadRequest};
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
    /// Source key inside the bucket.
    pub key: String,
    /// Destination Drive folder id; `None` means the Drive root.
    pub folder_id: Option<String>,
    /// Stored name; defaults to the key's last segment.
    pub name: Option<String>,
    /// MIME type recorded on the remote file.
    pub mime_type: Option<String>,
    /// Existing Drive file to replace.
    pub replace_remote_id: Option<String>,
    /// Version the caller saw, for the conflict check.
    pub expected_version: Option<String>,
    /// What to do when the remote file exists.
    pub policy: ConflictPolicy,
    /// Job row created by the route.
    pub job_id: Uuid,
}

/// Run one export and always close the job row.
pub async fn run(state: Arc<AppState>, request: ExportRequest) {
    let mut runner = ExportRun {
        state: &state,
        request: &request,
        report: Vec::new(),
    };
    let outcome = runner.execute().await;
    let mut status = "completed";
    let mut conflict: Option<Value> = None;
    let mut error: Option<(&str, &str)> = None;
    match &outcome {
        Ok(None) => {}
        Ok(Some(report)) => {
            status = "conflict";
            conflict = Some(report.clone());
        }
        Err(failure) => {
            status = "failed";
            log::warn!(
                "gdrive export job {} failed: code={} detail={:?}",
                request.job_id,
                failure.code().code(),
                failure.detail()
            );
            error = Some((failure.code().code(), failure.code().message()));
        }
    }
    if let Ok(mut conn) = super::db::conn(&state.conn) {
        let report = Value::Array(runner.report.clone());
        if let Err(e) = transfer_store::finish_job(
            &mut conn,
            request.job_id,
            status,
            error,
            conflict.as_ref(),
            &report,
        ) {
            log::warn!(
                "gdrive export job {} could not be closed: {e}",
                request.job_id
            );
        }
    }
}

struct ExportRun<'a> {
    state: &'a AppState,
    request: &'a ExportRequest,
    report: Vec<Value>,
}

impl ExportRun<'_> {
    /// `Ok(None)` is a completed write, `Ok(Some(conflict))` is a version
    /// conflict that must be closed with the `conflict` status.
    async fn execute(&mut self) -> Result<Option<Value>, SurfaceError> {
        if !super::transfer_control::proceed(
            self.state,
            self.request.branch_id,
            self.request.job_id,
        )
        .await
        {
            return Ok(None);
        }
        let access = access::gdrive(self.state, self.request.branch_id).await?;
        if !access.connection.can_write() {
            return Err(SurfaceError::new(SurfaceCode::MissingWriteScope));
        }
        let drive = self
            .state
            .drive
            .clone()
            .ok_or_else(|| SurfaceError::new(SurfaceCode::DriveUnavailable))?;
        let content = drive
            .get_object(&self.request.bucket, &self.request.key)
            .await
            .map_err(|e| SurfaceError::with_detail(SurfaceCode::NotFound, e))?;
        if content.len() > MAX_TRANSFER_BYTES {
            return Err(SurfaceError::with_detail(
                SurfaceCode::TooLarge,
                format!("{} bytes", content.len()),
            ));
        }
        let name = self
            .request
            .name
            .clone()
            .filter(|name| !name.trim().is_empty())
            .or_else(|| {
                self.request
                    .key
                    .rsplit('/')
                    .next()
                    .map(|segment| segment.to_string())
            })
            .unwrap_or_else(|| "artifact".to_string());
        let name = transfer::safe_destination_key("", &name)
            .map_err(|issue| SurfaceError::with_detail(SurfaceCode::PathRefused, issue.code()))?;
        let mime = self
            .request
            .mime_type
            .clone()
            .filter(|mime| !mime.trim().is_empty())
            .unwrap_or_else(|| "application/octet-stream".to_string());

        let existing = match self.request.replace_remote_id.as_deref() {
            Some(remote_id) => {
                let item = gdrive::file_metadata(&access.http, &access.token, remote_id)
                    .await
                    .map_err(|error| SurfaceError::from_sync(&error))?
                    .ok_or_else(|| SurfaceError::new(SurfaceCode::NotFound))?;
                Some(RemoteVersion {
                    remote_id: item.id,
                    name: item.name,
                    version: item.version,
                })
            }
            None => None,
        };
        let decision = transfer::decide_export(
            self.request.policy,
            existing.as_ref(),
            self.request.expected_version.as_deref(),
            &name,
        );
        match decision {
            ExportDecision::Create { name } => {
                self.write(&access, &content, &name, &mime, None, "created")
                    .await?;
                Ok(None)
            }
            ExportDecision::Update {
                remote_id,
                name,
                remote_version,
            } => {
                self.write(&access, &content, &name, &mime, Some(&remote_id), "updated")
                    .await?;
                if let Some(version) = remote_version {
                    if let Some(entry) = self.report.last_mut() {
                        entry["replaced_version"] = json!(version);
                    }
                }
                Ok(None)
            }
            ExportDecision::Skip {
                remote_id,
                remote_version,
            } => {
                self.report.push(json!({
                    "status": "skipped",
                    "remote_id": remote_id,
                    "remote_version": remote_version,
                    "reason": "conflict_policy_skip",
                }));
                self.progress(0, 0);
                Ok(None)
            }
            ExportDecision::Conflict {
                remote_id,
                expected_version,
                remote_version,
            } => Ok(Some(json!({
                "remote_id": remote_id,
                "name": existing.as_ref().map(|item| item.name.clone()),
                "local_version": expected_version,
                "remote_version": remote_version,
                "policy": self.request.policy.as_str(),
            }))),
        }
    }

    async fn write(
        &mut self,
        access: &access::GdriveAccess,
        content: &[u8],
        name: &str,
        mime: &str,
        replace_remote_id: Option<&str>,
        outcome: &str,
    ) -> Result<(), SurfaceError> {
        let request = UploadRequest {
            provider: Provider::GoogleDrive,
            path: String::new(),
            name: name.to_string(),
            mime_type: mime.to_string(),
            content: content.to_vec(),
            replace_remote_id: replace_remote_id.map(String::from),
            // An update must not reparent the file; only a create names the
            // destination folder.
            parent_id: if replace_remote_id.is_some() {
                None
            } else {
                self.request.folder_id.clone()
            },
        };
        let granted = access.connection.scopes.clone().unwrap_or_default();
        let prepared = upload::build_target(&request, &granted).map_err(upload_failure)?;
        let uploaded = upload::send(
            &access.http,
            Provider::GoogleDrive,
            &access.token,
            name,
            prepared,
        )
        .await
        .map_err(|error| SurfaceError::from_sync(&error))?;
        self.mirror(&uploaded, mime).await;
        self.report.push(json!({
            "status": outcome,
            "remote_id": uploaded.remote_id,
            "name": uploaded.name,
            "web_view_link": uploaded.web_view_link,
            "bytes": uploaded.bytes,
        }));
        self.progress(uploaded.bytes as i64, 1);
        Ok(())
    }

    /// Keep the External listing fresh; a mirror failure must not fail a write
    /// that already reached the provider.
    async fn mirror(&self, uploaded: &upload::UploadedFile, mime: &str) {
        let mirror = ExternalFile {
            remote_id: uploaded.remote_id.clone(),
            name: uploaded.name.clone(),
            path: uploaded.name.clone(),
            mime_type: Some(mime.to_string()),
            size_bytes: uploaded.bytes as i64,
            modified_at: Some(chrono::Utc::now()),
            is_folder: false,
            revision: None,
            parent_remote_id: self.request.folder_id.clone(),
        };
        if let Ok(mut conn) = super::db::conn(&self.state.conn) {
            if let Err(e) = super::files::upsert_file(
                &mut conn,
                self.request.branch_id,
                Provider::GoogleDrive,
                &mirror,
            ) {
                log::warn!("gdrive export mirror failed: {e}");
            }
        }
    }

    fn progress(&self, bytes: i64, imported: i64) {
        let Ok(mut conn) = super::db::conn(&self.state.conn) else {
            return;
        };
        let report = Value::Array(self.report.clone());
        let progress = Progress {
            processed: 1,
            imported,
            skipped: if imported == 0 { 1 } else { 0 },
            failed: 0,
            bytes,
            report: &report,
        };
        if let Err(e) = transfer_store::update_progress(&mut conn, self.request.job_id, progress) {
            log::warn!("gdrive export progress write failed: {e}");
        }
    }
}

fn upload_failure(error: UploadError) -> SurfaceError {
    match error {
        UploadError::NotConfigured => SurfaceError::new(SurfaceCode::NotConfigured),
        UploadError::NotConnected => SurfaceError::new(SurfaceCode::NotConnected),
        UploadError::MissingWriteScope => SurfaceError::new(SurfaceCode::MissingWriteScope),
        UploadError::TooLarge(size) => {
            SurfaceError::with_detail(SurfaceCode::TooLarge, format!("{size} bytes"))
        }
        UploadError::Provider(detail) => {
            SurfaceError::with_detail(SurfaceCode::ProviderError, detail)
        }
        UploadError::Unsupported => SurfaceError::new(SurfaceCode::InvalidRequest),
    }
}
