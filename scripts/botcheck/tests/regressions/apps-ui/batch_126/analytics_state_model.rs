//! Rust mirror of `slides/modules/66_analytics_state.js` and
//! `67_analytics_compute.js`. The JavaScript suite runs the shipped modules
//! inside a Node `vm` sandbox; this model reproduces the pure state, compute,
//! seed, CSV and pruning behavior without spawning Node.

use serde_json::{json, Value};
use std::sync::atomic::{AtomicU64, Ordering};

static UID_COUNTER: AtomicU64 = AtomicU64::new(1);

pub fn uid(prefix: &str) -> String {
    let seq = UID_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}_{seq}")
}

pub const SLIDE_COUNT: i64 = 8;
pub const BASE_TS: f64 = 1768473600000.0;
pub const POLL_RESPONSE_BUDGET_MS: f64 = 2000.0;
pub const DEVICE_BUCKETS: &[&str] = &["desktop", "mobile", "tablet"];
pub const GEO_BUCKETS: &[&str] = &[
    "Africa",
    "Asia",
    "Europe",
    "North America",
    "Oceania",
    "South America",
];

pub fn fresh_state() -> Value {
    json!({
        "version": 1,
        "slideCount": SLIDE_COUNT,
        "options": { "anonymise": true, "retentionDays": 90 },
        "viewers": [],
        "events": [],
        "questions": [],
        "polls": [],
        "follow": { "presenterSlide": 0, "devices": [] },
        "console": { "startedAt": BASE_TS }
    })
}

pub fn num_str(raw: &str, fallback: f64) -> f64 {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return 0.0;
    }
    match trimmed.parse::<f64>() {
        Ok(value) if value.is_finite() => value,
        _ => fallback,
    }
}

pub fn num_f64(value: f64, fallback: f64) -> f64 {
    if value.is_finite() {
        value
    } else {
        fallback
    }
}

pub fn num_value(value: Option<&Value>, fallback: f64) -> f64 {
    match value {
        Some(Value::Number(n)) => match n.as_f64() {
            Some(v) if v.is_finite() => v,
            _ => fallback,
        },
        Some(Value::String(s)) => num_str(s, fallback),
        Some(Value::Bool(b)) => {
            if *b {
                1.0
            } else {
                0.0
            }
        }
        Some(Value::Null) => 0.0,
        _ => fallback,
    }
}

pub fn js_round(value: f64) -> f64 {
    (value + 0.5).floor()
}

pub fn format_number(value: f64) -> String {
    if !value.is_finite() {
        return "0".to_string();
    }
    if value == 0.0 {
        return "0".to_string();
    }
    if value.fract() == 0.0 {
        return format!("{}", value as i64);
    }
    format!("{value}")
}

fn base36(mut value: u64) -> String {
    let digits = b"0123456789abcdefghijklmnopqrstuvwxyz";
    if value == 0 {
        return "0".to_string();
    }
    let mut out: Vec<u8> = Vec::new();
    while value > 0 {
        let idx = (value % 36) as usize;
        out.push(digits[idx]);
        value /= 36;
    }
    out.reverse();
    match String::from_utf8(out) {
        Ok(text) => text,
        Err(_) => "0".to_string(),
    }
}

pub fn pseudonym(id: &str) -> String {
    let text = if id.is_empty() { "viewer" } else { id };
    let mut hash: u64 = 0;
    for unit in text.encode_utf16() {
        hash = (hash * 31 + unit as u64) % 1_000_003;
    }
    format!("anon-{}", base36(hash))
}

pub fn bucket_device(raw: &str) -> &'static str {
    let text = raw.to_lowercase();
    if text.contains("ipad") || text.contains("tablet") {
        return "tablet";
    }
    if text.contains("iphone")
        || text.contains("pixel")
        || text.contains("samsung")
        || text.contains("android")
    {
        return "mobile";
    }
    "desktop"
}

