//! Async render runner: one worker loop serves both timeline exports and
//! image-to-video runs (#3098) off a single queue, so progress, cost and
//! failure handling share one code path.

mod export_render;

use chrono::Utc;
use diesel::prelude::*;
use std::sync::{Arc, OnceLock};
use tracing::{info, warn};
use uuid::Uuid;

use crate::engine::VideoEngine;
use crate::schema::*;
use crate::websocket::broadcast_export_progress;

pub type S3UploaderFn = Arc<dyn Fn(&[u8], &str, &str) -> Result<String, String> + Send + Sync>;

static WORKER_STARTED: OnceLock<()> = OnceLock::new();

pub struct VideoRenderWorker {
    db: crate::routes::DbPool,
    cache: Option<Arc<redis::Client>>,
    output_dir: String,
    s3_uploader: Option<S3UploaderFn>,
}

impl VideoRenderWorker {
    pub fn new(db: crate::routes::DbPool, cache: Arc<redis::Client>, output_dir: String) -> Self {
        Self {
            db,
            cache: Some(cache),
            output_dir,
            s3_uploader: None,
        }
    }

    /// Worker without a queue connection: it still processes jobs handed to
    /// [`VideoRenderWorker::process_job_json`] directly (the in-process path
    /// used when no cache is wired).
    pub fn without_cache(db: crate::routes::DbPool, output_dir: String) -> Self {
        Self {
            db,
            cache: None,
            output_dir,
            s3_uploader: None,
        }
    }

    pub fn with_s3_uploader(mut self, uploader: S3UploaderFn) -> Self {
        self.s3_uploader = Some(uploader);
        self
    }

    pub async fn start(self) {
        info!("Starting video render worker");
        tokio::spawn(async move {
            self.run_worker_loop().await;
        });
    }

    pub async fn run_worker_loop(&self) {
        loop {
            match self.process_next_job().await {
                Ok(true) => continue,
                Ok(false) => {
                    tokio::time::sleep(tokio::time::Duration::from_secs(5)).await;
                }
                Err(e) => {
                    log::error!("Worker error: {e}");
                    tokio::time::sleep(tokio::time::Duration::from_secs(10)).await;
                }
            }
        }
    }

    /// Pops the next job from the queue and dispatches it by `kind`.
    async fn process_next_job(&self) -> Result<bool, Box<dyn std::error::Error + Send + Sync>> {
        let cache = match &self.cache {
            Some(cache) => cache,
            None => return Ok(false),
        };
        let mut conn = cache.get_connection()?;

        let job_json: Option<String> = redis::cmd("RPOP")
            .arg(crate::engine::image_to_video::RENDER_QUEUE)
            .query(&mut conn)?;

        let job_str = match job_json {
            Some(j) => j,
            None => return Ok(false),
        };

        let job: serde_json::Value = serde_json::from_str(&job_str)?;
        self.process_job_json(&job).await?;
        Ok(true)
    }

    /// Runs one queued job: `kind` selects the render path, defaulting to the
    /// timeline export the runner has always served.
    pub async fn process_job_json(
        &self,
        job: &serde_json::Value,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        match job["kind"].as_str().unwrap_or("export") {
            "image_to_video" => VideoEngine::new(self.db.clone())
                .run_image_to_video(job)
                .await
                .map_err(|e| {
                    log::error!("image-to-video job failed: {e}");
                    e
                }),
            _ => self.run_export_job(job).await,
        }
    }

    /// Existing export path: render the project timeline to a video file.
    async fn run_export_job(
        &self,
        job: &serde_json::Value,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let export_id = Uuid::parse_str(job["export_id"].as_str().unwrap_or(""))?;
        let project_id = Uuid::parse_str(job["project_id"].as_str().unwrap_or(""))?;
        let format = job["format"].as_str().unwrap_or("mp4");
        let quality = job["quality"].as_str().unwrap_or("high");
        let save_to_library = job["save_to_library"].as_bool().unwrap_or(true);

        info!("Processing export job: {export_id}");

        self.update_progress(export_id, project_id, 10, "processing", None, None)
            .await?;

        match self.render_video(project_id, export_id, format, quality).await {
            Ok(output_url) => {
                let gbdrive_path = if save_to_library {
                    self.save_to_gbdrive(&output_url, project_id, export_id, format)
                        .await
                        .ok()
                } else {
                    None
                };

                self.update_progress(
                    export_id,
                    project_id,
                    100,
                    "completed",
                    Some(output_url),
                    gbdrive_path,
                )
                .await?;
                info!("Export {export_id} completed");
            }
            Err(e) => {
                let error_msg = format!("Render failed: {e}");
                self.update_progress(export_id, project_id, 0, "failed", None, None)
                    .await?;
                log::error!("Export {export_id} failed: {error_msg}");
                self.set_export_error(export_id, &error_msg).await?;
            }
        }

        Ok(())
    }

