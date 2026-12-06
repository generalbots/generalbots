//! Types and pure helpers for image-to-video render runs (#3098): the queue
//! envelope, the submit error vocabulary, the run timeline frame and the
//! tenant-scoped Drive key. Kept free of engine and HTTP concerns so the
//! submit/render logic and the handlers stay small.

use chrono::{DateTime, Utc};
use diesel::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::engine::templates::{self, TemplateRefusal};
use crate::models::VideoExport;
use crate::responses::*;

/// Redis queue every render job (timeline export or image-to-video) goes to.
pub const RENDER_QUEUE: &str = "video:export:queue";

/// Prefix of the `run_events` thread that carries one run's timeline.
pub fn run_thread_id(export_id: Uuid) -> String {
    format!("image-to-video:{export_id}")
}

/// One queued render job, carried both in the queue payload and on the
/// `run_events` timeline.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageToVideoJob {
    pub export_id: Uuid,
    pub project_id: Uuid,
    pub template_id: String,
    pub prompt: Option<String>,
    pub duration_ms: i64,
    /// Aspect selected for the run (`W:H`); empty for a job queued before the
    /// template declared aspects, which falls back to the template default.
    #[serde(default)]
    pub aspect: String,
    /// Sanitized filename of the validated still image inside the upload dir.
    pub image_file: String,
    pub estimated_cost_usd: f64,
    pub bot_id: Option<Uuid>,
    pub organization_id: Option<Uuid>,
}

/// Queue envelope: the `kind` tag selects the render path in the runner.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageToVideoJobMessage {
    pub kind: String,
    #[serde(flatten)]
    pub job: ImageToVideoJob,
}

impl ImageToVideoJobMessage {
    pub fn image_to_video(job: ImageToVideoJob) -> Self {
        Self {
            kind: "image_to_video".to_string(),
            job,
        }
    }
}

/// A still image that passed the shared upload policy, before it is written
/// anywhere. Validation happens first so a rejected image leaves no file.
#[derive(Debug, Clone)]
pub struct ValidatedStillImage {
    pub filename: String,
    pub mime: String,
    pub bytes: Vec<u8>,
}

/// Everything a caller needs after a successful submit: the pending run and
/// the job the queue message drives.
#[derive(Debug, Clone)]
pub struct ImageToVideoSubmission {
    pub export_id: Uuid,
    pub project_id: Uuid,
    pub job: ImageToVideoJob,
}

/// Why a submit was refused. Every variant carries only safe, user-facing
/// text; internal detail is logged, never returned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImageToVideoSubmitError {
    /// The catalog refused the template id, duration or aspect.
    Template(TemplateRefusal),
    InvalidRequest(String),
    CostCapExceeded {
        estimated_micro_usd: i64,
        cap_micro_usd: i64,
    },
    Storage(String),
    Database(String),
}

impl From<TemplateRefusal> for ImageToVideoSubmitError {
    fn from(refusal: TemplateRefusal) -> Self {
        Self::Template(refusal)
    }
}

impl std::fmt::Display for ImageToVideoSubmitError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Template(refusal) => write!(f, "{refusal}"),
            Self::InvalidRequest(message) => write!(f, "{message}"),
            Self::CostCapExceeded {
                estimated_micro_usd,
                cap_micro_usd,
            } => write!(
                f,
                "Estimated cost ${:.2} exceeds the per-run cap ${:.2}",
                templates::micros_to_usd(*estimated_micro_usd),
                templates::micros_to_usd(*cap_micro_usd)
            ),
            Self::Storage(message) => write!(f, "{message}"),
            Self::Database(_) => write!(f, "Could not persist the render run"),
        }
    }
}

impl std::error::Error for ImageToVideoSubmitError {}

/// One frame of the run timeline, as stored in `run_events`.
#[derive(Debug, Clone, Queryable, Selectable)]
#[diesel(table_name = botschema::run_events)]
pub struct RunEventFrame {
    pub seq: i64,
    pub event_type: String,
    pub ts: DateTime<Utc>,
    pub payload: Value,
}

/// Bot identity a run's outputs belong to: the Drive tenant scope.
#[derive(Debug, Clone)]
pub struct TenantBot {
    pub bot_id: Uuid,
    pub bot_name: String,
}

