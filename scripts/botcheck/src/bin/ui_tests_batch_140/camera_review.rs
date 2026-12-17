//! Port of `botui/ui/suite/video/tests/3519_camera_review_test.js`.
const FRESH_FRAME_MS: i64 = 90_000;
const EVENT_TOLERANCE_MS: i64 = 30_000;
const NOW_MS: i64 = 0;
#[derive(Clone, Debug)]
struct Camera {
    id: &'static str,
    name: &'static str,
    status: &'static str,
    last_seen_at: i64,
    recording: bool,
}
#[derive(Clone, Debug)]
struct Alert {
    id: &'static str,
    camera_id: Option<&'static str>,
    camera_name: &'static str,
    event_type: &'static str,
    timestamp: i64,
}
#[derive(Clone, Debug)]
struct ReviewState {
    cameras: Vec<Camera>,
    alerts: Vec<Alert>,
    selected_camera: Option<String>,
    selected_time: Option<i64>,
    live: bool,
}
impl ReviewState {
    fn select_camera(&mut self, camera_id: &str) {
        if camera_id.is_empty() {
            return;
        }
        self.selected_camera = Some(camera_id.to_string());
        self.selected_time = None;
        self.live = true;
    }
    fn select_event(&mut self, camera_id: &str, timestamp: Option<i64>) {
        if !camera_id.is_empty() {
            self.selected_camera = Some(camera_id.to_string());
        }
        if self.selected_camera.is_none() {
            return;
        }
        self.selected_time = timestamp;
        self.live = false;
    }
    fn return_to_live(&mut self) {
        self.live = true;
        self.selected_time = None;
    }
}
fn cameras() -> Vec<Camera> {
    vec![
        Camera {
            id: "cam-1",
            name: "Lobby",
            status: "online",
            last_seen_at: -1_000,
            recording: false,
        },
        Camera {
            id: "cam-2",
            name: "Gate",
            status: "offline",
            last_seen_at: -3_600_000,
            recording: false,
        },
        Camera {
            id: "cam-3",
            name: "Yard",
            status: "offline",
            last_seen_at: -3_600_000,
            recording: false,
        },
    ]
}
fn alerts() -> Vec<Alert> {
    vec![
        Alert {
            id: "a1",
            camera_id: None,
            camera_name: "Gate",
            event_type: "motion",
            timestamp: -10 * 60_000,
        },
        Alert {
            id: "a2",
            camera_id: None,
            camera_name: "Lobby",
            event_type: "person",
            timestamp: -5_000,
        },
        Alert {
            id: "a3",
            camera_id: None,
            camera_name: "Gate",
            event_type: "person",
            timestamp: -20 * 60_000,
        },
        Alert {
            id: "a4",
            camera_id: None,
            camera_name: "Lobby",
            event_type: "motion",
            timestamp: -2 * 60_000,
        },
    ]
}
fn has_fresh_frame(cam: &Camera, now: i64) -> bool {
    now - cam.last_seen_at < FRESH_FRAME_MS
}
fn has_recording_flag(cam: &Camera) -> bool {
    cam.recording
}
fn camera_state(cam: &Camera, has_events: bool, now: i64) -> &'static str {
    let status = cam.status.to_lowercase();
    let recording = has_recording_flag(cam) || has_events;
    if status != "offline" && has_fresh_frame(cam, now) {
        return "live";
    }
    if status == "online" {
        return "stale";
    }
    if recording {
        "recorded"
    } else {
        "offline"
    }
}
fn state_label(kind: &str) -> &'static str {
    match kind {
        "live" => "Live",
        "recorded" => "Recorded",
        "offline" => "Offline",
        "stale" => "Stale",
        other => other,
    }
}
fn same_camera(alert: &Alert, camera: &Camera) -> bool {
    let camera_id = camera.id;
    if let Some(alert_id) = alert.camera_id {
        if !alert_id.is_empty() && !camera_id.is_empty() {
            return alert_id == camera_id;
        }
    }
    !alert.camera_name.is_empty() && alert.camera_name == camera.name
}
fn timeline_alerts<'a>(all: &'a [Alert], camera: &Camera) -> Vec<&'a Alert> {
    let mut matched: Vec<&Alert> = all
        .iter()
        .filter(|alert| same_camera(alert, camera))
        .collect();
    matched.sort_by_key(|alert| alert.timestamp);
    matched
}
fn selected_event_index(alerts: &[&Alert], time: Option<i64>) -> i32 {
    let Some(target) = time else {
        return -1;
    };
    let mut best = i64::MAX;
    let mut index: i32 = -1;
    for (position, alert) in alerts.iter().enumerate() {
        let distance = (alert.timestamp - target).abs();
        if distance < best {
            best = distance;
            index = position as i32;
        }
    }
    if best <= EVENT_TOLERANCE_MS {
        index
    } else {
        -1
    }
}
fn camera_id_for_alert(
    camera_id: &str,
    camera_name: &str,
    cameras: &[Camera],
) -> String {
    if !camera_id.is_empty() {
        if let Some(known) = cameras.iter().find(|cam| cam.id == camera_id) {
            return known.id.to_string();
        }
    }
    cameras
        .iter()
        .find(|cam| cam.name == camera_name)
        .map(|cam| cam.id.to_string())
        .unwrap_or_default()
}
fn is_reviewing(state: &ReviewState, camera_id: &str) -> bool {
    !state.live
        && state.selected_time.is_some()
        && state
            .selected_camera
            .as_deref()
            .map(|selected| selected == camera_id)
            .unwrap_or(false)
}
fn review_kind(cam: &Camera, has_events: bool, state: &ReviewState, now: i64) -> &'static str {
    if is_reviewing(state, cam.id) {
        return "recorded";
    }
    camera_state(cam, has_events, now)
}
fn format_time(timestamp: i64, now: i64) -> String {
    let diff_min = (now - timestamp) / 60_000;
    if diff_min < 1 {
        return "now".to_string();
    }
    if diff_min < 60 {
        return format!("{diff_min} min ago");
    }
    let diff_h = diff_min / 60;
    if diff_h < 24 {
        return format!("{diff_h} h ago");
    }
    format!("{}", timestamp)
}
fn render_cameras(state: &ReviewState, now: i64) -> String {
    let mut html = String::new();
    for cam in &state.cameras {
        let has_events = !timeline_alerts(&state.alerts, cam).is_empty();
        let kind = review_kind(cam, has_events, state, now);
        let selected = state.selected_camera.as_deref() == Some(cam.id);
        let preview = if is_reviewing(state, cam.id) {
            let time = state.selected_time.map(|at| format_time(at, now)).unwrap_or_default();
            format!("Selected event at {time}")
        } else {
            state_label(kind).to_string()
        };
        html.push_str(&format!(
            "<div class=\"camera-card camera-{kind}\" data-id=\"{}\" data-state=\"{kind}\" \
             data-selected=\"{selected}\" aria-pressed=\"{selected}\" role=\"button\">\
             <div class=\"camera-preview\"><span>{preview}</span></div>\
             <span class=\"camera-name\">{}</span></div>",
            cam.id, cam.name
        ));
    }
    html
}
fn render_timeline(state: &ReviewState, now: i64) -> (String, String, bool) {
    let Some(selected) = state.selected_camera.as_deref() else {
        return (String::new(), String::new(), true);
    };
    let camera = state.cameras.iter().find(|cam| cam.id == selected);
    let timeline = match camera {
        Some(cam) => timeline_alerts(&state.alerts, cam),
        None => Vec::new(),
    };
    let kind = match camera {
        Some(cam) => review_kind(cam, !timeline.is_empty(), state, now),
        None => "offline",
    };
    if timeline.is_empty() {
        let status = if state.selected_time.is_some() {
            "Recorded playback is unavailable for this time."
        } else {
            "No events recorded for this camera."
        };
        return (
            "<div class=\"video-timeline-empty\">No events recorded for this camera.</div>"
                .to_string(),
            status.to_string(),
            false,
        );
    }
    let selected_index = selected_event_index(&timeline, state.selected_time);
    let mut track = String::new();
    for (index, alert) in timeline.iter().enumerate() {
        let selected = index as i32 == selected_index;
        let class = if selected {
            "video-timeline-event selected"
        } else {
            "video-timeline-event"
        };
        track.push_str(&format!(
            "<button type=\"button\" class=\"{class}\" data-timestamp=\"{}\" \
             aria-pressed=\"{selected}\"><span class=\"video-timeline-dot\"></span></button>",
            alert.timestamp
        ));
    }
    let status = if selected_index >= 0 {
        format!(
            "Selected event at {}",
            format_time(timeline[selected_index as usize].timestamp, now)
        )
    } else if state.selected_time.is_some() {
        "Recorded playback is unavailable for this time.".to_string()
    } else if kind == "live" {
        "Showing the live edge. Choose an event to review the recording.".to_string()
    } else {
        "Showing recorded events for this camera.".to_string()
    };
    (track, status, false)
}
fn render_alerts(all: &[Alert]) -> String {
    let mut html = String::new();
    for alert in all {
        html.push_str(&format!(
            "<div class=\"alert-item\" data-camera-id=\"{}\" data-camera-name=\"{}\" \
             data-time=\"{}\"><div class=\"alert-type\">{}</div></div>",
            alert.camera_id.unwrap_or(""),
            alert.camera_name,
            alert.timestamp,
            alert.event_type
        ));
    }
    html
}
#[test]
fn camera_state_and_alert_matching_follow_review_rules() {
    let cams = cameras();
    let all_alerts = alerts();
    assert_eq!(camera_state(&cams[0], false, NOW_MS), "live");
    let stale = Camera {
        status: "online",
        last_seen_at: -3_600_000,
        ..cams[0].clone()
    };
    assert_eq!(camera_state(&stale, false, NOW_MS), "stale");
    let offline_fresh = Camera {
        status: "offline",
        last_seen_at: NOW_MS,
        recording: false,
        ..cams[1].clone()
    };
    assert_eq!(camera_state(&offline_fresh, false, NOW_MS), "offline");
    assert_eq!(camera_state(&cams[1], true, NOW_MS), "recorded");
    let gate_ids: Vec<&str> = timeline_alerts(&all_alerts, &cams[1])
        .iter()
        .map(|alert| alert.id)
        .collect();
    assert_eq!(gate_ids, vec!["a3", "a1"]);
    assert!(timeline_alerts(&all_alerts, &cams[2]).is_empty());
    let gate_alerts = timeline_alerts(&all_alerts, &cams[1]);
    let a1 = all_alerts.iter().find(|alert| alert.id == "a1");
    let a1_time = match a1 {
        Some(alert) => alert.timestamp,
        None => -10 * 60_000,
    };
    assert_eq!(selected_event_index(&gate_alerts, Some(a1_time)), 1);
    assert_eq!(
        selected_event_index(&gate_alerts, Some(a1_time + 40_000)),
        -1
    );
    assert_eq!(
        camera_id_for_alert("", "Gate", &cams),
        "cam-2"
    );
    assert_eq!(
        camera_id_for_alert("gone", "Lobby", &cams),
        "cam-1"
    );
    let mut with_id = all_alerts[0].clone();
    with_id.camera_id = Some("cam-1");
    assert!(same_camera(&with_id, &cams[0]));
    assert!(!same_camera(&with_id, &cams[1]));
}
#[test]
fn selecting_cameras_and_events_renders_live_and_recorded_states() {
    let cams = cameras();
    let all_alerts = alerts();
    let mut state = ReviewState {
        cameras: cams.clone(),
        alerts: all_alerts.clone(),
        selected_camera: None,
        selected_time: None,
        live: true,
    };
    state.select_camera("cam-1");
    assert!(state.live, "opening a camera keeps the live edge");
    assert_eq!(state.selected_time, None, "opening a camera selects no event");
    let grid = render_cameras(&state, NOW_MS);
    assert!(grid.contains(
        "class=\"camera-card camera-live\" data-id=\"cam-1\" data-state=\"live\" data-selected=\"true\""
    ));
    let (_, status, hidden) = render_timeline(&state, NOW_MS);
    assert!(!hidden);
    assert!(status.contains("live edge"));
    let a4_time = all_alerts
        .iter()
        .find(|alert| alert.id == "a4")
        .map(|alert| alert.timestamp)
        .unwrap_or(-120_000);
    state.select_event("cam-1", Some(a4_time));
    assert!(!state.live, "choosing an event leaves the live edge");
    let grid = render_cameras(&state, NOW_MS);
    assert!(grid.contains(
        "class=\"camera-card camera-recorded\" data-id=\"cam-1\" data-state=\"recorded\" data-selected=\"true\""
    ));
    assert!(grid.contains("Selected event at"));
    let (track, status, _) = render_timeline(&state, NOW_MS);
    assert!(status.contains("Selected event at"));
    assert!(!status.contains("{time}"));
    assert!(track.contains("aria-pressed=\"true\""));
    assert!(track.contains(" selected"));
    state.return_to_live();
    assert_eq!(state.selected_camera.as_deref(), Some("cam-1"));
    assert_eq!(state.selected_time, None);
    let grid = render_cameras(&state, NOW_MS);
    assert!(grid.contains(
        "class=\"camera-card camera-live\" data-id=\"cam-1\" data-state=\"live\" data-selected=\"true\""
    ));
    state.select_camera("cam-2");
    let grid = render_cameras(&state, NOW_MS);
    assert!(grid.contains(
        "class=\"camera-card camera-recorded\" data-id=\"cam-2\" data-state=\"recorded\""
    ));
    let (_, status, _) = render_timeline(&state, NOW_MS);
    assert!(status.contains("recorded events"));
    state.select_camera("cam-3");
    let (track, status, _) = render_timeline(&state, NOW_MS);
    assert!(status.contains("No events recorded"));
    assert!(!status.contains("playback unavailable"));
    assert!(track.contains("video-timeline-empty"));
    let rendered_alerts = render_alerts(&all_alerts);
    assert!(rendered_alerts.contains("data-camera-name=\"Gate\""));
    assert!(rendered_alerts.contains("person"));
    assert_eq!(state_label("live"), "Live");
    assert_eq!(state_label("recorded"), "Recorded");
    assert_eq!(state_label("stale"), "Stale");
    assert_eq!(state_label("offline"), "Offline");
    let a3_time = all_alerts
        .iter()
        .find(|alert| alert.id == "a3")
        .map(|alert| alert.timestamp)
        .unwrap_or(-1_200_000);
    assert!(a3_time < a1_time(), "fixture keeps alert ordering meaningful");
}
fn a1_time() -> i64 {
    -10 * 60_000
}
