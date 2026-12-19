use crate::business::batch_30::batch_common::common::{days_from_civil, esc_html, format_iso_ms};

pub const FRESH_FRAME_MS: i64 = 90_000;
pub const EVENT_TOLERANCE_MS: i64 = 30_000;

pub fn now_ms() -> i64 {
    days_from_civil(2026, 12, 14) * 86_400_000 + 12 * 3_600_000
}

pub fn iso(offset_ms: i64) -> String {
    format_iso_ms(now_ms() + offset_ms)
}

#[derive(Clone, Debug)]
pub struct Camera {
    pub id: String,
    pub name: String,
    pub status: String,
    pub last_seen: i64,
}

#[derive(Clone, Debug)]
pub struct Alert {
    pub id: String,
    pub camera_name: String,
    pub timestamp: i64,
}

pub fn cameras() -> Vec<Camera> {
    vec![
        Camera {
            id: "cam-1".into(),
            name: "Lobby".into(),
            status: "online".into(),
            last_seen: now_ms() - 1000,
        },
        Camera {
            id: "cam-2".into(),
            name: "Gate".into(),
            status: "offline".into(),
            last_seen: now_ms() - 3_600_000,
        },
        Camera {
            id: "cam-3".into(),
            name: "Yard".into(),
            status: "offline".into(),
            last_seen: now_ms() - 3_600_000,
        },
    ]
}

pub fn alerts() -> Vec<Alert> {
    vec![
        Alert {
            id: "a3".into(),
            camera_name: "Gate".into(),
            timestamp: now_ms() - 20 * 60_000,
        },
        Alert {
            id: "a1".into(),
            camera_name: "Gate".into(),
            timestamp: now_ms() - 10 * 60_000,
        },
        Alert {
            id: "a2".into(),
            camera_name: "Lobby".into(),
            timestamp: now_ms() - 5000,
        },
        Alert {
            id: "a4".into(),
            camera_name: "Lobby".into(),
            timestamp: now_ms() - 2 * 60_000,
        },
    ]
}

pub fn camera_state(camera: &Camera, has_events: bool, now: i64) -> &'static str {
    let status = camera.status.to_lowercase();
    let fresh = now - camera.last_seen < FRESH_FRAME_MS;
    let recording = has_events;
    if status != "offline" && fresh {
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
        _ => "",
    }
}

fn same_camera(alert: &Alert, camera: &Camera) -> bool {
    alert.camera_name == camera.name
}

pub fn timeline_alerts<'a>(alerts: &'a [Alert], camera: &Camera) -> Vec<&'a Alert> {
    let mut matched: Vec<&Alert> = alerts.iter().filter(|a| same_camera(a, camera)).collect();
    matched.sort_by_key(|alert| alert.timestamp);
    matched
}

fn is_reviewing(state: &AppState, camera_id: &str) -> bool {
    !state.live
        && state.selected_time.is_some()
        && state
            .selected_camera
            .as_deref()
            .is_some_and(|selected| selected == camera_id)
}

fn review_kind(camera: &Camera, has_events: bool, state: &AppState) -> &'static str {
    if is_reviewing(state, &camera.id) {
        return "recorded";
    }
    camera_state(camera, has_events, now_ms())
}

