//! Offline unit tests for the image-to-video job envelope, timeline identity
//! and tenant-scoped Drive keys (#3098).

use super::*;
use uuid::Uuid;

fn job(export_id: Uuid) -> ImageToVideoJob {
    ImageToVideoJob {
        export_id,
        project_id: Uuid::new_v4(),
        template_id: "ken-burns-in".to_string(),
        prompt: Some("a quiet street at dawn".to_string()),
        duration_ms: 5000,
        image_file: "i2v_still.png".to_string(),
        estimated_cost_usd: 0.01,
        bot_id: None,
        organization_id: None,
    }
}

#[test]
fn the_queue_envelope_round_trips_with_a_kind_tag() {
    let export_id = Uuid::new_v4();
    let message = ImageToVideoJobMessage::image_to_video(job(export_id));
    assert_eq!(message.kind, "image_to_video");

    let raw = serde_json::to_string(&message).expect("job serializes");
    let back: ImageToVideoJobMessage = serde_json::from_str(&raw).expect("job deserializes");
    assert_eq!(back.kind, "image_to_video");
    assert_eq!(back.job.export_id, export_id);
    assert_eq!(back.job.template_id, "ken-burns-in");
    assert_eq!(back.job.duration_ms, 5000);
    assert_eq!(back.job.image_file, "i2v_still.png");
}

#[test]
fn the_run_thread_is_stable_for_one_export() {
    let export_id = Uuid::new_v4();
    assert_eq!(
        run_thread_id(export_id),
        format!("image-to-video:{export_id}")
    );
    assert_eq!(run_thread_id(export_id), run_thread_id(export_id));
}

#[test]
fn drive_keys_are_scoped_to_the_tenant_bot() {
    assert_eq!(
        gbdrive_video_key("acme", "clip_20261130.mp4"),
        "acme.gbai/acme.gbdrive/videos/clip_20261130.mp4"
    );
    assert_eq!(
        gbdrive_video_key("acme", "clip.mp4"),
        gbdrive_video_key("acme", "clip.mp4")
    );
}

#[test]
fn a_hostile_bot_name_becomes_a_safe_bucket_prefix() {
    assert_eq!(sanitize_bot_name("acme"), "acme");
    assert_eq!(sanitize_bot_name("../other"), "other");
    assert_eq!(sanitize_bot_name("a/b\\c"), "a_b_c");
    assert_eq!(sanitize_bot_name("..."), "default");
    assert_eq!(sanitize_bot_name(""), "default");
}

#[test]
fn an_empty_prompt_is_dropped_and_a_long_one_is_capped() {
    let job = job(Uuid::new_v4());
    assert_eq!(job.prompt.as_deref(), Some("a quiet street at dawn"));

    let long = "x".repeat(900);
    let capped = sanitize_prompt(Some(long.as_str())).expect("prompt kept");
    assert_eq!(capped.chars().count(), 500);

    assert_eq!(sanitize_prompt(Some("   ")), None);
    assert_eq!(sanitize_prompt(None), None);
}

#[test]
fn the_render_model_is_recorded_on_every_run() {
    assert_eq!(render_model(), "ffmpeg");
}

#[test]
fn submit_errors_only_carry_safe_client_text() {
    let unknown = ImageToVideoSubmitError::UnknownTemplate("nope".to_string());
    assert!(unknown.to_string().contains("nope"));

    let capped = ImageToVideoSubmitError::CostCapExceeded {
        estimated_micro_usd: 2_500_000,
        cap_micro_usd: 1_000_000,
    };
    assert_eq!(
        capped.to_string(),
        "Estimated cost $2.50 exceeds the per-run cap $1.00"
    );

    let database = ImageToVideoSubmitError::Database("pg connection reset by peer".to_string());
    assert!(!database.to_string().contains("pg connection"));
    assert_eq!(database, database.clone());
}

#[test]
fn a_run_response_reads_template_cost_and_model_from_the_timeline() {
    let export = crate::models::VideoExport {
        id: Uuid::new_v4(),
        project_id: Uuid::new_v4(),
        format: "mp4".to_string(),
        quality: "high".to_string(),
        status: "completed".to_string(),
        progress: 100,
        output_url: Some("/video/exports/x.mp4".to_string()),
        gbdrive_path: None,
        error_message: None,
        created_at: chrono::Utc::now(),
        completed_at: Some(chrono::Utc::now()),
    };
    let export_id = export.id;

    let frames = vec![
        RunEventFrame {
            seq: 1,
            event_type: "image_to_video.queued".to_string(),
            ts: chrono::Utc::now(),
            payload: serde_json::json!({
                "template_id": "ken-burns-in",
                "prompt": "a quiet street at dawn",
                "duration_ms": 5000,
                "estimated_cost_usd": 0.01,
            }),
        },
        RunEventFrame {
            seq: 2,
            event_type: "image_to_video.progress".to_string(),
            ts: chrono::Utc::now(),
            payload: serde_json::json!({"stage": "render", "progress": 40}),
        },
        RunEventFrame {
            seq: 3,
            event_type: "image_to_video.completed".to_string(),
            ts: chrono::Utc::now(),
            payload: serde_json::json!({
                "template_id": "ken-burns-in",
                "model": "ffmpeg",
                "cost_usd": 0.01,
                "clip_duration_ms": 5000,
                "render_duration_ms": 4200,
                "output_url": "/video/exports/x.mp4",
                "gbdrive_path": "acme.gbai/acme.gbdrive/videos/x.mp4",
            }),
        },
    ];

    let response = build_run_response(export, frames);
    assert_eq!(response.export_id, export_id);
    assert_eq!(response.template_id, "ken-burns-in");
    assert_eq!(response.prompt.as_deref(), Some("a quiet street at dawn"));
    assert_eq!(response.status, "completed");
    assert_eq!(response.duration_ms, 5000);
    assert_eq!(response.estimated_cost_usd, 0.01);
    assert_eq!(response.cost_usd, Some(0.01));
    assert_eq!(response.model.as_deref(), Some("ffmpeg"));
    assert_eq!(response.render_duration_ms, Some(4200));
    assert_eq!(response.timeline.len(), 3);
    assert_eq!(response.timeline[0].event_type, "image_to_video.queued");
}
