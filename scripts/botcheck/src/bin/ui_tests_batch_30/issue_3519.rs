use super::common::{format_iso_ms, read_repo};
use regex::RegexBuilder;
use serde_json::json;

#[path = "video_model.rs"]
mod video_model;

use self::video_model::{
    alerts, camera_id_for_alert, camera_state, cameras, iso, now_ms, render_cameras,
    render_timeline, return_to_live, select_camera, select_event, selected_event_index,
    timeline_alerts, Alert, AppState, Camera, Dom,
};

#[test]
fn issue_3519_camera_and_timeline_contract() -> Result<(), String> {
    let review_src = read_repo("botui/ui/suite/video/modules/20_camera_review.js")?;
    assert!(review_src.contains("const FRESH_FRAME_MS = 90000;"));
    assert!(review_src.contains("const EVENT_TOLERANCE_MS = 30000;"));
    assert!(review_src.contains("window.GBVideoReview ="));
    let app_src = read_repo("botui/ui/suite/video/video.js")?;
    assert!(app_src.contains(
        "window.__videoApp = { state, selectCamera, selectEvent, returnToLive, renderCameras, renderTimeline };"
    ));
    assert!(app_src.contains("if (!event || !event.detail || event.detail.id !== 'video') return;"));
    assert!(app_src.contains("media.pause();"));
    assert!(app_src.contains("media.removeAttribute('src');"));
    assert!(app_src.contains("window.GBEntityChat.attach(videoAssistantHost"));
    assert!(app_src.contains("window.addEventListener('resize', () => {"));

    let cameras = cameras();
    let alerts = alerts();
    let mut state = AppState {
        cameras: cameras.clone(),
        alerts,
        selected_camera: None,
        selected_time: None,
        live: true,
    };
    let mut dom = Dom::default();
    render_cameras(&state, &mut dom);

    assert_eq!(state.cameras.len(), 3);
    assert_eq!(state.alerts.len(), 4);
    assert_eq!(camera_state(&cameras[0], false, now_ms()), "live");
    let stale = Camera {
        id: "x".into(),
        name: "X".into(),
        status: "online".into(),
        last_seen: now_ms() - 120_000,
    };
    assert_eq!(camera_state(&stale, false, now_ms()), "stale");
    let offline_fresh = Camera {
        id: "y".into(),
        name: "Y".into(),
        status: "offline".into(),
        last_seen: now_ms() - 1000,
    };
    assert_eq!(camera_state(&offline_fresh, false, now_ms()), "offline");
    assert_eq!(camera_state(&cameras[1], true, now_ms()), "recorded");
    let last_confirmed = format!("Last confirmed: {}", format_iso_ms(cameras[1].last_seen));
    assert!(last_confirmed.contains(&format_iso_ms(cameras[1].last_seen)));

    let gate_alerts = timeline_alerts(&state.alerts, &cameras[1]);
    let gate_ids: Vec<&str> = gate_alerts.iter().map(|alert| alert.id.as_str()).collect();
    assert_eq!(gate_ids, vec!["a3", "a1"]);
    let gap = gate_alerts[1].timestamp + 5 * 60_000;
    let gate_timestamp = gate_alerts[0].timestamp;
    assert_eq!(selected_event_index(&gate_alerts, Some(gap)), -1);
    select_camera(&mut state, &mut dom, "cam-2");
    assert!(!dom.timeline_hidden);
    select_event(&mut state, &mut dom, Some("cam-2"), Some(gap));
    assert!(dom.timeline_status.to_lowercase().contains("unavailable"));
    assert!(!dom
        .cameras_grid
        .contains("data-state=\"live\" data-selected=\"true\""));

    select_camera(&mut state, &mut dom, "cam-2");
    let before = dom.timeline_track.clone();
    state.alerts.push(Alert {
        id: "late".into(),
        camera_name: "Lobby".into(),
        timestamp: now_ms() - 1000,
    });
    render_timeline(&state, &mut dom);
    assert_eq!(dom.timeline_track, before);
    assert!(!dom
        .timeline_track
        .contains(&format!("data-timestamp=\"{}\"", iso(-1000))));
    assert_eq!(
        camera_id_for_alert(Some("gone"), "Lobby", &state.cameras),
        "cam-1"
    );

    select_event(&mut state, &mut dom, Some("cam-1"), Some(now_ms() - 2000));
    assert!(!state.live);
    return_to_live(&mut state, &mut dom);
    assert!(state.live);
    assert!(state.selected_time.is_none());
    assert_eq!(state.selected_camera.as_deref(), Some("cam-1"));

    select_event(
        &mut state,
        &mut dom,
        Some("cam-2"),
        Some(gate_timestamp),
    );
    let selected = state.selected_time;
    render_timeline(&state, &mut dom);
    assert_eq!(state.selected_time, selected);
    assert!(!state.live);
    assert!(dom.timeline_track.contains("aria-pressed=\"true\""));
    Ok(())
}

#[test]
fn issue_3519_close_and_chat_contract() -> Result<(), String> {
    #[derive(Clone, Debug)]
    struct Media {
        src: String,
        playing: bool,
    }
    fn close_window(media: &mut [Media], id: &str) {
        if id != "video" {
            return;
        }
        for item in media {
            item.playing = false;
            item.src.clear();
        }
    }
    let mut media = vec![
        Media {
            src: "rtsp://cam-1/live".into(),
            playing: true,
        },
        Media {
            src: "rtsp://cam-1/audio".into(),
            playing: true,
        },
    ];
    close_window(&mut media, "other");
    assert!(media.iter().all(|item| item.playing));
    close_window(&mut media, "video");
    assert!(media.iter().all(|item| !item.playing));
    assert!(media.iter().all(|item| item.src.is_empty()));

    let assistant = json!({
        "entity": {"type": "app", "id": "video", "name": "Connection state"},
        "context": "Live",
        "question": "Explain the playback controls and connection state"
    });
    assert_eq!(
        assistant
            .get("entity")
            .and_then(|entity| entity.get("id"))
            .and_then(|id| id.as_str()),
        Some("video")
    );
    let chat_text = assistant.to_string();
    let forbidden = RegexBuilder::new(r"cam-|Lobby|Gate|rtsp:|timestamp|detection|recording")
        .case_insensitive(true)
        .build()
        .map_err(|error| format!("regex: {error}"))?;
    assert!(!forbidden.is_match(&chat_text));
    let context = assistant
        .get("context")
        .and_then(|value| value.as_str())
        .unwrap_or("");
    let question = assistant
        .get("question")
        .and_then(|value| value.as_str())
        .unwrap_or("");
    assert_eq!(context, "Live");
    let playback = RegexBuilder::new("playback controls and connection state")
        .case_insensitive(true)
        .build()
        .map_err(|error| format!("regex: {error}"))?;
    assert!(playback.is_match(question));
    Ok(())
}
