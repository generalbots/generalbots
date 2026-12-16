//! Layout job queue with per-page status (#3091).
//!
//! A submitted document is parsed on the server's async runtime; the caller
//! gets a job id immediately and reads the per-page status back until the job
//! finishes. Jobs are scoped to the caller's branch, so one tenant can never
//! read another tenant's layout.
//!
//! The queue is process-local on purpose: a scan can take minutes, and the
//! bytes stay in the request instead of in a table. A restart drops jobs that
//! were still running; the caller re-submits. Persisting finished jobs is the
//! follow-up in the same issue.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, OnceLock};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::layout::{
    DocumentLayout, LayoutError, LayoutOcrEngine, LayoutSource, MissingEngine, PageProgress,
    PageStatus, ParseOptions, ReqwestOcrEngine,
};

/// Jobs kept in memory.
const MAX_JOBS: usize = 200;

/// What a job is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobStatus {
    /// Accepted, not started yet.
    Queued,
    /// Parsing.
    Running,
    /// Every page produced a layout.
    Completed,
    /// The document never parsed (corrupt, encrypted, unsupported).
    Failed,
}

/// One page of a job, as the caller sees it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PageProgressRecord {
    pub page: u32,
    pub status: PageStatus,
    pub blocks: usize,
    pub error: Option<String>,
}

impl From<&PageProgress> for PageProgressRecord {
    fn from(progress: &PageProgress) -> Self {
        Self {
            page: progress.page,
            status: progress.status,
            blocks: progress.blocks,
            error: progress.error.clone(),
        }
    }
}

/// A queued or finished parse.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayoutJob {
    pub id: Uuid,
    pub branch_id: Uuid,
    pub document_id: String,
    pub file_name: String,
    pub status: JobStatus,
    pub page_count: usize,
    /// One entry per page, in the order the parser reported them.
    pub pages: Vec<PageProgressRecord>,
    /// Sanitized reason when the whole job failed.
    pub error: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// Full layout, kept while the process lives.
    #[serde(skip)]
    pub layout: Option<DocumentLayout>,
}

impl LayoutJob {
    /// Summary record for the history endpoint.
    pub fn summary(&self) -> LayoutJobSummary {
        LayoutJobSummary {
            id: self.id,
            document_id: self.document_id.clone(),
            file_name: self.file_name.clone(),
            status: self.status,
            page_count: self.page_count,
            failed_pages: self
                .pages
                .iter()
                .filter(|page| page.status == PageStatus::Failed)
                .count(),
            created_at: self.created_at,
        }
    }
}

/// History entry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayoutJobSummary {
    pub id: Uuid,
    pub document_id: String,
    pub file_name: String,
    pub status: JobStatus,
    pub page_count: usize,
    pub failed_pages: usize,
    pub created_at: DateTime<Utc>,
}

/// What a caller submits.
#[derive(Debug, Clone)]
pub struct LayoutJobRequest {
    pub branch_id: Uuid,
    pub document_id: Option<String>,
    pub file_name: String,
    pub mime_type: String,
    pub data: Vec<u8>,
    pub options: ParseOptions,
}

/// Queue of layout jobs.
#[derive(Debug, Default)]
pub struct LayoutQueue {
    jobs: Mutex<BTreeMap<Uuid, LayoutJob>>,
}

impl LayoutQueue {
    /// Process-wide queue.
    pub fn global() -> &'static Self {
        static QUEUE: OnceLock<LayoutQueue> = OnceLock::new();
        QUEUE.get_or_init(LayoutQueue::default)
    }

    /// Records a job and starts parsing it on the async runtime.
    pub fn submit(&self, request: LayoutJobRequest) -> Result<Uuid, LayoutError> {
        if request.data.len() < crate::layout::MIN_DOCUMENT_BYTES {
            return Err(LayoutError::CorruptFile);
        }
        let id = Uuid::new_v4();
        let now = Utc::now();
        let document_id = request
            .document_id
            .clone()
            .unwrap_or_else(|| id.to_string());
        let job = LayoutJob {
            id,
            branch_id: request.branch_id,
            document_id: document_id.clone(),
            file_name: request.file_name.clone(),
            status: JobStatus::Queued,
            page_count: 0,
            pages: Vec::new(),
            error: None,
            created_at: now,
            updated_at: now,
            layout: None,
        };
        {
            let mut jobs = self.jobs_guard()?;
            jobs.insert(id, job);
            trim_oldest(&mut jobs);
        }

        let queue = Self::global();
        let branch_id = request.branch_id;
        let source = LayoutSource::new(request.data, request.file_name, request.mime_type)
            .with_document_id(document_id);
        let options = request.options;
        let engine: Arc<dyn LayoutOcrEngine> = match ReqwestOcrEngine::from_stack() {
            Some(engine) => Arc::new(engine),
            None => Arc::new(MissingEngine),
        };
        tokio::spawn(async move {
            run_job(queue, id, branch_id, source, options, engine).await;
        });
        Ok(id)
    }

    /// A job, when it belongs to the caller's branch.
    pub fn get(&self, id: Uuid, branch_id: Uuid) -> Option<LayoutJob> {
        let jobs = self.jobs_guard().ok()?;
        jobs.get(&id)
            .filter(|job| job.branch_id == branch_id)
            .cloned()
    }

    /// An existing job for the same caller and document that a repeated submit
    /// can reopen instead of starting a second paid parse. A failed job is not
    /// reused: the caller may deliberately resubmit the same document.
    pub fn find_reusable(&self, branch_id: Uuid, document_id: &str) -> Option<LayoutJob> {
        if document_id.trim().is_empty() {
            return None;
        }
        let jobs = self.jobs_guard().ok()?;
        jobs.values()
            .find(|job| {
                job.branch_id == branch_id
                    && job.document_id == document_id
                    && job.status != JobStatus::Failed
            })
            .cloned()
    }

    /// The caller's jobs, newest first.
    pub fn list(&self, branch_id: Uuid, limit: usize) -> Vec<LayoutJobSummary> {
        let Ok(jobs) = self.jobs_guard() else {
            return Vec::new();
        };
        jobs.values()
            .filter(|job| job.branch_id == branch_id)
            .rev()
            .take(limit)
            .map(LayoutJob::summary)
            .collect()
    }

    fn jobs_guard(
        &self,
    ) -> Result<std::sync::MutexGuard<'_, BTreeMap<Uuid, LayoutJob>>, LayoutError> {
        self.jobs.lock().map_err(|_| {
            log::error!("layout queue: the job map is poisoned");
            LayoutError::CorruptFile
        })
    }
}

