use axum::Router;
use botsecurity_core::upload_policy;
use std::sync::Arc;

pub use botlib::db_pool::DbPool;

#[derive(Clone)]
pub struct AppState {
    pub conn: DbPool,
    pub cache: Option<Arc<redis::Client>>,
}

/// Routes of the video editor and export surface.
///
/// Every route that names a project — directly (`projects/:id/...`) or through
/// a child object (clip, layer, audio track, keyframe, export) — resolves the
/// caller from the verified `AuthenticatedUser` extension and authorizes the
/// owning project before it reads, writes or streams (GHSA-rp5g-2pq5-ghh7).
/// The check lives in the handlers because this router is built without the
/// database pool: `AppState` is supplied by the host when the routes are
/// merged, so a per-route layer cannot reach it here.
pub fn configure_video_routes() -> Router<Arc<AppState>> {
    use crate::analytics::{get_analytics_handler, record_view_handler};
    use crate::handlers::ai::*;
    use crate::handlers::audio::*;
    use crate::handlers::cctv::{add_camera, get_analytics_summary, list_alerts, list_cameras, update_alert};
    use crate::handlers::cctv_stream::{get_camera_stream, list_recordings};
    use crate::handlers::clip::*;
    use crate::handlers::export::*;
    use crate::handlers::image_to_video::*;
    use crate::handlers::keyframe::*;
    use crate::handlers::layer::*;
    use crate::handlers::media::*;
    use crate::handlers::project::*;
    use crate::handlers::template::*;
    use crate::websocket::export_progress_websocket;
    use axum::routing::{delete, get, post, put};

    Router::new()
        // CCTV routes (surveillance/monitoring)
        .route("/api/video/cameras", get(list_cameras).post(add_camera))
        .route("/api/video/cameras/:id/stream", get(get_camera_stream))
        .route("/api/video/alerts", get(list_alerts))
        .route("/api/video/alerts/:id", put(update_alert))
        .route("/api/video/detections", get(list_alerts))
        .route("/api/video/recordings", get(list_recordings))
        .route("/api/video/analytics", get(get_analytics_summary))
        .route("/api/video/analytics/counts", get(get_analytics_summary))
        // Timeline editor routes (projects, clips, layers, etc.)
        .route(
            "/api/video/projects",
            get(list_projects).post(create_project),
        )
        .route(
            "/api/video/projects/:id",
            get(get_project).put(update_project).delete(delete_project),
        )
        .route(
            "/api/video/projects/:id/clips",
            get(get_clips).post(add_clip),
        )
        .route("/api/video/clips/:id", put(update_clip).delete(delete_clip))
        .route("/api/video/clips/:id/split", post(split_clip_handler))
        .route(
            "/api/video/projects/:id/layers",
            get(get_layers).post(add_layer),
        )
        .route(
            "/api/video/layers/:id",
            put(update_layer).delete(delete_layer),
        )
        .route(
            "/api/video/projects/:id/audio",
            get(get_audio_tracks).post(add_audio_track),
        )
        .route("/api/video/audio/:id", delete(delete_audio_track))
        .route(
            "/api/video/projects/:id/upload",
            post(upload_media).layer(upload_policy::body_limit(
                upload_policy::UploadClass::VideoMedia,
            )),
        )
        .route("/api/video/projects/:id/preview", get(get_preview_frame))
        .route(
            "/api/video/projects/:id/transcribe",
            post(transcribe_handler),
        )
        .route(
            "/api/video/projects/:id/captions",
            post(generate_captions_handler),
        )
        .route("/api/video/projects/:id/tts", post(tts_handler))
        .route(
            "/api/video/projects/:id/scenes",
            post(detect_scenes_handler),
        )
        .route(
            "/api/video/projects/:id/reframe",
            post(auto_reframe_handler),
        )
        .route(
            "/api/video/projects/:id/remove-background",
            post(remove_background_handler),
        )
        .route(
            "/api/video/projects/:id/enhance",
            post(enhance_video_handler),
        )
        .route("/api/video/projects/:id/beat-sync", post(beat_sync_handler))
        .route(
            "/api/video/projects/:id/waveform",
            post(generate_waveform_handler),
        )
        .route(
            "/api/video/layers/:id/keyframes",
            get(get_keyframes).post(add_keyframe),
        )
        .route("/api/video/keyframes/:id", delete(delete_keyframe))
        .route("/api/video/templates", get(list_templates))
        // Image-to-video motion templates (#3098): catalog, submit, run state
        // and clip download.
        .route("/api/video/motion-templates", get(list_motion_templates))
        .route(
            "/api/video/image-to-video",
            get(list_image_to_video_runs)
                .post(create_image_to_video)
                .layer(upload_policy::body_limit(upload_policy::UploadClass::Image)),
        )
        .route(
            "/api/video/image-to-video/:export_id",
            get(get_image_to_video_run),
        )
        .route(
            "/api/video/exports/:export_id/download",
            get(download_export),
        )
        .route(
            "/api/video/projects/:id/template",
            post(apply_template_handler),
        )
        .route(
            "/api/video/clips/:from_id/transition/:to_id",
            post(add_transition_handler),
        )
        .route("/api/video/projects/:id/chat", post(chat_edit))
        .route("/api/video/projects/:id/export", post(start_export))
        .route("/api/video/exports/:id/status", get(get_export_status))
        .route(
            "/api/video/projects/:id/analytics",
            get(get_analytics_handler),
        )
        .route("/api/video/analytics/view", post(record_view_handler))
        .route("/api/video/ws/export/:id", get(export_progress_websocket))
}
