use super::support::interpolate;
use serde_json::Value;
use std::collections::BTreeMap;

pub const ORIGIN_MANUAL: &str = "manual";
pub const ORIGIN_SUGGESTED: &str = "suggested";
pub const STATE_SUGGESTED: &str = "suggested";
pub const STATE_ACCEPTED: &str = "accepted";
pub const STATE_REJECTED: &str = "rejected";
const HISTORY_LIMIT: usize = 60;

#[derive(Clone, Debug, PartialEq)]
pub struct Marker {
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub origin: String,
    pub state: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    pub markers: Vec<Marker>,
    pub selected_id: Option<String>,
    pub annotations_visible: bool,
}

#[derive(Clone, Debug)]
pub struct Session {
    pub source_id: String,
    pub expected: Option<i64>,
    pub detection_available: bool,
    pub skipped: usize,
    pub markers: Vec<Marker>,
    pub selected_id: Option<String>,
    pub annotations_visible: bool,
    pub zoom: f64,
    pub pan_x: f64,
    pub pan_y: f64,
    pub rotation: f64,
    pub history: Vec<Snapshot>,
    pub redo: Vec<Snapshot>,
    pub sequence: usize,
    pub revision: i64,
}

#[derive(Clone, Debug)]
pub struct Counts {
    pub detection_available: bool,
    pub accepted: usize,
    pub accepted_markers: usize,
    pub suggested: usize,
    pub rejected: usize,
    pub proposed: Option<usize>,
    pub expected: Option<i64>,
    pub difference: Option<i64>,
    pub duplicates: Vec<Vec<String>>,
    pub suggested_duplicates: Vec<Vec<String>>,
    pub reconciled: bool,
}

#[derive(Clone, Debug)]
pub struct Unresolved {
    pub pending: usize,
    pub duplicates: usize,
    pub missing: usize,
    pub total: usize,
}

#[derive(Clone, Debug)]
pub struct Translator {
    pub map: BTreeMap<String, String>,
}

impl Translator {
    pub fn new(map: BTreeMap<String, String>) -> Self {
        Self { map }
    }

    pub fn t(&self, key: &str, fallback: &str, params: &[(&str, String)]) -> String {
        let base = match self.map.get(key) {
            Some(value) if !value.is_empty() => value.clone(),
            _ => fallback.to_string(),
        };
        interpolate(&base, params)
    }
}

pub fn js_number(value: &Value) -> Option<f64> {
    match value {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                Some(0.0)
            } else {
                trimmed.parse::<f64>().ok()
            }
        }
        Value::Bool(flag) => Some(if *flag { 1.0 } else { 0.0 }),
        Value::Null => Some(0.0),
        _ => None,
    }
}

fn field_number(object: &Value, key: &str) -> Option<f64> {
    match object.get(key) {
        Some(value) => js_number(value),
        None => None,
    }
}

fn region_dim(region: &Value, long: &str, short: &str) -> Option<f64> {
    match region.get(long) {
        Some(value) if !value.is_null() => js_number(value),
        _ => field_number(region, short),
    }
}

fn unit(value: f64) -> Option<f64> {
    if value.is_finite() && (0.0..=1.0).contains(&value) {
        Some(value)
    } else {
        None
    }
}

pub fn clamp_unit(value: f64) -> f64 {
    value.min(1.0).max(0.0)
}

pub fn whole_number(value: &Value) -> Option<i64> {
    let number = js_number(value)?;
    if !number.is_finite() || number < 0.0 {
        return None;
    }
    Some(number.round() as i64)
}

pub fn key_of(marker: &Marker) -> String {
    format!(
        "{}:{}",
        (marker.x * 100.0).round() as i64,
        (marker.y * 100.0).round() as i64
    )
}