/// Drops the oldest finished jobs once the queue is full.
fn trim_oldest(jobs: &mut BTreeMap<Uuid, LayoutJob>) {
    while jobs.len() > MAX_JOBS {
        let oldest = jobs
            .iter()
            .filter(|(_, job)| job.status != JobStatus::Running)
            .min_by_key(|(_, job)| job.created_at)
            .map(|(id, _)| *id);
        match oldest {
            Some(id) => {
                jobs.remove(&id);
            }
            None => break,
        }
    }
}

/// Parses one job and records its per-page progress.
async fn run_job(
    queue: &'static LayoutQueue,
    id: Uuid,
    branch_id: Uuid,
    source: LayoutSource,
    options: ParseOptions,
    engine: Arc<dyn LayoutOcrEngine>,
) {
    update(queue, id, branch_id, |job| {
        job.status = JobStatus::Running;
    });
    let sink: Arc<dyn Fn(&PageProgress) + Send + Sync> =
        Arc::new(move |progress: &PageProgress| {
            update(queue, id, branch_id, |job| {
                job.pages.push(PageProgressRecord::from(progress));
                job.page_count = job.pages.len();
            });
        });
    let outcome =
        crate::layout::parse_document(&source, &options, engine.as_ref(), Some(sink)).await;
    match outcome {
        Ok(layout) => update(queue, id, branch_id, |job| {
            job.status = JobStatus::Completed;
            job.page_count = layout.pages.len();
            job.error = None;
            job.layout = Some(layout);
        }),
        Err(error) => update(queue, id, branch_id, |job| {
            job.status = JobStatus::Failed;
            job.error = Some(error.message());
        }),
    }
}

/// Applies one mutation to a job, ignoring a job another branch cannot see.
fn update<F: FnOnce(&mut LayoutJob)>(queue: &LayoutQueue, id: Uuid, branch_id: Uuid, mutation: F) {
    let Ok(mut jobs) = queue.jobs.lock() else {
        log::error!("layout queue: the job map is poisoned; progress dropped");
        return;
    };
    if let Some(job) = jobs.get_mut(&id).filter(|job| job.branch_id == branch_id) {
        mutation(job);
        job.updated_at = Utc::now();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_payload_that_is_too_small_never_reaches_the_queue() {
        let error = LayoutQueue::global()
            .submit(LayoutJobRequest {
                branch_id: Uuid::nil(),
                document_id: None,
                file_name: "tiny.pdf".to_string(),
                mime_type: "application/pdf".to_string(),
                data: vec![1, 2, 3],
                options: ParseOptions::default(),
            })
            .expect_err("three bytes are not a document");
        assert_eq!(error, LayoutError::CorruptFile);
        assert!(LayoutQueue::global().list(Uuid::nil(), 10).is_empty());
    }

    #[test]
    fn a_repeated_document_id_reuses_the_same_job_per_branch() {
        let queue = LayoutQueue::default();
        let branch = Uuid::new_v4();
        let other_branch = Uuid::new_v4();
        let id = Uuid::new_v4();
        let now = Utc::now();
        {
            let mut jobs = queue.jobs.lock().unwrap_or_else(|error| error.into_inner());
            jobs.insert(
                id,
                LayoutJob {
                    id,
                    branch_id: branch,
                    document_id: "scan-1".to_string(),
                    file_name: "scan.pdf".to_string(),
                    status: JobStatus::Completed,
                    page_count: 2,
                    pages: Vec::new(),
                    error: None,
                    created_at: now,
                    updated_at: now,
                    layout: None,
                },
            );
        }
        assert_eq!(
            queue.find_reusable(branch, "scan-1").map(|job| job.id),
            Some(id),
            "the same caller and document reopen the finished job"
        );
        assert!(
            queue.find_reusable(other_branch, "scan-1").is_none(),
            "another branch never sees the job"
        );
        assert!(
            queue.find_reusable(branch, "scan-2").is_none(),
            "a different document starts its own job"
        );
    }

    #[test]
    fn a_failed_document_can_be_submitted_again() {
        let queue = LayoutQueue::default();
        let branch = Uuid::new_v4();
        let id = Uuid::new_v4();
        let now = Utc::now();
        {
            let mut jobs = queue.jobs.lock().unwrap_or_else(|error| error.into_inner());
            jobs.insert(
                id,
                LayoutJob {
                    id,
                    branch_id: branch,
                    document_id: "scan-failed".to_string(),
                    file_name: "broken.pdf".to_string(),
                    status: JobStatus::Failed,
                    page_count: 0,
                    pages: Vec::new(),
                    error: Some("corrupt".to_string()),
                    created_at: now,
                    updated_at: now,
                    layout: None,
                },
            );
        }
        assert!(
            queue.find_reusable(branch, "scan-failed").is_none(),
            "a failed job does not block a deliberate resubmission"
        );
    }
}
