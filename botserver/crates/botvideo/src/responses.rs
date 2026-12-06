use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::models::*;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectResponse {
    pub id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub resolution_width: i32,
    pub resolution_height: i32,
    pub fps: i32,
    pub total_duration_ms: i64,
    pub playhead_ms: i64,
    pub zoom_level: f32,
    pub thumbnail_url: Option<String>,
    pub status: String,
    pub clips_count: usize,
    pub layers_count: usize,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectDetailResponse {
    pub project: ProjectResponse,
    pub clips: Vec<VideoClip>,
    pub layers: Vec<VideoLayer>,
    pub audio_tracks: Vec<VideoAudioTrack>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatEditResponse {
    pub success: bool,
    pub message: String,
    pub commands_executed: Vec<String>,
    pub project: Option<ProjectDetailResponse>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UploadResponse {
    pub file_url: String,
    pub file_name: String,
    pub file_size: u64,
    pub mime_type: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TranscriptionSegment {
    pub start_ms: i64,
    pub end_ms: i64,
    pub text: String,
    pub confidence: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TranscriptionResponse {
    pub segments: Vec<TranscriptionSegment>,
    pub full_text: String,
    pub language: String,
    pub duration_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TTSResponse {
    pub audio_url: String,
    pub duration_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SceneInfo {
    pub start_ms: i64,
    pub end_ms: i64,
    pub thumbnail_url: Option<String>,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SceneDetectionResponse {
    pub scenes: Vec<SceneInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TemplateInfo {
    pub id: String,
    pub name: String,
    pub description: String,
    pub thumbnail_url: String,
    pub duration_ms: i64,
    pub category: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportStatusResponse {
    pub id: Uuid,
    pub status: String,
    pub progress: i32,
    pub output_url: Option<String>,
    pub gbdrive_path: Option<String>,
    pub error_message: Option<String>,
}

/// One catalog entry as the template picker consumes it (#3098). Everything
/// here is catalog data: the picker adds a template by editing the catalog.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MotionTemplateInfo {
    pub id: String,
    pub name: String,
    pub description: String,
    pub thumbnail: String,
    pub category: String,
    pub prompt_pattern: String,
    /// Aspect ratios the template declares, in preference order.
    pub required_aspects: Vec<String>,
    pub default_duration_ms: i64,
    pub min_duration_ms: i64,
    pub max_duration_ms: i64,
    pub fps: i32,
    pub width: i32,
    pub height: i32,
    pub base_cost_usd: f64,
    pub cost_per_second_usd: f64,
}

impl From<&crate::engine::templates::MotionTemplate> for MotionTemplateInfo {
    fn from(template: &crate::engine::templates::MotionTemplate) -> Self {
        Self {
            id: template.id.clone(),
            name: template.name.clone(),
            description: template.description.clone(),
            thumbnail: template.thumbnail.clone(),
            category: template.category.clone(),
            prompt_pattern: template.prompt_pattern.clone(),
            required_aspects: template.required_aspects.clone(),
            default_duration_ms: template.limits.default_duration_ms,
            min_duration_ms: template.limits.min_duration_ms,
            max_duration_ms: template.limits.max_duration_ms,
            fps: template.fps(),
            width: template.output_width(),
            height: template.output_height(),
            base_cost_usd: template.base_cost_usd,
            cost_per_second_usd: template.cost_per_second_usd,
        }
    }
}

/// Immediately after a submit: the pending run and what it will cost.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageToVideoSubmitResponse {
    pub export_id: Uuid,
    pub project_id: Uuid,
    pub template: MotionTemplateInfo,
    pub status: String,
    pub duration_ms: i64,
    /// Aspect the run will render at (`W:H`).
    pub aspect: String,
    pub estimated_cost_usd: f64,
    pub cost_cap_usd: f64,
}

/// One frame of the run timeline (`run_events`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunTimelineEvent {
    pub seq: i64,
    pub event_type: String,
    pub ts: DateTime<Utc>,
    pub payload: serde_json::Value,
}

/// Run state: the export row merged with its timeline frames, so the caller
/// sees progress, the recorded model, cost and duration, and the outputs.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageToVideoRunResponse {
    pub export_id: Uuid,
    pub project_id: Uuid,
    pub template_id: String,
    pub prompt: Option<String>,
    pub status: String,
    pub progress: i32,
    pub duration_ms: i64,
    pub estimated_cost_usd: f64,
    pub cost_usd: Option<f64>,
    pub model: Option<String>,
    pub render_duration_ms: Option<i64>,
    pub output_url: Option<String>,
    pub gbdrive_path: Option<String>,
    pub error_message: Option<String>,
    pub created_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
    pub timeline: Vec<RunTimelineEvent>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackgroundRemovalResponse {
    pub processed_url: String,
    pub duration_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoEnhanceResponse {
    pub enhanced_url: String,
    pub enhancements_applied: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BeatMarker {
    pub time_ms: i64,
    pub strength: f32,
    pub beat_type: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BeatSyncResponse {
    pub beats: Vec<BeatMarker>,
    pub tempo_bpm: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WaveformResponse {
    pub samples: Vec<f32>,
    pub duration_ms: i64,
    pub sample_rate: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RetentionPoint {
    pub percent: f32,
    pub viewers: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeoData {
    pub country: String,
    pub views: i64,
    pub percent: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceBreakdown {
    pub desktop: f32,
    pub mobile: f32,
    pub tablet: f32,
    pub tv: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnalyticsResponse {
    pub views: i64,
    pub unique_viewers: i64,
    pub total_watch_time_ms: i64,
    pub avg_watch_percent: f32,
    pub completions: i64,
    pub shares: i64,
    pub likes: i64,
    pub engagement_score: f32,
    pub viewer_retention: Vec<RetentionPoint>,
    pub top_countries: Vec<GeoData>,
    pub devices: DeviceBreakdown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportProgressEvent {
    pub export_id: Uuid,
    pub project_id: Uuid,
    pub status: String,
    pub progress: i32,
    pub message: Option<String>,
    pub output_url: Option<String>,
    pub gbdrive_path: Option<String>,
}

pub enum ProjectStatus {
    Draft,
    Editing,
    Exporting,
    Published,
    Archived,
}

impl std::fmt::Display for ProjectStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Draft => write!(f, "draft"),
            Self::Editing => write!(f, "editing"),
            Self::Exporting => write!(f, "exporting"),
            Self::Published => write!(f, "published"),
            Self::Archived => write!(f, "archived"),
        }
    }
}

impl From<&str> for ProjectStatus {
    fn from(s: &str) -> Self {
        match s.to_lowercase().as_str() {
            "editing" => Self::Editing,
            "exporting" => Self::Exporting,
            "published" => Self::Published,
            "archived" => Self::Archived,
            _ => Self::Draft,
        }
    }
}

pub enum ExportStatus {
    Pending,
    Processing,
    Completed,
    Failed,
}

impl std::fmt::Display for ExportStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Pending => write!(f, "pending"),
            Self::Processing => write!(f, "processing"),
            Self::Completed => write!(f, "completed"),
            Self::Failed => write!(f, "failed"),
        }
    }
}