pub fn point_from_detection(item: &Value) -> Option<(f64, f64)> {
    if !item.is_object() {
        return None;
    }
    let region = item
        .get("region")
        .or_else(|| item.get("bounding_box"))
        .or_else(|| item.get("bbox"))?;
    if !region.is_object() {
        return None;
    }
    let width = region_dim(region, "width", "w");
    let height = region_dim(region, "height", "h");
    let mut x = field_number(region, "x")?;
    let mut y = field_number(region, "y")?;
    if let (Some(w), Some(h)) = (width, height) {
        if w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0 {
            x += w / 2.0;
            y += h / 2.0;
        }
    }
    Some((unit(x)?, unit(y)?))
}

fn list_from_source<'a>(source: Option<&'a Value>) -> Vec<&'a Value> {
    let source = match source {
        Some(value) => value,
        None => return Vec::new(),
    };
    if let Some(array) = source.as_array() {
        return array.iter().collect();
    }
    for key in ["markers", "detections", "findings"] {
        if let Some(array) = source.get(key).and_then(Value::as_array) {
            return array.iter().collect();
        }
    }
    Vec::new()
}

fn value_string(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(number)) => number.to_string(),
        Some(Value::Bool(flag)) => flag.to_string(),
        _ => String::new(),
    }
}

pub struct Suggestions {
    pub available: bool,
    pub markers: Vec<Marker>,
    pub skipped: usize,
}

pub fn suggestions_from(
    source: Option<&Value>,
    source_id: Option<&str>,
    detection_available: bool,
) -> Suggestions {
    let list = list_from_source(source);
    let fallback_id = match source {
        Some(value) => value_string(value.get("id")),
        None => String::new(),
    };
    let resolved_id = match source_id {
        Some(value) if !value.is_empty() => value.to_string(),
        _ => fallback_id,
    };
    let mut markers = Vec::new();
    let mut skipped = 0;
    for (index, item) in list.iter().enumerate() {
        match point_from_detection(item) {
            Some((x, y)) => markers.push(Marker {
                id: format!("s:{resolved_id}:{}", index + 1),
                x,
                y,
                origin: ORIGIN_SUGGESTED.to_string(),
                state: STATE_SUGGESTED.to_string(),
            }),
            None => skipped += 1,
        }
    }
    Suggestions {
        available: detection_available,
        markers,
        skipped,
    }
}

pub fn create_session(settings: &Value) -> Session {
    let source = match settings.get("suggestions") {
        Some(value) if !value.is_null() => Some(value),
        _ => settings.get("record"),
    };
    let source_id_opt = match settings.get("sourceId") {
        Some(value) => Some(value_string(Some(value))),
        None => None,
    };
    let seeded = suggestions_from(
        source,
        Some(source_id_opt.as_deref().unwrap_or("")),
        settings.get("detectionAvailable").and_then(Value::as_bool) == Some(true),
    );
    let expected = settings.get("expectedQuantity").and_then(whole_number);
    let source_id = source_id_opt.unwrap_or_default();
    Session {
        source_id: source_id.trim().to_string(),
        expected,
        detection_available: seeded.available,
        skipped: seeded.skipped,
        sequence: seeded.markers.len(),
        markers: seeded.markers,
        selected_id: None,
        annotations_visible: true,
        zoom: 1.0,
        pan_x: 0.0,
        pan_y: 0.0,
        rotation: 0.0,
        history: Vec::new(),
        redo: Vec::new(),
        revision: 0,
    }
}

pub fn find_marker<'a>(session: &'a Session, id: &str) -> Option<&'a Marker> {
    session.markers.iter().find(|marker| marker.id == id)
}

fn snapshot_of(session: &Session) -> Snapshot {
    Snapshot {
        markers: session.markers.clone(),
        selected_id: session.selected_id.clone(),
        annotations_visible: session.annotations_visible,
    }
}

fn restore(session: &mut Session, snapshot: Snapshot) {
    session.markers = snapshot.markers;
    session.selected_id = snapshot.selected_id;
    session.annotations_visible = snapshot.annotations_visible;
}

fn record(session: &mut Session) {
    session.history.push(snapshot_of(session));
    if session.history.len() > HISTORY_LIMIT {
        session.history.remove(0);
    }
    session.redo.clear();
}