#[derive(Debug, Clone, Queryable, Selectable)]
#[diesel(table_name = botschema::bots)]
pub(crate) struct BotNameRow {
    pub(crate) id: Uuid,
    pub(crate) name: String,
}

/// Tenant-scoped Drive key for a rendered clip.
pub fn gbdrive_video_key(bot_name: &str, filename: &str) -> String {
    format!(
        "{bot}.gbai/{bot}.gbdrive/videos/{filename}",
        bot = sanitize_bot_name(bot_name)
    )
}

/// Reduces a bot name to the characters a Drive bucket prefix may use.
pub fn sanitize_bot_name(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches('_').to_string();
    if trimmed.is_empty() {
        "default".to_string()
    } else {
        trimmed
    }
}

/// Model name recorded on every completed run.
pub fn render_model() -> String {
    "ffmpeg".to_string()
}

/// Filesystem path of a stored still image.
pub fn still_image_path(filename: &str) -> String {
    format!("{}/{filename}", crate::render::upload_dir())
}

/// Trims and length-caps the optional prompt; an empty prompt is no prompt.
pub fn sanitize_prompt(raw: Option<&str>) -> Option<String> {
    raw.map(str::trim)
        .filter(|p| !p.is_empty())
        .map(|p| p.chars().take(500).collect())
}

/// Logs the detail and returns the sanitized submit error for it.
pub fn database_error(error: diesel::result::Error) -> ImageToVideoSubmitError {
    log::error!("image-to-video database step failed: {error}");
    ImageToVideoSubmitError::Database(error.to_string())
}

/// Merges the export row with its timeline frames into the run response.
pub fn build_run_response(
    export: VideoExport,
    frames: Vec<RunEventFrame>,
) -> ImageToVideoRunResponse {
    let mut template_id = String::new();
    let mut prompt: Option<String> = None;
    let mut estimated_cost_usd = 0.0;
    let mut cost_usd: Option<f64> = None;
    let mut model: Option<String> = None;
    let mut render_duration_ms: Option<i64> = None;
    let mut clip_duration_ms: Option<i64> = None;
    let mut output_url = export.output_url.clone();
    let mut gbdrive_path = export.gbdrive_path.clone();

    for frame in &frames {
        match frame.event_type.as_str() {
            "image_to_video.queued" => {
                template_id = string_field(&frame.payload, "template_id");
                prompt = optional_string_field(&frame.payload, "prompt");
                estimated_cost_usd = number_field(&frame.payload, "estimated_cost_usd");
                clip_duration_ms = Some(integer_field(&frame.payload, "duration_ms"));
            }
            "image_to_video.completed" => {
                cost_usd = Some(number_field(&frame.payload, "cost_usd"));
                model = optional_string_field(&frame.payload, "model");
                render_duration_ms = Some(integer_field(&frame.payload, "render_duration_ms"));
                output_url = optional_string_field(&frame.payload, "output_url").or(output_url);
                gbdrive_path =
                    optional_string_field(&frame.payload, "gbdrive_path").or(gbdrive_path);
            }
            _ => {}
        }
    }

    let duration_ms = clip_duration_ms.unwrap_or(0);
    ImageToVideoRunResponse {
        export_id: export.id,
        project_id: export.project_id,
        template_id,
        prompt,
        status: export.status,
        progress: export.progress,
        duration_ms,
        estimated_cost_usd,
        cost_usd,
        model,
        render_duration_ms,
        output_url,
        gbdrive_path,
        error_message: export.error_message,
        created_at: export.created_at,
        completed_at: export.completed_at,
        timeline: frames
            .into_iter()
            .map(|frame| RunTimelineEvent {
                seq: frame.seq,
                event_type: frame.event_type,
                ts: frame.ts,
                payload: frame.payload,
            })
            .collect(),
    }
}

fn string_field(payload: &Value, key: &str) -> String {
    payload
        .get(key)
        .and_then(|v| v.as_str())
        .unwrap_or_else(Default::default)
        .to_string()
}

fn optional_string_field(payload: &Value, key: &str) -> Option<String> {
    payload
        .get(key)
        .and_then(|v| v.as_str())
        .map(str::to_string)
}

fn number_field(payload: &Value, key: &str) -> f64 {
    payload.get(key).and_then(|v| v.as_f64()).unwrap_or(0.0)
}

fn integer_field(payload: &Value, key: &str) -> i64 {
    payload.get(key).and_then(|v| v.as_i64()).unwrap_or(0)
}
