//! Worker-side execution of an image-to-video run (#3098).
//!
//! Runs on the shared render runner (the same loop that processes timeline
//! exports), so progress, cost and failure handling follow one code path:
//! the export row carries the durable progress, the WebSocket broadcaster
//! carries the live progress, and `run_events` carries the ordered timeline.

use chrono::Utc;
use diesel::prelude::*;
use serde_json::{json, Value};
use tracing::info;
use uuid::Uuid;

use crate::engine::image_to_video::{
    render_model, run_thread_id, ImageToVideoJob, ImageToVideoJobMessage,
};
use crate::engine::templates;
use crate::engine::VideoEngine;
use crate::models::VideoExport;
use crate::render::S3UploaderFn;
use crate::responses::ProjectStatus;
use crate::safe_command::SafeCommand;
use crate::schema::*;
use crate::websocket::broadcast_export_progress;

impl VideoEngine {
    /// Renders one queued image-to-video job to completion or to a sanitized
    /// failure. Safe to re-run: a completed export is a no-op.
    pub(crate) async fn run_image_to_video(
        &self,
        job: &Value,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let message: ImageToVideoJobMessage = serde_json::from_value(job.clone())?;
        let payload = &message.job;

        let export: VideoExport = video_exports::table
            .find(payload.export_id)
            .first(&mut self.get_conn()?)?;
        if export.status == "completed" {
            info!(
                "image-to-video {} already completed; skipping",
                payload.export_id
            );
            return Ok(());
        }

        let template = match templates::catalog().find(&payload.template_id).cloned() {
            Some(template) => template,
            None => {
                return self
                    .fail_image_to_video(payload, "prepare", "Unknown motion template")
                    .await;
            }
        };

        let started = Utc::now();
        self.update_export_progress(
            payload.export_id,
            payload.project_id,
            10,
            "processing",
            None,
            None,
        )
        .await?;
        self.append_timeline(
            payload,
            "image_to_video.progress",
            json!({
                "kind": "image_to_video",
                "stage": "prepare",
                "progress": 10,
                "template_id": template.id,
            }),
        )
        .await;

        let input_path = super::still_image_path(&payload.image_file);
        let output_dir = crate::render::export_output_dir();
        if let Err(e) = std::fs::create_dir_all(&output_dir) {
            log::error!("image-to-video output dir unavailable: {e}");
            return self
                .fail_image_to_video(payload, "prepare", "Could not prepare the render workspace")
                .await;
        }
        let output_path = format!("{}/{}.mp4", output_dir, payload.export_id);

        if !std::path::Path::new(&input_path).is_file() {
            log::error!(
                "image-to-video {} lost its still image {input_path}",
                payload.export_id
            );
            return self
                .fail_image_to_video(payload, "prepare", "The still image is no longer available")
                .await;
        }

        self.append_timeline(
            payload,
            "image_to_video.progress",
            json!({
                "kind": "image_to_video",
                "stage": "render",
                "progress": 40,
                "template_id": template.id,
                "duration_ms": payload.duration_ms,
            }),
        )
        .await;

        let filter = template.filter(payload.duration_ms);
        let seconds = (payload.duration_ms.max(0) as f64) / 1000.0;
        let command = SafeCommand::new("ffmpeg")?
            .arg("-y")?
            .arg("-loop")?
            .arg("1")?
            .arg("-i")?
            .arg(&input_path)?
            .arg("-vf")?
            .arg(&filter)?
            .arg("-t")?
            .arg(format!("{seconds:.3}"))?
            .arg("-r")?
            .arg(template.fps().to_string())?
            .arg("-c:v")?
            .arg("libx264")?
            .arg("-preset")?
            .arg("medium")?
            .arg("-pix_fmt")?
            .arg("yuv420p")?
            .arg("-movflags")?
            .arg("+faststart")?
            .arg(&output_path)?
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());

        let result = command.execute()?;
        if !result.status.success() {
            let stderr = String::from_utf8_lossy(&result.stderr);
            log::error!(
                "image-to-video ffmpeg failed for {}: {stderr}",
                payload.export_id
            );
            return self
                .fail_image_to_video(
                    payload,
                    "render",
                    "The video engine could not render the clip",
                )
                .await;
        }

        if !std::path::Path::new(&output_path).is_file() {
            log::error!(
                "image-to-video {} produced no output at {output_path}",
                payload.export_id
            );
            return self
                .fail_image_to_video(payload, "render", "The video engine produced no output")
                .await;
        }

        self.update_export_progress(
            payload.export_id,
            payload.project_id,
            90,
            "processing",
            None,
            None,
        )
        .await?;

        let gbdrive_path = match self
            .save_video_to_drive(
                payload.project_id,
                payload.export_id,
                &format!("/video/exports/{}.mp4", payload.export_id),
                "mp4",
                None,
            )
            .await
        {
            Ok(path) => Some(path),
            Err(e) => {
                log::error!(
                    "image-to-video {} could not reach Drive: {e}",
                    payload.export_id
                );
                None
            }
        };

        let render_duration_ms = (Utc::now() - started).num_milliseconds();
        let cost_usd = templates::micros_to_usd(templates::usd_to_micros(
            template.estimate_cost_usd(payload.duration_ms),
        ));
        let output_url = format!("/video/exports/{}.mp4", payload.export_id);

        self.update_export_progress(
            payload.export_id,
            payload.project_id,
            100,
            "completed",
            Some(output_url.clone()),
            gbdrive_path.clone(),
        )
        .await?;

        self.append_timeline(
            payload,
            "image_to_video.completed",
            json!({
                "kind": "image_to_video",
                "template_id": template.id,
                "model": render_model(),
                "cost_usd": cost_usd,
                "clip_duration_ms": payload.duration_ms,
                "render_duration_ms": render_duration_ms,
                "width": template.output_width(),
                "height": template.output_height(),
                "fps": template.fps(),
                "output_url": output_url,
                "gbdrive_path": gbdrive_path,
            }),
        )
        .await;

        info!(
            "image-to-video {} completed in {} ms",
            payload.export_id, render_duration_ms
        );
        Ok(())
    }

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
        let gbdrive_path = super::gbdrive_video_key(&tenant.bot_name, &filename);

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
            let gbdrive_dir =
                std::env::var("GBDRIVE_DIR").unwrap_or_else(|_| "./.gbdrive".to_string());
            let videos_dir = format!("{gbdrive_dir}/videos");
            std::fs::create_dir_all(&videos_dir)?;
            std::fs::copy(&source_path, format!("{videos_dir}/{filename}"))?;
            info!("clip {export_id} saved to local Drive mirror: {gbdrive_path}");
        }

        diesel::update(video_exports::table.find(export_id))
            .set(video_exports::gbdrive_path.eq(Some(&gbdrive_path)))
            .execute(&mut self.get_conn()?)?;

        Ok(gbdrive_path)
    }
}