fn next_id(session: &mut Session, preferred: Option<&str>) -> String {
    let base = match preferred {
        Some(value) if !value.is_empty() => value.to_string(),
        _ => format!("m:{}:{}", session.source_id, session.sequence + 1),
    };
    let mut candidate = base.clone();
    let mut suffix = 1;
    while find_marker(session, &candidate).is_some() {
        suffix += 1;
        candidate = format!("{base}#{suffix}");
    }
    session.sequence += 1;
    candidate
}

pub fn add_marker(session: &mut Session, point: &Value, options: Option<&Value>) -> Option<Marker> {
    if !point.is_object() {
        return None;
    }
    let x = field_number(point, "x")?;
    let y = field_number(point, "y")?;
    if !x.is_finite() || !y.is_finite() {
        return None;
    }
    let settings = options.unwrap_or(&Value::Null);
    let origin = if settings.get("origin").and_then(Value::as_str) == Some(ORIGIN_SUGGESTED) {
        ORIGIN_SUGGESTED
    } else {
        ORIGIN_MANUAL
    };
    let mut state = if origin == ORIGIN_SUGGESTED {
        STATE_SUGGESTED
    } else {
        STATE_ACCEPTED
    };
    if let Some(value) = settings.get("state").and_then(Value::as_str) {
        if [STATE_SUGGESTED, STATE_ACCEPTED, STATE_REJECTED].contains(&value) {
            state = value;
        }
    }
    let preferred = settings.get("id").and_then(Value::as_str);
    let id = next_id(session, preferred);
    let marker = Marker {
        id,
        x: clamp_unit(x),
        y: clamp_unit(y),
        origin: origin.to_string(),
        state: state.to_string(),
    };
    record(session);
    session.markers.push(marker.clone());
    session.selected_id = Some(marker.id.clone());
    session.revision += 1;
    Some(marker)
}

fn set_state(session: &mut Session, id: &str, state: &str) -> bool {
    let index = match session.markers.iter().position(|marker| marker.id == id) {
        Some(value) => value,
        None => return false,
    };
    if session.markers[index].state == state {
        return false;
    }
    record(session);
    session.markers[index].state = state.to_string();
    let marker_id = session.markers[index].id.clone();
    session.selected_id = Some(marker_id);
    session.revision += 1;
    true
}

pub fn accept(session: &mut Session, id: &str) -> bool {
    set_state(session, id, STATE_ACCEPTED)
}

pub fn reject(session: &mut Session, id: &str) -> bool {
    set_state(session, id, STATE_REJECTED)
}

pub fn accept_pending(session: &mut Session) -> bool {
    let pending: Vec<usize> = session
        .markers
        .iter()
        .enumerate()
        .filter(|(_, marker)| marker.state == STATE_SUGGESTED)
        .map(|(index, _)| index)
        .collect();
    if pending.is_empty() {
        return false;
    }
    let first_id = session.markers[pending[0]].id.clone();
    record(session);
    for index in pending {
        session.markers[index].state = STATE_ACCEPTED.to_string();
    }
    session.selected_id = Some(first_id);
    session.revision += 1;
    true
}

pub fn remove_marker(session: &mut Session, id: &str) -> bool {
    let index = match session.markers.iter().position(|marker| marker.id == id) {
        Some(value) => value,
        None => return false,
    };
    record(session);
    session.markers.remove(index);
    session.selected_id = None;
    session.revision += 1;
    true
}

pub fn select(session: &mut Session, id: &str) -> bool {
    match session.markers.iter().find(|marker| marker.id == id) {
        Some(marker) => {
            session.selected_id = Some(marker.id.clone());
            true
        }
        None => {
            session.selected_id = None;
            false
        }
    }
}

pub fn undo(session: &mut Session) -> bool {
    let previous = match session.history.pop() {
        Some(value) => value,
        None => return false,
    };
    session.redo.push(snapshot_of(session));
    restore(session, previous);
    session.revision += 1;
    true
}

pub fn redo(session: &mut Session) -> bool {
    let next = match session.redo.pop() {
        Some(value) => value,
        None => return false,
    };
    session.history.push(snapshot_of(session));
    restore(session, next);
    session.revision += 1;
    true
}

