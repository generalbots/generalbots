//! Source and payload contract checks for `3519_camera_review_test.js`.

use super::support::{read, require_text};
use serde_json::{json, Value};

const REVIEW: &str = "botui/ui/suite/video/modules/20_camera_review.js";
const VIDEO: &str = "botui/ui/suite/video/video.js";

fn payload_list(payload: &Value, key: &str) -> Vec<Value> {
    if let Some(items) = payload.as_array() {
        return items.clone();
    }
    for candidate in [key, "items", "data"] {
        if let Some(items) = payload.get(candidate).and_then(Value::as_array) {
            return items.clone();
        }
    }
    Vec::new()
}

#[test]
fn camera_review_modules_register_and_read_payloads() {
    let review_src = read(REVIEW);
    let video_src = read(VIDEO);
    require_text(&review_src, "window.GBVideoReview = {", "review module registers");
    require_text(&video_src, "window.__videoApp = {", "video module registers state");
    require_text(&review_src, "const FRESH_FRAME_MS = 90000;", "fresh frame threshold");
    require_text(&review_src, "const EVENT_TOLERANCE_MS = 30000;", "event tolerance");
    require_text(&review_src, "cameraIdForAlert", "alert camera resolver is exported");
    require_text(&review_src, "selectedEventIndex", "selected-event helper is exported");
    require_text(&review_src, "timelineAlerts", "timeline filter is exported");
    require_text(
        &video_src,
        "state.cameras = Array.isArray(data) ? data : (data.cameras || data.items || data.data || []);",
        "camera payload reader",
    );
    require_text(
        &video_src,
        "state.alerts = Array.isArray(data) ? data : (data.alerts || data.items || data.data || []);",
        "alert payload reader",
    );
    require_text(&video_src, "`${API_BASE}/cameras`", "camera endpoint");
    require_text(&video_src, "`${API_BASE}/alerts`", "alert endpoint");
    require_text(&video_src, "`${API_BASE}/analytics`", "analytics endpoint");
    require_text(
        &video_src,
        "window.__videoApp = { state, selectCamera, selectEvent, returnToLive, renderCameras, renderTimeline };",
        "offline review hooks are exposed",
    );
    require_text(
        &video_src,
        "data-camera-name=\"${escapeHtml(cameraName)}\"",
        "alerts carry camera name for selection",
    );
    require_text(
        &video_src,
        "a.event_type || a.type || a.tipo",
        "alert event type is rendered",
    );

    let cameras_payload = json!({ "cameras": [
        { "id": "cam-1", "name": "Lobby", "status": "online" },
        { "id": "cam-2", "name": "Gate", "status": "offline" },
        { "id": "cam-3", "name": "Yard", "status": "offline" }
    ]});
    let alerts_payload = json!({ "alerts": [
        { "id": "a1" }, { "id": "a2" }, { "id": "a3" }, { "id": "a4" }
    ]});
    assert_eq!(payload_list(&cameras_payload, "cameras").len(), 3);
    assert_eq!(payload_list(&alerts_payload, "alerts").len(), 4);
    assert_eq!(payload_list(&json!([{"id": "x"}]), "cameras").len(), 1);
}
