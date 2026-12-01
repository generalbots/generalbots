//! Timeline export rendering: the ffmpeg invocation that turns a project's
//! clips, layers and audio into one video file. Methods on the shared
//! [`VideoRenderWorker`], split out of `render/mod.rs` to keep both files
//! focused.

use crate::models::*;
use crate::render::VideoRenderWorker;
use crate::safe_command::SafeCommand;
use crate::schema::*;
use diesel::prelude::*;

use diesel::prelude::*;
use tracing::{info, warn};
use uuid::Uuid;

impl VideoRenderWorker {
    /// Renders the project timeline with ffmpeg into the worker's output dir
    /// and returns the public URL of the clip.
    pub(crate) async fn render_video(
        &self,
        project_id: Uuid,
        export_id: Uuid,
        format: &str,
        quality: &str,
    ) -> Result<String, Box<dyn std::error::Error + Send + Sync>> {
        let mut db_conn = self.db.get()?;

        let project: VideoProject = video_projects::table.find(project_id).first(&mut db_conn)?;
        let clips: Vec<VideoClip> = video_clips::table
            .filter(video_clips::project_id.eq(project_id))
            .order(video_clips::clip_order.asc())
            .load(&mut db_conn)?;
        let layers: Vec<VideoLayer> = video_layers::table
            .filter(video_layers::project_id.eq(project_id))
            .order(video_layers::track_index.asc())
            .load(&mut db_conn)?;

        if clips.is_empty() {
            return Err("No clips in project".into());
        }

        std::fs::create_dir_all(&self.output_dir)?;

        let output_filename = format!("{export_id}.{format}");
        let output_path = format!("{}/{output_filename}", self.output_dir);

        let resolution = match quality {
            "4k" => "3840x2160",
            "high" => "1920x1080",
            "medium" => "1280x720",
            "low" => "854x480",
            _ => "1920x1080",
        };

        let bitrate = match quality {
            "4k" => "20M",
            "high" => "8M",
            "medium" => "4M",
            "low" => "2M",
            _ => "8M",
        };

        let filter_complex = self.build_filter_complex(&clips, &layers, &project, resolution);

        let cmd = SafeCommand::new("ffmpeg")
            .map_err(|e| format!("Failed to create command: {e}"))?
            .arg("-y")
            .map_err(|e| format!("Arg error: {e}"))?;

        let mut cmd = cmd;
        for clip in &clips {
            cmd = cmd
                .arg("-i")
                .map_err(|e| format!("Arg error: {e}"))?
                .arg(&clip.source_url)
                .map_err(|e| format!("Arg error: {e}"))?;
        }

        if !filter_complex.is_empty() {
            cmd = cmd
                .arg("-filter_complex")
                .map_err(|e| format!("Arg error: {e}"))?
                .arg(&filter_complex)
                .map_err(|e| format!("Arg error: {e}"))?
                .arg("-map")
                .map_err(|e| format!("Arg error: {e}"))?
                .arg("[outv]")
                .map_err(|e| format!("Arg error: {e}"))?;

            if clips.len() == 1 {
                cmd = cmd
                    .arg("-map")
                    .map_err(|e| format!("Arg error: {e}"))?
                    .arg("0:a?")
                    .map_err(|e| format!("Arg error: {e}"))?;
            }
        }

        let cmd = cmd
            .arg("-c:v")
            .map_err(|e| format!("Arg error: {e}"))?
            .arg("libx264")
            .map_err(|e| format!("Arg error: {e}"))?
            .arg("-preset")
            .map_err(|e| format!("Arg error: {e}"))?
            .arg("medium")
            .map_err(|e| format!("Arg error: {e}"))?
            .arg("-b:v")
            .map_err(|e| format!("Arg error: {e}"))?
            .arg(bitrate)
            .map_err(|e| format!("Arg error: {e}"))?
            .arg("-c:a")
            .map_err(|e| format!("Arg error: {e}"))?
            .arg("aac")
            .map_err(|e| format!("Arg error: {e}"))?
            .arg("-b:a")
            .map_err(|e| format!("Arg error: {e}"))?
            .arg("192k")
            .map_err(|e| format!("Arg error: {e}"))?
            .arg("-movflags")
            .map_err(|e| format!("Arg error: {e}"))?
            .arg("+faststart")
            .map_err(|e| format!("Arg error: {e}"))?
            .arg(&output_path)
            .map_err(|e| format!("Arg error: {e}"))?;

        info!("Running FFmpeg render for export {export_id}");
        let result = cmd
            .execute()
            .map_err(|e| format!("Execution failed: {e}"))?;

        if !result.status.success() {
            let stderr = String::from_utf8_lossy(&result.stderr);
            warn!("FFmpeg stderr: {stderr}");
            return Err(format!("FFmpeg failed: {stderr}").into());
        }

        Ok(format!("/video/exports/{output_filename}"))
    }

    fn build_filter_complex(
        &self,
        clips: &[VideoClip],
        layers: &[VideoLayer],
        project: &VideoProject,
        resolution: &str,
    ) -> String {
        let mut filters = Vec::new();
        let mut inputs = Vec::new();

        for (i, clip) in clips.iter().enumerate() {
            let trim_start = clip.trim_in_ms as f64 / 1000.0;
            let trim_end = (clip.duration_ms - clip.trim_out_ms) as f64 / 1000.0;

            filters.push(format!(
                "[{i}:v]trim=start={trim_start}:end={trim_end},setpts=PTS-STARTPTS,scale={resolution}:force_original_aspect_ratio=decrease,pad={resolution}:(ow-iw)/2:(oh-ih)/2[v{i}]"
            ));
            inputs.push(format!("[v{i}]"));
        }

        if clips.len() > 1 {
            let concat_inputs = inputs.join("");
            filters.push(format!(
                "{concat_inputs}concat=n={}:v=1:a=0[outv]",
                clips.len()
            ));
        } else if !inputs.is_empty() {
            filters.push(format!("{}copy[outv]", inputs[0]));
        }

        for layer in layers {
            if layer.layer_type == "text" {
                if let Some(content) = layer
                    .properties_json
                    .get("content")
                    .and_then(|c| c.as_str())
                {
                    let font_size = layer
                        .properties_json
                        .get("font_size")
                        .and_then(|s| s.as_i64())
                        .unwrap_or(48);
                    let color = layer
                        .properties_json
                        .get("color")
                        .and_then(|c| c.as_str())
                        .unwrap_or("white");

                    let x = (layer.x * project.resolution_width as f32) as i32;
                    let y = (layer.y * project.resolution_height as f32) as i32;

                    let escaped_content = content
                        .replace('\'', "'\\''")
                        .replace(':', "\\:")
                        .replace('\\', "\\\\");

                    filters.push(format!(
                        "[outv]drawtext=text='{}':fontsize={}:fontcolor={}:x={}:y={}:enable='between(t,{},{})':alpha={}[outv]",
                        escaped_content,
                        font_size,
                        color.trim_start_matches('#'),
                        x,
                        y,
                        layer.start_ms as f64 / 1000.0,
                        layer.end_ms as f64 / 1000.0,
                        layer.opacity
                    ));
                }
            }
        }

        if filters.is_empty() {
            return String::new();
        }
        filters.join(";")
    }
}
