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

use crate::engine::image_to_video::{render_model, ImageToVideoJobMessage};
use crate::engine::templates::{self, AspectRatio, MotionTemplate};
use crate::engine::VideoEngine;
use crate::models::VideoExport;
use crate::safe_command::{CommandGuardError, SafeCommand};
use crate::schema::*;

mod progress;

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

        // Re-validate an already-queued job against the current catalog: a job
        // queued before the template bounds changed is clamped, never rendered
        // outside them.
        let duration_ms = template.clamp_duration_ms(Some(payload.duration_ms));
        let aspect = job_aspect(&template, &payload.aspect);
        let command = render_command(&template, aspect, &input_path, &output_path, duration_ms)?;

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
            template.estimate_cost_usd(duration_ms),
        ));
        let output_url = format!("/video/exports/{}.mp4", payload.export_id);
        let (width, height) = template.output_dimensions(aspect);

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
                "clip_duration_ms": duration_ms,
                "render_duration_ms": render_duration_ms,
                "aspect": aspect.label(),
                "width": width,
                "height": height,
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

}

/// Aspect a queued job renders at: the one it recorded when it was queued, or
/// the template default for a job queued before aspects were declared.
pub(crate) fn job_aspect(template: &MotionTemplate, recorded: &str) -> AspectRatio {
    AspectRatio::parse(recorded)
        .ok()
        .filter(|aspect| template.aspects().contains(aspect))
        .unwrap_or_else(|| template.default_aspect())
}

/// ffmpeg argv for one image-to-video render. Kept pure so the command can be
/// asserted without the media binary; [`render_command`] feeds it to the
/// guarded runner the rest of the crate uses.
pub(crate) fn render_arguments(
    template: &MotionTemplate,
    aspect: AspectRatio,
    input_path: &str,
    output_path: &str,
    duration_ms: i64,
) -> Vec<String> {
    let filter = template.filter_for(duration_ms, aspect);
    let seconds = (duration_ms.max(0) as f64) / 1000.0;

    vec![
        "-y".to_string(),
        "-loop".to_string(),
        "1".to_string(),
        "-i".to_string(),
        input_path.to_string(),
        "-vf".to_string(),
        filter,
        "-t".to_string(),
        format!("{seconds:.3}"),
        "-r".to_string(),
        template.fps().to_string(),
        "-c:v".to_string(),
        "libx264".to_string(),
        "-preset".to_string(),
        "medium".to_string(),
        "-pix_fmt".to_string(),
        "yuv420p".to_string(),
        "-movflags".to_string(),
        "+faststart".to_string(),
        output_path.to_string(),
    ]
}

/// Guarded ffmpeg command for one render, built from [`render_arguments`] so
/// the submit tests and the worker assert the identical command.
pub(crate) fn render_command(
    template: &MotionTemplate,
    aspect: AspectRatio,
    input_path: &str,
    output_path: &str,
    duration_ms: i64,
) -> Result<SafeCommand, CommandGuardError> {
    let mut command = SafeCommand::new("ffmpeg")?;
    for argument in render_arguments(template, aspect, input_path, output_path, duration_ms) {
        command = command.arg(argument)?;
    }
    Ok(command
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped()))
}
