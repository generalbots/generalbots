//! Offline unit tests for the image-to-video job envelope, timeline identity
//! and tenant-scoped Drive keys (#3098).

use super::*;
use crate::engine::templates::TemplateRefusal;
use uuid::Uuid;

fn job(export_id: Uuid) -> ImageToVideoJob {
    ImageToVideoJob {
        export_id,
        project_id: Uuid::new_v4(),
        template_id: "ken-burns-in".to_string(),
        prompt: Some("a quiet street at dawn".to_string()),
        duration_ms: 5000,
        aspect: "16:9".to_string(),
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
    let unknown = ImageToVideoSubmitError::from(TemplateRefusal::UnknownTemplate(
        "nope".to_string(),
    ));
    assert_eq!(unknown.to_string(), "Unknown motion template 'nope'");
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
fn every_template_refusal_maps_to_the_submit_vocabulary() {
    let cases = [
        (
            TemplateRefusal::UnknownTemplate("ghost".to_string()),
            "Unknown motion template 'ghost'",
        ),
        (
            TemplateRefusal::DurationOutOfRange {
                requested_ms: 250,
                min_ms: 2000,
                max_ms: 15000,
            },
            "duration_ms 250 is outside the 2000..15000 range of this template",
        ),
        (
            TemplateRefusal::InvalidDuration("duration_ms must be a positive number".to_string()),
            "duration_ms must be a positive number",
        ),
        (
            TemplateRefusal::UnsupportedAspect {
                requested: "4:3".to_string(),
                supported: vec!["16:9".to_string()],
            },
            "aspect '4:3' is not supported by this template (supported: 16:9)",
        ),
        (
            TemplateRefusal::InvalidAspect("aspect 'wide' must be written as W:H".to_string()),
            "aspect 'wide' must be written as W:H",
        ),
    ];

    for (refusal, expected) in cases {
        let error = ImageToVideoSubmitError::from(refusal.clone());
        assert_eq!(error, ImageToVideoSubmitError::Template(refusal));
        assert_eq!(error.to_string(), expected);
    }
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

use crate::engine::templates::{self, MotionTemplate};

/// A tiny template used by the render-command tests.
fn render_template() -> MotionTemplate {
    let raw = r#"[
      {
        "id": "render-probe",
        "name": "Render Probe",
        "description": "",
        "thumbnail": "",
        "category": "",
        "required_aspects": ["16:9", "9:16"],
        "prompt_pattern": "",
        "base_cost_usd": 0.0,
        "cost_per_second_usd": 0.001,
        "motion": {
          "filter": "zoompan=z='min(zoom+0.001,1.1)':x='iw/2-(iw/zoom/2)':y='ih/2-(ih/zoom/2)':d={frames}:s={W}x{H}:fps={fps}",
          "fps": 10,
          "width": 160,
          "height": 90
        },
        "limits": {
          "default_duration_ms": 1000,
          "min_duration_ms": 1000,
          "max_duration_ms": 2000,
          "max_output_width": 320,
          "max_output_height": 320
        }
      }
    ]"#;
    templates::parse_catalog(raw)
        .expect("render probe catalog")
        .templates()[0]
        .clone()
}

#[test]
fn the_render_arguments_reuse_the_guarded_ffmpeg_runner() {
    let template = render_template();
    let aspect = template.default_aspect();
    let args = super::render::render_arguments(
        &template,
        aspect,
        "/tmp/opencode/still.png",
        "/tmp/opencode/clip.mp4",
        1000,
    );

    assert_eq!(args.first().map(String::as_str), Some("-y"));
    assert_eq!(
        args.last().map(String::as_str),
        Some("/tmp/opencode/clip.mp4")
    );
    assert_eq!(
        args[args.len() - 3], "-movflags",
        "faststart must precede the output"
    );
    assert_eq!(args[args.len() - 2], "+faststart");

    // The filter is the catalog recipe sized to the requested aspect.
    let filter_at = args.iter().position(|a| a == "-vf").expect("-vf") + 1;
    assert!(args[filter_at].contains("scale=160:90"));
    assert!(args[filter_at].contains("format=yuv420p"));
    assert!(!args[filter_at].contains("{W}"));

    // Seconds come from the requested duration, not a fixed value.
    let time_at = args.iter().position(|a| a == "-t").expect("-t") + 1;
    assert_eq!(args[time_at], "1.000");
    assert_eq!(
        args[args.iter().position(|a| a == "-r").expect("-r") + 1],
        "10"
    );

    // The guarded builder accepts exactly those arguments (no shell chars in
    // the substituted filter).
    super::render::render_command(
        &template,
        aspect,
        "/tmp/opencode/still.png",
        "/tmp/opencode/clip.mp4",
        1000,
    )
    .expect("the guarded runner accepts the render arguments");
}

#[test]
fn a_recorded_aspect_is_honoured_or_falls_back_to_the_template_default() {
    let template = render_template();
    assert_eq!(
        super::render::job_aspect(&template, "9:16").label(),
        "9:16"
    );
    assert_eq!(
        super::render::job_aspect(&template, "4:3").label(),
        "16:9",
        "an undeclared aspect falls back instead of rendering off-spec"
    );
    assert_eq!(super::render::job_aspect(&template, "").label(), "16:9");
}

/// One 1×1 still image, enough for ffmpeg to run the motion filter.
const ONE_PIXEL_PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53,
    0xde, 0x00, 0x00, 0x00, 0x0c, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xef, 0xa0, 0x00,
    0x00, 0x03, 0xa1, 0x01, 0x60, 0x2f, 0xf4, 0x80, 0x64, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e,
    0x44, 0xae, 0x42, 0x60, 0x82,
];

/// End-to-end render through the same command the worker runs.
///
/// SKIPPED when the `ffmpeg` media binary is unavailable: this dev host has
/// none, so the check runs on CI and on the packaging host, which ship it.
#[test]
fn renders_a_short_clip_when_ffmpeg_is_available() {
    let workspace = std::env::temp_dir().join("gb_i2v_render_3098");
    if let Err(e) = std::fs::create_dir_all(&workspace) {
        println!("SKIPPED: cannot create {}: {e}", workspace.display());
        return;
    }
    let input = workspace.join("still.png");
    let output = workspace.join("clip.mp4");
    if let Err(e) = std::fs::write(&input, ONE_PIXEL_PNG) {
        println!("SKIPPED: cannot write the still image: {e}");
        return;
    }
    let _ = std::fs::remove_file(&output);

    let template = render_template();
    let command = match super::render::render_command(
        &template,
        template.default_aspect(),
        &input.to_string_lossy(),
        &output.to_string_lossy(),
        1000,
    ) {
        Ok(command) => command,
        Err(e) => {
            println!("SKIPPED: guarded runner refused the command: {e}");
            return;
        }
    };

    let result = match command.execute() {
        Ok(result) => result,
        Err(e) => {
            println!("SKIPPED: no media binary available ({e})");
            let _ = std::fs::remove_file(&input);
            return;
        }
    };

    assert!(
        result.status.success(),
        "ffmpeg failed: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    let bytes = std::fs::read(&output).expect("the clip was written");
    assert!(bytes.len() > 1024, "the clip is suspiciously small");
    assert_eq!(&bytes[4..8], b"ftyp", "the clip is not an mp4 container");

    let _ = std::fs::remove_file(&input);
    let _ = std::fs::remove_file(&output);
}

#[test]
fn an_unknown_template_id_is_a_typed_refusal() {
    let catalog = templates::TemplateCatalog::embedded();
    assert_eq!(
        catalog.resolve("nope", None, None),
        Err(TemplateRefusal::UnknownTemplate("nope".to_string()))
    );
}