    async fn update_progress(
        &self,
        export_id: Uuid,
        project_id: Uuid,
        progress: i32,
        status: &str,
        output_url: Option<String>,
        gbdrive_path: Option<String>,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let mut db_conn = self.db.get()?;

        let completed_at = if status == "completed" || status == "failed" {
            Some(Utc::now())
        } else {
            None
        };

        diesel::update(video_exports::table.find(export_id))
            .set((
                video_exports::progress.eq(progress),
                video_exports::status.eq(status),
                video_exports::output_url.eq(&output_url),
                video_exports::gbdrive_path.eq(&gbdrive_path),
                video_exports::completed_at.eq(completed_at),
            ))
            .execute(&mut db_conn)?;

        if status == "completed" || status == "failed" {
            let new_status = if status == "completed" {
                "published"
            } else {
                "draft"
            };
            diesel::update(video_projects::table.find(project_id))
                .set(video_projects::status.eq(new_status))
                .execute(&mut db_conn)?;
        }

        broadcast_export_progress(
            export_id,
            project_id,
            status,
            progress,
            Some(format!("Export {progress}%")),
            output_url,
            gbdrive_path,
        );

        Ok(())
    }

    async fn set_export_error(
        &self,
        export_id: Uuid,
        error_message: &str,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let mut db_conn = self.db.get()?;
        diesel::update(video_exports::table.find(export_id))
            .set(video_exports::error_message.eq(Some(error_message)))
            .execute(&mut db_conn)?;
        Ok(())
    }

    /// Saves a finished export tenant-scoped in Drive. The scope comes from
    /// the project (its bot, else its org's default bot), never a global
    /// default, so one tenant's clip never lands in another's bucket.
    async fn save_to_gbdrive(
        &self,
        output_url: &str,
        project_id: Uuid,
        export_id: Uuid,
        format: &str,
    ) -> Result<String, Box<dyn std::error::Error + Send + Sync>> {
        VideoEngine::new(self.db.clone())
            .save_video_to_drive(
                project_id,
                export_id,
                output_url,
                format,
                self.s3_uploader.as_ref(),
            )
            .await
    }
}

/// Directory rendered clips are written to.
pub fn export_output_dir() -> String {
    std::env::var("VIDEO_EXPORT_DIR").unwrap_or_else(|_| "./exports/video".to_string())
}

/// Directory validated still images are stored in.
pub fn upload_dir() -> String {
    std::env::var("VIDEO_UPLOAD_DIR").unwrap_or_else(|_| "./uploads/video".to_string())
}

/// Submits one render job: on the shared queue when a cache is available
/// (starting the worker loop once), otherwise processed in-process by the
/// same [`VideoRenderWorker::process_job_json`] code path.
pub fn submit_render_job(
    job_json: &str,
    cache: Option<Arc<redis::Client>>,
    db: crate::routes::DbPool,
) {
    let cache = cache.or_else(cache_client_from_env);

    if let Some(cache) = cache {
        match cache.get_connection() {
            Ok(mut conn) => {
                let push: Result<i64, _> = redis::cmd("LPUSH")
                    .arg(crate::engine::image_to_video::RENDER_QUEUE)
                    .arg(job_json)
                    .query(&mut conn);
                match push {
                    Ok(_) => {
                        ensure_render_worker(db, Some(cache));
                        return;
                    }
                    Err(e) => log::error!("render queue push failed: {e}"),
                }
            }
            Err(e) => log::error!("render queue connection failed: {e}"),
        }
    }

    let job: serde_json::Value = match serde_json::from_str(job_json) {
        Ok(job) => job,
        Err(e) => {
            log::error!("render job payload invalid: {e}");
            return;
        }
    };
    tokio::spawn(async move {
        let worker = VideoRenderWorker::without_cache(db, export_output_dir());
        if let Err(e) = worker.process_job_json(&job).await {
            log::error!("in-process render job failed: {e}");
        }
    });
}

/// Starts the queue worker once per process; later calls are no-ops.
pub fn ensure_render_worker(db: crate::routes::DbPool, cache: Option<Arc<redis::Client>>) {
    // `set` is the race-free claim: only the caller that wins it starts the
    // loop, so two concurrent submits cannot start two workers.
    if WORKER_STARTED.set(()).is_err() {
        return;
    }
    let cache = match cache.or_else(cache_client_from_env) {
        Some(cache) => cache,
        None => {
            warn!("render worker not started: no cache connection available");
            return;
        }
    };
    let worker = VideoRenderWorker::new(db, cache, export_output_dir());
    tokio::spawn(async move {
        worker.run_worker_loop().await;
    });
}

/// Cache client from the environment, mirroring the server's resolution.
fn cache_client_from_env() -> Option<Arc<redis::Client>> {
    let url = ["CACHE_URL", "REDIS_URL", "VALKEY_URL"]
        .iter()
        .find_map(|key| std::env::var(key).ok())
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())?;
    match redis::Client::open(url.as_str()) {
        Ok(client) => Some(Arc::new(client)),
        Err(e) => {
            log::error!("cache client unavailable from env: {e}");
            None
        }
    }
}

pub fn start_render_worker(db: crate::routes::DbPool, cache: Arc<redis::Client>, output_dir: String) {
    let worker = VideoRenderWorker::new(db, cache, output_dir);
    tokio::spawn(async move {
        worker.run_worker_loop().await;
    });
}