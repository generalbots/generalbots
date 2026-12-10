//! Export a General Bots file to a OneDrive folder (#3143).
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
//! An update is sent with `If-Match` carrying the `cTag` the caller saw, so a
//! concurrent edit answers `412` and becomes a reported conflict instead of
//! silently replacing the other version. A connection that consented to read
//! only is refused before a job is even created; the runner checks again so a
//! queued job cannot outlive a revoked write scope.

use super::access::{self, OnedriveAccess};
use super::onedrive::{
    self,
    transfer::{self, ConflictPolicy, ExportDecision, RemoteVersion, MAX_TRANSFER_BYTES},
    BrowseItem, BrowseQuery,
};
use super::surface::{SurfaceCode, SurfaceError};
use super::transfer_store::{self, Progress};
use super::types::{ExternalFile, Provider};
use botcore::shared::state::AppState;
use serde_json::{json, Value};
use std::sync::Arc;
use uuid::Uuid;

/// Pages searched for a same-name file in the destination folder.
const LOOKUP_PAGES: u32 = 5;
/// Items per lookup page.
const LOOKUP_PAGE_SIZE: u32 = 200;

/// One export job to run.
pub struct ExportRequest {
    /// Owning branch (tenant scope).
    pub branch_id: Uuid,
    /// Source GB bucket.
    pub bucket: String,
    /// Source key inside the bucket.
    pub key: String,
    /// Destination OneDrive folder id; `None` means the drive root.
    pub folder_id: Option<String>,
    /// Stored name; defaults to the key's last segment.
    pub name: Option<String>,
    /// MIME type recorded on the remote file.
    pub mime_type: Option<String>,
    /// Existing OneDrive file to replace.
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
                "onedrive export job {} failed: code={} detail={:?}",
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
                "onedrive export job {} could not be closed: {e}",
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

/// Everything one export write needs, in one value: the send lives in
/// [`super::onedrive::send`] and only the outcome label and the guard belong to
/// the job.
struct WriteJob<'a> {
    content: &'a [u8],
    name: &'a str,
    mime: &'a str,
    replace_remote_id: Option<&'a str>,
    if_match: Option<&'a str>,
    outcome: &'a str,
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
        let access = access::onedrive(self.state, self.request.branch_id).await?;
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
        let name = self.resolved_name()?;
        let mime = self
            .request
            .mime_type
            .clone()
            .filter(|mime| !mime.trim().is_empty())
            .unwrap_or_else(|| "application/octet-stream".to_string());

        let existing = self.existing(&access, &name).await?;
        let decision = transfer::decide_export(
            self.request.policy,
            existing.as_ref(),
            self.request.expected_version.as_deref(),
            &name,
        );
        match decision {
            ExportDecision::Create { name } => {
                self.write(
                    &access,
                    WriteJob {
                        content: content.as_slice(),
                        name: name.as_str(),
                        mime: mime.as_str(),
                        replace_remote_id: None,
                        if_match: None,
                        outcome: "created",
                    },
                )
                .await?;
                Ok(None)
            }
            ExportDecision::Update {
                remote_id,
                name,
                remote_version,
            } => {
                // The version guard: prefer what the caller saw, otherwise the
                // version we just read. Both are the `cTag`, which only moves
                // when the bytes change.
                let guard = self
                    .request
                    .expected_version
                    .clone()
                    .or_else(|| remote_version.clone());
                self.write(
                    &access,
                    WriteJob {
                        content: content.as_slice(),
                        name: name.as_str(),
                        mime: mime.as_str(),
                        replace_remote_id: Some(remote_id.as_str()),
                        if_match: guard.as_deref(),
                        outcome: "updated",
                    },
                )
                .await?;
                if let Some(entry) = self.report.last_mut() {
                    entry["replaced_version"] = json!(remote_version);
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

    /// One segment, never a path: a name is what the file is called.
    fn resolved_name(&self) -> Result<String, SurfaceError> {
        let raw = self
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
        let name = super::onedrive_upload::sanitize_name(&raw);
        transfer::safe_destination_key("", &name)
            .map_err(|issue| SurfaceError::with_detail(SurfaceCode::PathRefused, issue.code()))
    }

    /// The remote counterpart, by explicit id or by name in the destination
    /// folder. A same-name file is what makes `skip`/`keep_both`/`overwrite`
    /// meaningful for an export that does not know the remote id.
    async fn existing(
        &self,
        access: &OnedriveAccess,
        name: &str,
    ) -> Result<Option<RemoteVersion>, SurfaceError> {
        let item = match self.request.replace_remote_id.as_deref() {
            Some(remote_id) => onedrive::item_metadata(&access.http, &access.token, remote_id)
                .await
                .map_err(|error| SurfaceError::from_sync(&error))?
                .ok_or_else(|| SurfaceError::new(SurfaceCode::NotFound))?,
            None => match self.find_by_name(access, name).await? {
                Some(item) => item,
                None => return Ok(None),
            },
        };
        let version = item.version().map(String::from);
        Ok(Some(RemoteVersion {
            remote_id: item.id,
            name: item.name,
            version,
        }))
    }

    async fn find_by_name(
        &self,
        access: &OnedriveAccess,
        name: &str,
    ) -> Result<Option<BrowseItem>, SurfaceError> {
        let mut page_token: Option<String> = None;
        for _ in 0..LOOKUP_PAGES {
            let query = BrowseQuery {
                folder_id: self.request.folder_id.clone(),
                page_token: page_token.clone(),
                page_size: LOOKUP_PAGE_SIZE,
                ..BrowseQuery::default()
            };
            let page = onedrive::list_items(&access.http, &access.token, &query)
                .await
                .map_err(|error| SurfaceError::from_sync(&error))?;
            if let Some(item) = page
                .items
                .into_iter()
                .find(|item| !item.is_folder && item.name.eq_ignore_ascii_case(name))
            {
                return Ok(Some(item));
            }
            match page.next_page_token {
                Some(token) => page_token = Some(token),
                None => return Ok(None),
            }
        }
        Ok(None)
    }

    async fn write(
        &mut self,
        access: &OnedriveAccess,
        job: WriteJob<'_>,
    ) -> Result<(), SurfaceError> {
        let upload = onedrive::build_upload(
            self.request.folder_id.as_deref(),
            job.name,
            job.mime,
            job.content,
            job.replace_remote_id,
            job.if_match,
        )
        .ok_or_else(|| {
            SurfaceError::with_detail(
                SurfaceCode::InvalidRequest,
                "the destination folder or item id is not addressable",
            )
        })?;
        let sent = onedrive::send(&access.http, &access.token, &upload, job.name).await?;
        self.mirror(&sent, job.mime).await;
        self.report.push(json!({
            "status": job.outcome,
            "remote_id": sent.remote_id,
            "name": sent.name,
            "web_url": sent.web_view_link,
            "bytes": sent.bytes,
        }));
        self.progress(sent.bytes as i64, 1);
        Ok(())
    }

    /// Keep the External listing fresh; a mirror failure must not fail a write
    /// that already reached the provider.
    async fn mirror(&self, uploaded: &super::upload::UploadedFile, mime: &str) {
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
                Provider::OneDrive,
                &mirror,
            ) {
                log::warn!("onedrive export mirror failed: {e}");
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
            log::warn!("onedrive export progress write failed: {e}");
        }
    }
}
