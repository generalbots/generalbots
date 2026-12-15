//! Image-to-video render runs (#3098): submit, run timeline and cost
//! accounting.
//!
//! The flow is: pick a template from the data-driven catalog → supply a still
//! image (validated before anything is persisted) → an optional prompt → the
//! run is queued on the existing async render runner (`render`). Every state
//! change is appended to the ordered `run_events` timeline and mirrored on
//! the `video_exports` progress row, so a client can poll the run, watch it
//! over the export progress WebSocket, and read the recorded model, cost and
//! duration when it finishes. Outputs land tenant-scoped in Drive.
//!
//! Types and pure helpers live in [`types`]; the worker-side render lives in
//! [`render`].

mod render;
mod types;

pub use types::*;

use chrono::Utc;
use diesel::prelude::*;
use serde_json::{json, Value};
use uuid::Uuid;

use botschema::{bots, run_events};

use crate::engine::templates::{self, AspectRatio, MotionTemplate};
use crate::engine::{ProjectScope, VideoEngine};
use crate::models::*;
use crate::requests::*;
use crate::responses::*;
use crate::schema::*;

impl VideoEngine {
    /// Returns the caller's recent image-to-video runs without exposing other
    /// project exports. The timeline is the source of template and prompt
    /// metadata, while the export row remains the source of status/output.
    pub async fn list_image_to_video_runs(
        &self,
        scope: &ProjectScope,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<ImageToVideoRunResponse>, diesel::result::Error> {
        let mut conn = self.get_conn()?;
        let project_ids = video_projects::table
            .filter(video_projects::organization_id.eq(Some(scope.organization_id)))
            .filter(video_projects::created_by.eq(Some(scope.user_id)))
            .select(video_projects::id);
        let exports: Vec<VideoExport> = video_exports::table
            .filter(video_exports::project_id.eq_any(project_ids))
            .order(video_exports::created_at.desc())
            .limit(limit)
            .offset(offset)
            .load(&mut conn)?;
        drop(conn);

        let mut runs = Vec::with_capacity(exports.len());
        for export in exports {
            let run = self.get_image_to_video_run(export.id).await?;
            if !run.template_id.is_empty() {
                runs.push(run);
            }
        }
        Ok(runs)
    }

    /// Validates the request, reserves the output slot and queues the run.
    ///
    /// The still image is written only after every check passes, and the
    /// export row only after the image is safely on disk, so a refusal at any
    /// step leaves neither a stray file nor a dangling run.
    pub async fn submit_image_to_video(
        &self,
        scope: &ProjectScope,
        req: &ImageToVideoSubmitRequest,
        image: &ValidatedStillImage,
        cache: Option<&std::sync::Arc<redis::Client>>,
    ) -> Result<ImageToVideoSubmission, ImageToVideoSubmitError> {
        let catalog = templates::catalog();
        let (template, selection) = catalog
            .resolve(
                &req.template_id,
                req.duration_ms,
                req.aspect.as_deref(),
            )
            .map_err(ImageToVideoSubmitError::Template)?;

        let duration_ms = selection.duration_ms;
        let aspect = selection.aspect.label();
        let estimated_micro_usd = templates::usd_to_micros(template.selection_cost_usd(&selection));
        let cap_micro_usd = templates::usd_to_micros(templates::run_cost_cap_usd());
        if estimated_micro_usd > cap_micro_usd {
            return Err(ImageToVideoSubmitError::CostCapExceeded {
                estimated_micro_usd,
                cap_micro_usd,
            });
        }

        let project = self
            .resolve_project(scope, req, template, selection.aspect)
            .await?;
        let export_id = Uuid::new_v4();
        let image_file = self.store_still_image(export_id, image)?;

        let export = VideoExport {
            id: export_id,
            project_id: project.id,
            format: "mp4".to_string(),
            quality: "high".to_string(),
            status: ExportStatus::Pending.to_string(),
            progress: 0,
            output_url: None,
            gbdrive_path: None,
            error_message: None,
            created_at: Utc::now(),
            completed_at: None,
        };

        if let Err(error) = self.insert_export_row(&export) {
            // The run never existed: drop the still image with it so a failed
            // submit leaves nothing behind.
            let _ = std::fs::remove_file(still_image_path(&image_file));
            return Err(error);
        }

        // Project status is cosmetic for the run: the export row is the
        // durable state, so a failure here is logged, never fatal.
        match self.get_conn() {
            Ok(mut conn) => {
                if let Err(e) = diesel::update(video_projects::table.find(project.id))
                    .set(video_projects::status.eq(ProjectStatus::Exporting.to_string()))
                    .execute(&mut conn)
                {
                    log::error!(
                        "image-to-video {export_id} could not mark the project exporting: {e}"
                    );
                }
            }
            Err(e) => log::error!("image-to-video {export_id} could not reach the database: {e}"),
        }

        let tenant = self.resolve_tenant_bot(&project).await;
        let job = ImageToVideoJob {
            export_id,
            project_id: project.id,
            template_id: template.id.clone(),
            prompt: sanitize_prompt(req.prompt.as_deref()),
            duration_ms,
            aspect: aspect.clone(),
            image_file,
            estimated_cost_usd: templates::micros_to_usd(estimated_micro_usd),
            // Both tenant ids come from the verified project that was created
            // or authorized from the caller's scope — never from the request.
            bot_id: Some(tenant.bot_id),
            organization_id: project.organization_id,
        };

        let payload = json!({
            "kind": "image_to_video",
            "template_id": template.id,
            "template_name": template.name,
            "prompt": job.prompt,
            "duration_ms": duration_ms,
            "aspect": aspect,
            "estimated_cost_usd": job.estimated_cost_usd,
            "model": render_model(),
        });
        self.append_timeline(&job, "image_to_video.queued", payload)
            .await;

        let message = ImageToVideoJobMessage::image_to_video(job);
        let queue_payload = match serde_json::to_string(&message) {
            Ok(payload) => payload,
            Err(e) => {
                // Nothing can retry a job that cannot be serialized: fail the
                // run explicitly instead of leaving it pending forever.
                log::error!("image-to-video job serialization failed: {e}");
                self.fail_submission(&message.job, "Could not queue the render job")
                    .await;
                return Err(ImageToVideoSubmitError::Storage(
                    "Could not queue the render job".to_string(),
                ));
            }
        };

        crate::render::submit_render_job(&queue_payload, cache.cloned(), self.db.clone());

        Ok(ImageToVideoSubmission {
            export_id,
            project_id: project.id,
            job: message.job,
        })
    }

    /// Reuses a project the caller owns when given, otherwise creates one
    /// stamped with the caller's verified scope, sized to the template's
    /// output. An existing project is authorized through
    /// [`VideoEngine::load_owned_project`], so a foreign id is refused exactly
    /// like a missing one.
    async fn resolve_project(
        &self,
        scope: &ProjectScope,
        req: &ImageToVideoSubmitRequest,
        template: &MotionTemplate,
        aspect: AspectRatio,
    ) -> Result<VideoProject, ImageToVideoSubmitError> {
        if let Some(project_id) = req.project_id {
            return self
                .load_owned_project(scope, project_id)
                .await
                .map_err(|e| match e {
                    diesel::result::Error::NotFound => {
                        ImageToVideoSubmitError::InvalidRequest("Project not found".to_string())
                    }
                    other => database_error(other),
                });
        }

        let name = req
            .name
            .as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(|n| n.chars().take(120).collect())
            .unwrap_or_else(|| format!("{} clip", template.name));

        let (resolution_width, resolution_height) = template.output_dimensions(aspect);
        self.create_project(
            scope,
            CreateProjectRequest {
                name,
                description: Some(template.description.clone()),
                resolution_width: Some(resolution_width),
                resolution_height: Some(resolution_height),
                fps: Some(template.fps()),
            },
        )
        .await
        .map_err(database_error)
    }

    /// Writes the validated still image under the video upload dir and returns
    /// its sanitized filename. Any failure is sanitized into a `Storage`
    /// error and leaves no partial file behind.
    fn store_still_image(
        &self,
        export_id: Uuid,
        image: &ValidatedStillImage,
    ) -> Result<String, ImageToVideoSubmitError> {
        let upload_dir = crate::render::upload_dir();
        let storage =
            || ImageToVideoSubmitError::Storage("Could not store the still image".to_string());

        if let Err(e) = std::fs::create_dir_all(&upload_dir) {
            log::error!("image-to-video upload dir unavailable: {e}");
            return Err(storage());
        }

        let safe_name = crate::handlers::media::sanitize_filename(&image.filename);
        let filename = format!("i2v_{export_id}_{safe_name}");
        let file_path = still_image_path(&filename);

        // Containment barrier: prove the destination stays inside the upload
        // directory before writing.
        let canon_dir = match std::path::Path::new(&upload_dir).canonicalize() {
            Ok(dir) => dir,
            Err(e) => {
                log::error!("image-to-video upload dir unavailable: {e}");
                return Err(storage());
            }
        };
        let canon_file = std::path::Path::new(&file_path)
            .canonicalize()
            .unwrap_or_else(|_| canon_dir.join(&filename));
        if !canon_file.starts_with(&canon_dir) {
            return Err(ImageToVideoSubmitError::InvalidRequest(
                "Invalid image path".to_string(),
            ));
        }

        if let Err(e) = std::fs::write(&canon_file, &image.bytes) {
            log::error!("image-to-video still image write failed: {e}");
            return Err(storage());
        }

        Ok(filename)
    }

    /// Inserts the pending export row for one image-to-video run.
    fn insert_export_row(&self, export: &VideoExport) -> Result<(), ImageToVideoSubmitError> {
        let mut conn = self.get_conn().map_err(database_error)?;
        diesel::insert_into(video_exports::table)
            .values(export)
            .execute(&mut conn)
            .map_err(database_error)?;
        Ok(())
    }

    /// Marks a just-created run failed when the submit cannot be completed,
    /// so no run is ever left pending without a job behind it.
    async fn fail_submission(&self, job: &ImageToVideoJob, message: &str) {
        log::warn!(
            "image-to-video {} failed at queue: {message}",
            job.export_id
        );

        if let Ok(mut conn) = self.get_conn() {
            let _ = diesel::update(video_exports::table.find(job.export_id))
                .set((
                    video_exports::status.eq("failed"),
                    video_exports::progress.eq(0),
                    video_exports::error_message.eq(Some(message.to_string())),
                    video_exports::completed_at.eq(Some(Utc::now())),
                ))
                .execute(&mut conn);
        }
        let _ = std::fs::remove_file(still_image_path(&job.image_file));

        self.append_timeline(
            job,
            "image_to_video.failed",
            json!({"kind": "image_to_video", "stage": "queue", "error": message}),
        )
        .await;
    }

    /// Appends one frame to the run timeline. A timeline write is
    /// best-effort: the durable progress lives on the export row, and a
    /// timeline failure is logged instead of failing the run.
    pub(crate) async fn append_timeline(
        &self,
        job: &ImageToVideoJob,
        event_type: &str,
        payload: Value,
    ) -> i64 {
        let thread_id = run_thread_id(job.export_id);
        let mut conn = match self.get_conn() {
            Ok(conn) => conn,
            Err(e) => {
                log::error!("run timeline connection failed for {}: {e}", job.export_id);
                return 0;
            }
        };

        let last: Option<i64> = run_events::table
            .filter(run_events::thread_id.eq(&thread_id))
            .select(diesel::dsl::max(run_events::seq))
            .first(&mut conn)
            .unwrap_or(None);
        let seq = last.unwrap_or(0) + 1;

        let insert = diesel::insert_into(run_events::table)
            .values((
                run_events::id.eq(Uuid::new_v4()),
                run_events::v.eq(1_i16),
                run_events::thread_id.eq(&thread_id),
                run_events::run_id.eq(job.export_id.to_string()),
                run_events::parent_run_id.eq(None::<String>),
                run_events::seq.eq(seq),
                run_events::event_type.eq(event_type),
                run_events::event_id.eq(format!("i2v:{}:{seq}", job.export_id)),
                run_events::source.eq("botvideo"),
                run_events::ts.eq(Utc::now()),
                run_events::payload.eq(&payload),
                run_events::bot_id.eq(job.bot_id.unwrap_or(Uuid::nil())),
                run_events::user_id.eq(None::<Uuid>),
                run_events::org_id.eq(job.organization_id),
                run_events::created_at.eq(Utc::now()),
            ))
            .on_conflict(run_events::event_id)
            .do_nothing()
            .execute(&mut conn);

        match insert {
            Ok(_) => seq,
            Err(e) => {
                log::warn!("run timeline append failed for {}: {e}", job.export_id);
                0
            }
        }
    }

    /// Run state: the export row plus the ordered timeline frames that carry
    /// the template, prompt, model, cost and duration.
    pub async fn get_image_to_video_run(
        &self,
        export_id: Uuid,
    ) -> Result<ImageToVideoRunResponse, diesel::result::Error> {
        let export: VideoExport = video_exports::table
            .find(export_id)
            .first(&mut self.get_conn()?)?;
        let project = self.get_project(export.project_id).await?;
        let tenant = self.resolve_tenant_bot(&project).await;

        let mut query = run_events::table
            .filter(run_events::thread_id.eq(run_thread_id(export_id)))
            .select(RunEventFrame::as_select())
            .into_boxed();
        if tenant.bot_id != Uuid::nil() {
            query = query.filter(run_events::bot_id.eq(tenant.bot_id));
        }

        let frames: Vec<RunEventFrame> = query
            .order(run_events::seq.asc())
            .limit(200)
            .load(&mut self.get_conn()?)?;

        Ok(build_run_response(export, frames))
    }

    /// Tenant scope of a project: the bot that owns the run's outputs. A
    /// project created by a bot keeps that bot; an org project falls back to
    /// the org's default bot; anything else is the shared `default` scope.
    pub(crate) async fn resolve_tenant_bot(&self, project: &VideoProject) -> TenantBot {
        let mut conn = match self.get_conn() {
            Ok(conn) => conn,
            Err(e) => {
                log::error!("tenant bot connection failed: {e}");
                return TenantBot {
                    bot_id: Uuid::nil(),
                    bot_name: "default".to_string(),
                };
            }
        };

        if let (Some(creator), Some(org_id)) = (project.created_by, project.organization_id) {
            if let Ok(bot) = bots::table
                .find(creator)
                // The bot must belong to the project's org: a creator id can
                // never resolve a bot from another tenant.
                .filter(bots::org_id.eq(org_id))
                .select(BotNameRow::as_select())
                .first(&mut conn)
            {
                return TenantBot {
                    bot_id: bot.id,
                    bot_name: bot.name,
                };
            }
        }

        if let Some(org_id) = project.organization_id {
            if let Ok(bot) = bots::table
                .filter(bots::org_id.eq(org_id))
                .filter(bots::is_default.eq(true))
                .select(BotNameRow::as_select())
                .first(&mut conn)
            {
                return TenantBot {
                    bot_id: bot.id,
                    bot_name: bot.name,
                };
            }
            if let Ok(bot) = bots::table
                .filter(bots::org_id.eq(org_id))
                .order(bots::created_at.asc())
                .select(BotNameRow::as_select())
                .first(&mut conn)
            {
                return TenantBot {
                    bot_id: bot.id,
                    bot_name: bot.name,
                };
            }
        }

        TenantBot {
            bot_id: Uuid::nil(),
            bot_name: "default".to_string(),
        }
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