pub fn selected_event_index(alerts: &[&Alert], time: Option<i64>) -> i32 {
    let Some(target) = time else {
        return -1;
    };
    if target == 0 {
        return -1;
    }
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

pub fn camera_id_for_alert(
    camera_id: Option<&str>,
    camera_name: &str,
    cameras: &[Camera],
) -> String {
    if let Some(id) = camera_id {
        if !id.is_empty() {
            if let Some(known) = cameras.iter().find(|camera| camera.id == id) {
                return known.id.clone();
            }
        }
    }
    cameras
        .iter()
        .find(|camera| camera.name == camera_name)
        .map(|camera| camera.id.clone())
        .unwrap_or_default()
}

#[derive(Clone, Debug)]
pub struct AppState {
    pub cameras: Vec<Camera>,
    pub alerts: Vec<Alert>,
    pub selected_camera: Option<String>,
    pub selected_time: Option<i64>,
    pub live: bool,
}

#[derive(Default, Debug)]
pub struct Dom {
    pub cameras_grid: String,
    pub timeline_track: String,
    pub timeline_status: String,
    pub timeline_hidden: bool,
}

pub fn render_cameras(state: &AppState, dom: &mut Dom) {
    dom.cameras_grid = state
        .cameras
        .iter()
        .map(|camera| {
            let has_events = !timeline_alerts(&state.alerts, camera).is_empty();
            let kind = review_kind(camera, has_events, state);
            let selected = state
                .selected_camera
                .as_deref()
                .is_some_and(|id| id == camera.id);
            let selected_text = if selected { "true" } else { "false" };
            let preview = if is_reviewing(state, &camera.id) {
                format!(
                    "Selected event at {}",
                    state
                        .selected_time
                        .map(format_iso_ms)
                        .unwrap_or_else(|| "-".into())
                )
            } else {
                state_label(kind).to_string()
            };
            format!(
                r#"<div class="camera-card camera-{kind}" data-id="{}" data-state="{kind}" data-selected="{selected_text}" aria-pressed="{selected_text}" tabindex="0" role="button"><div class="camera-preview"><span>{}</span><span>{}</span></div><div class="camera-confirmed">Last confirmed: {}</div></div>"#,
                esc_html(&camera.id),
                esc_html(state_label(kind)),
                esc_html(&preview),
                esc_html(&format_iso_ms(camera.last_seen)),
            )
        })
        .collect();
}

pub fn render_timeline(state: &AppState, dom: &mut Dom) {
    let Some(selected) = state.selected_camera.as_deref() else {
        dom.timeline_hidden = true;
        return;
    };
    let camera = state
        .cameras
        .iter()
        .find(|camera| camera.id == selected);
    dom.timeline_hidden = false;
    let alerts = camera
        .map(|camera| timeline_alerts(&state.alerts, camera))
        .unwrap_or_default();
    let kind = camera
        .map(|camera| review_kind(camera, !alerts.is_empty(), state))
        .unwrap_or("offline");
    if alerts.is_empty() {
        dom.timeline_track =
            "<div class=\"video-timeline-empty\">No events recorded for this camera.</div>".into();
        dom.timeline_status = if state.selected_time.is_some() {
            "Recorded playback is unavailable for this time.".into()
        } else {
            "No events recorded for this camera.".into()
        };
        return;
    }
    let start = alerts[0].timestamp;
    let end = alerts[alerts.len() - 1].timestamp;
    let span = (end - start).max(1);
    let selected_index = selected_event_index(&alerts, state.selected_time);
    let mut markers = String::new();
    for (index, alert) in alerts.iter().enumerate() {
        let left = ((alert.timestamp - start) as f64 / span as f64 * 100.0).round() as i64;
        let selected_marker = index as i32 == selected_index;
        markers.push_str(&format!(
            r#"<button type="button" class="video-timeline-event{}" style="left:{}%" data-timestamp="{}" aria-pressed="{}" title="{}"><span class="video-timeline-dot"></span></button>"#,
            if selected_marker { " selected" } else { "" },
            left,
            esc_html(&format_iso_ms(alert.timestamp)),
            if selected_marker { "true" } else { "false" },
            esc_html(&format_iso_ms(alert.timestamp)),
        ));
    }
    dom.timeline_track = markers;
    if selected_index >= 0 {
        dom.timeline_status = format!(
            "Selected event at {}",
            format_iso_ms(alerts[selected_index as usize].timestamp)
        );
    } else if state.selected_time.is_some() {
        dom.timeline_status = "Recorded playback is unavailable for this time.".into();
    } else if kind == "live" {
        dom.timeline_status =
            "Showing the live edge. Choose an event to review the recording.".into();
    } else {
        dom.timeline_status = "Showing recorded events for this camera.".into();
    }
}

pub fn select_camera(state: &mut AppState, dom: &mut Dom, camera_id: &str) {
    if camera_id.is_empty() {
        return;
    }
    state.selected_camera = Some(camera_id.to_string());
    state.selected_time = None;
    state.live = true;
    render_cameras(state, dom);
    render_timeline(state, dom);
}

pub fn select_event(
    state: &mut AppState,
    dom: &mut Dom,
    camera_id: Option<&str>,
    timestamp: Option<i64>,
) {
    if let Some(camera_id) = camera_id {
        if !camera_id.is_empty() {
            state.selected_camera = Some(camera_id.to_string());
        }
    }
    if state.selected_camera.is_none() {
        return;
    }
    state.selected_time = timestamp;
    state.live = false;
    render_cameras(state, dom);
    render_timeline(state, dom);
}

pub fn return_to_live(state: &mut AppState, dom: &mut Dom) {
    state.live = true;
    state.selected_time = None;
    render_cameras(state, dom);
    render_timeline(state, dom);
}
