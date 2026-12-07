//! Run progress, sanitized failure and tenant-scoped Drive output for the
//! image-to-video path (#3098). Split out of `render.rs`: the worker entry
//! point stays there, this module owns everything a run writes as it advances.

use chrono::Utc;
use diesel::prelude::*;
use serde_json::json;
use tracing::info;
use uuid::Uuid;

use crate::engine::image_to_video::{run_thread_id, ImageToVideoJob};
use crate::engine::VideoEngine;
use crate::render::S3UploaderFn;
use crate::responses::ProjectStatus;
use crate::schema::*;
use crate::websocket::broadcast_export_progress;

impl VideoEngine {
    /// Sanitized failure: a clean message on the export row, the partial
    /// output removed so no orphan file survives, and a timeline frame.
    pub(crate) async fn fail_image_to_video(
        &self,
        job: &ImageToVideoJob,
        stage: &str,
        message: &str,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        log::warn!(
            "image-to-video {} failed at {stage}: {message}",
            job.export_id
        );

        let output_path = format!(
            "{}/{}.mp4",
            crate::render::export_output_dir(),
            job.export_id
        );
        if let Err(e) = std::fs::remove_file(&output_path) {
            if e.kind() != std::io::ErrorKind::NotFound {
                log::error!(
                    "image-to-video {} could not remove partial output: {e}",
                    job.export_id
                );
            }
        }

        diesel::update(video_exports::table.find(job.export_id))
            .set((
                video_exports::status.eq("failed"),
                video_exports::progress.eq(0),
                video_exports::error_message.eq(Some(message.to_string())),
                video_exports::completed_at.eq(Some(Utc::now())),
            ))
            .execute(&mut self.get_conn()?)?;

        diesel::update(video_projects::table.find(job.project_id))
            .set(video_projects::status.eq(ProjectStatus::Draft.to_string()))
            .execute(&mut self.get_conn()?)?;

        broadcast_export_progress(
            job.export_id,
            job.project_id,
            "failed",
            0,
            Some(message.to_string()),
            None,
            None,
        );

        self.append_timeline(
            job,
            "image_to_video.failed",
            json!({
                "kind": "image_to_video",
                "stage": stage,
                "error": message,
                "thread": run_thread_id(job.export_id),
            }),
        )
        .await;

        Ok(())
    }

    /// Mirrors the worker's progress write for the image-to-video path: the
    /// durable export row plus the live broadcaster.
    pub(crate) async fn update_export_progress(
        &self,
        export_id: Uuid,
        project_id: Uuid,
        progress: i32,
        status: &str,
        output_url: Option<String>,
        gbdrive_path: Option<String>,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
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
            .execute(&mut self.get_conn()?)?;

        if status == "completed" || status == "failed" {
            let project_status = if status == "completed" {
                ProjectStatus::Published.to_string()
            } else {
                ProjectStatus::Draft.to_string()
            };
            diesel::update(video_projects::table.find(project_id))
                .set(video_projects::status.eq(project_status))
                .execute(&mut self.get_conn()?)?;
        }

        broadcast_export_progress(
            export_id,
            project_id,
            status,
            progress,
            Some(format!("Render {progress}%")),
            output_url,
            gbdrive_path,
        );

        Ok(())
    }

    /// Saves a rendered clip tenant-scoped in Drive. When an S3 uploader is
    /// wired (the worker path) the clip is pushed to the tenant's bucket
    /// prefix; otherwise it is copied under the local `.gbdrive` mirror.
    pub(crate) async fn save_video_to_drive(
        &self,
        project_id: Uuid,
        export_id: Uuid,
        output_url: &str,
        format: &str,
        uploader: Option<&S3UploaderFn>,
    ) -> Result<String, Box<dyn std::error::Error + Send + Sync>> {
        let project = self.get_project(project_id).await?;
        let tenant = self.resolve_tenant_bot(&project).await;

        let safe_name: String = project
            .name
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let timestamp = Utc::now().format("%Y%m%d_%H%M%S");
        let filename = format!("{safe_name}_{timestamp}.{format}");
        let gbdrive_path =
            crate::engine::image_to_video::gbdrive_video_key(&tenant.bot_name, &filename);

        let source_path = format!(
            "{}/{}",
            crate::render::export_output_dir(),
            output_url.trim_start_matches("/video/exports/")
        );

        if let Some(uploader) = uploader {
            let file_data = std::fs::read(&source_path)?;
            uploader(&file_data, &gbdrive_path, &format!("video/{format}"))?;
            info!("clip {export_id} saved to tenant Drive: {gbdrive_path}");
        } else {
            // No uploader (offline/desktop run): keep a local mirror of the
            // tenant Drive folder under the installer-owned data directory.
            // The env var is not a setting; the installer path is allowlisted.
            let gbdrive_dir = botcore::config::data_dir().join(".gbdrive");
            let videos_dir = gbdrive_dir.join("videos");
            std::fs::create_dir_all(&videos_dir)?;
            std::fs::copy(&source_path, videos_dir.join(&filename))?;
            info!("clip {export_id} saved to local Drive mirror: {gbdrive_path}");
        }

        diesel::update(video_exports::table.find(export_id))
            .set(video_exports::gbdrive_path.eq(Some(&gbdrive_path)))
            .execute(&mut self.get_conn()?)?;

        Ok(gbdrive_path)
    }
}