pub fn bucket_geo(raw: &str) -> &'static str {
    if raw.contains("Brazil") {
        return "South America";
    }
    if raw.contains("Mexico") || raw.contains("New York") {
        return "North America";
    }
    if raw.contains("Berlin") || raw.contains("Lisbon") {
        return "Europe";
    }
    if raw.contains("Tokyo") {
        return "Asia";
    }
    if raw.contains("Sydney") {
        return "Oceania";
    }
    "Africa"
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    let year = if m <= 2 { y + 1 } else { y };
    (year, m, d)
}

pub fn date_label(ts: f64) -> String {
    if !ts.is_finite() {
        return String::new();
    }
    let millis = ts as i64;
    let days = millis.div_euclid(86_400_000);
    let rest = millis.rem_euclid(86_400_000);
    let (year, month, day) = civil_from_days(days);
    let secs = rest / 1000;
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02} UTC",
        secs / 3600,
        (secs % 3600) / 60,
        secs % 60
    )
}

fn push_event(events: &mut Vec<Value>, kind: &str, viewer_id: &str, ts: i64, slide: i64, duration: i64) {
    events.push(json!({
        "type": kind,
        "viewerId": viewer_id,
        "ts": ts,
        "slide": slide,
        "duration": duration
    }));
}

pub fn seed_state(state: &mut Value, count: usize) {
    let total = if count == 0 { 1 } else { count };
    let devices = [
        "iPhone 15 Pro",
        "Pixel 9",
        "MacBook Pro 16",
        "iPad Air",
        "Dell Latitude",
        "Samsung S25",
    ];
    let places = [
        "São Paulo, Brazil",
        "Mexico City, Mexico",
        "Berlin, Germany",
        "Lisbon, Portugal",
        "Tokyo, Japan",
        "New York, USA",
    ];
    let mut viewers: Vec<Value> = Vec::new();
    let mut events: Vec<Value> = Vec::new();
    for i in 0..total {
        let reached: i64 = if i % 4 == 0 {
            4
        } else if i % 5 == 0 {
            6
        } else {
            SLIDE_COUNT
        };
        let viewer_id = format!("v-{}", i + 1);
        let opened_at = BASE_TS as i64 + (i as i64) * 60_000;
        push_event(&mut events, "open", &viewer_id, opened_at, 0, 0);
        let mut dwell_total: i64 = 0;
        let mut last_view = opened_at;
        for j in 0..reached {
            let entered_at = opened_at + 5000 + j * 45_000;
            let dwell = 15_000 + ((((i as i64 + j) * 7) % 20) * 1000);
            push_event(&mut events, "enter", &viewer_id, entered_at, j, 0);
            push_event(&mut events, "dwell", &viewer_id, entered_at + dwell, j, dwell);
            if j == reached - 1 {
                push_event(&mut events, "leave", &viewer_id, entered_at + dwell, j, 0);
            }
            dwell_total += dwell;
            last_view = entered_at + dwell;
        }
        if i < 3 {
            let revisit = BASE_TS as i64 + ((total as i64) + i as i64) * 60_000;
            push_event(&mut events, "open", &viewer_id, revisit, 0, 0);
            last_view = revisit;
        }
        viewers.push(json!({
            "id": viewer_id,
            "email": format!("viewer{}@example.test", i + 1),
            "name": format!("Attendee {}", i + 1),
            "deviceRaw": devices[i % devices.len()],
            "geoRaw": places[i % places.len()],
            "slidesSeen": reached,
            "dwellMs": dwell_total,
            "completed": reached == SLIDE_COUNT,
            "firstView": opened_at,
            "lastView": last_view
        }));
    }
    if let Some(obj) = state.as_object_mut() {
        obj.insert("viewers".to_string(), Value::Array(viewers));
        obj.insert("events".to_string(), Value::Array(events));
        obj.insert("slideCount".to_string(), json!(SLIDE_COUNT));
    }
}

