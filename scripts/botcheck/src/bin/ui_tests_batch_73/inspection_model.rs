use serde::{Deserialize, Serialize};
use serde_json::Value;


pub const VERSION: i64 = 1;
pub const STORAGE_PREFIX: &str = "gb-vision-inspection:";
pub const INDEX_KEY: &str = "gb-vision-inspection:index";
const MAX_HISTORY: usize = 60;
pub(super) const STAMP: &str = "2026-12-16T00:00:00.000Z";
pub const ROLES: [&str; 3] = ["front", "side", "other"];

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Analysis {
    pub available: bool,
    pub status: String,
    pub engine: String,
    pub note: String,
}

impl Default for Analysis {
    fn default() -> Self {
        Self {
            available: false,
            status: "unavailable".to_string(),
            engine: "none".to_string(),
            note: String::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Source {
    pub id: String,
    pub name: String,
    pub role: String,
    pub data_url: String,
    pub width: f64,
    pub height: f64,
    pub rotation: f64,
    pub review: String,
    pub created_at: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Mark {
    pub id: String,
    pub source_id: String,
    pub rect: Rect,
    pub label: String,
    pub origin: String,
    pub state: String,
    pub created_at: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Observation {
    pub id: String,
    pub source_id: String,
    pub mark_id: Option<String>,
    pub text: String,
    pub author: String,
    pub origin: String,
    pub review: String,
    pub created_at: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Sequence {
    pub source: usize,
    pub mark: usize,
    pub observation: usize,
}

impl Default for Sequence {
    fn default() -> Self {
        Self {
            source: 0,
            mark: 0,
            observation: 0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct State {
    pub sources: Vec<Source>,
    pub marks: Vec<Mark>,
    pub observations: Vec<Observation>,
    pub sequence: Sequence,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Draft {
    pub version: i64,
    pub id: String,
    pub reference: String,
    #[serde(default)]
    pub title: String,
    pub created_at: String,
    pub updated_at: String,
    pub sources: Vec<Source>,
    #[serde(default)]
    pub marks: Vec<Mark>,
    #[serde(default)]
    pub observations: Vec<Observation>,
    #[serde(default)]
    pub sequence: Sequence,
    #[serde(skip)]
    pub history: Vec<State>,
    #[serde(skip)]
    pub future: Vec<State>,
    pub analysis: Analysis,
}

pub struct Removal {
    pub source: Source,
    pub marks: Vec<Mark>,
    pub observations: Vec<Observation>,
    pub warning_observations: usize,
    pub warning_marks: usize,
}

pub struct SaveResult {
    pub ok: bool,
    pub reason: String,
}

fn clamp01(value: f64) -> f64 {
    if value.is_finite() {
        value.min(1.0).max(0.0)
    } else {
        0.0
    }
}

fn round4(value: f64) -> f64 {
    (value * 10000.0).round() / 10000.0
}

fn value_number(value: Option<&Value>) -> Option<f64> {
    match value {
        Some(Value::Number(number)) => number.as_f64(),
        _ => None,
    }
}

pub fn normalize_rect(rect: &Value) -> Option<Rect> {
    if !rect.is_object() {
        return None;
    }
    let x = value_number(rect.get("x"))?;
    let y = value_number(rect.get("y"))?;
    let width = value_number(rect.get("width"))?;
    let height = value_number(rect.get("height"))?;
    if !x.is_finite() || !y.is_finite() || !width.is_finite() || !height.is_finite() {
        return None;
    }
    let x = clamp01(x);
    let y = clamp01(y);
    let abs_width = if width.abs() == 0.0 { 0.001 } else { width.abs() };
    let abs_height = if height.abs() == 0.0 { 0.001 } else { height.abs() };
    let width = abs_width.min(1.0 - x).max(0.001);
    let height = abs_height.min(1.0 - y).max(0.001);
    Some(Rect {
        x: round4(x),
        y: round4(y),
        width: round4(width),
        height: round4(height),
    })
}

pub fn point_to_normalized(x: f64, y: f64, rotation: f64) -> (f64, f64) {
    let cx = clamp01(x) - 0.5;
    let cy = clamp01(y) - 0.5;
    let degrees = ((rotation % 360.0) + 360.0) % 360.0;
    let (rx, ry) = if degrees == 90.0 {
        (cy, -cx)
    } else if degrees == 180.0 {
        (-cx, -cy)
    } else if degrees == 270.0 {
        (-cy, cx)
    } else {
        (cx, cy)
    };
    (clamp01(rx + 0.5), clamp01(ry + 0.5))
}

pub fn rotate_degrees(current: f64, delta: f64) -> f64 {
    let mut degrees = (current + delta) % 360.0;
    if degrees < 0.0 {
        degrees += 360.0;
    }
    degrees
}

pub(super) fn draft_state(draft: &Draft) -> State {
    State {
        sources: draft.sources.clone(),
        marks: draft.marks.clone(),
        observations: draft.observations.clone(),
        sequence: draft.sequence.clone(),
    }
}

pub(super) fn record(draft: &mut Draft) {
    draft.history.push(draft_state(draft));
    if draft.history.len() > MAX_HISTORY {
        draft.history.remove(0);
    }
    draft.future.clear();
}

pub fn create_draft(id: &str, reference: &str, analysis: Option<Analysis>) -> Draft {
    Draft {
        version: VERSION,
        id: id.to_string(),
        reference: reference.to_string(),
        title: String::new(),
        created_at: STAMP.to_string(),
        updated_at: STAMP.to_string(),
        sources: Vec::new(),
        marks: Vec::new(),
        observations: Vec::new(),
        sequence: Sequence::default(),
        history: Vec::new(),
        future: Vec::new(),
        analysis: analysis.unwrap_or_default(),
    }
}

pub fn find_source<'a>(draft: &'a Draft, source_id: &str) -> Option<&'a Source> {
    draft.sources.iter().find(|source| source.id == source_id)
}

pub fn find_mark<'a>(draft: &'a Draft, mark_id: &str) -> Option<&'a Mark> {
    draft.marks.iter().find(|mark| mark.id == mark_id)
}

pub fn add_source(
    draft: &mut Draft,
    name: &str,
    role: &str,
    data_url: &str,
    width: f64,
    height: f64,
) -> Option<Source> {
    if !data_url.starts_with("data:image/") {
        return None;
    }
    record(draft);
    draft.sequence.source += 1;
    let role = if ROLES.contains(&role) { role } else { "other" };
    let source = Source {
        id: format!("src-{}", draft.sequence.source),
        name: if name.is_empty() {
            "Uploaded image".to_string()
        } else {
            name.to_string()
        },
        role: role.to_string(),
        data_url: data_url.to_string(),
        width: if width.is_finite() { width } else { 0.0 },
        height: if height.is_finite() { height } else { 0.0 },
        rotation: 0.0,
        review: "pending".to_string(),
        created_at: STAMP.to_string(),
    };
    draft.sources.push(source.clone());
    draft.updated_at = STAMP.to_string();
    Some(source)
}

pub fn rotate_source(draft: &mut Draft, source_id: &str, delta: f64) -> Option<Source> {
    if find_source(draft, source_id).is_none() {
        return None;
    }
    record(draft);
    let mut result = None;
    for source in &mut draft.sources {
        if source.id == source_id {
            source.rotation = rotate_degrees(source.rotation, delta);
            result = Some(source.clone());
        }
    }
    draft.updated_at = STAMP.to_string();
    result
}

pub fn mark_at(
    draft: &mut Draft,
    source_id: &str,
    rect: &Value,
    options: Option<&Value>,
) -> Option<Mark> {
    let source = find_source(draft, source_id)?.clone();
    let geometry = normalize_rect(rect)?;
    let settings = options.unwrap_or(&Value::Null);
    let origin = if settings.get("origin").and_then(Value::as_str) == Some("suggestion") {
        "suggestion"
    } else {
        "human"
    };
    let label = settings
        .get("label")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_string();
    let accept = settings.get("accept").and_then(Value::as_bool) == Some(true);
    record(draft);
    draft.sequence.mark += 1;
    let mark = Mark {
        id: format!("mark-{}", draft.sequence.mark),
        source_id: source.id,
        rect: geometry,
        label,
        origin: origin.to_string(),
        state: if origin == "suggestion" && !accept {
            "suggested".to_string()
        } else {
            "accepted".to_string()
        },
        created_at: STAMP.to_string(),
    };
    draft.marks.push(mark.clone());
    draft.updated_at = STAMP.to_string();
    Some(mark)
}

pub fn move_mark(draft: &mut Draft, mark_id: &str, rect: &Value) -> Option<Mark> {
    if find_mark(draft, mark_id).is_none() {
        return None;
    }
    let geometry = normalize_rect(rect)?;
    record(draft);
    let mut result = None;
    for mark in &mut draft.marks {
        if mark.id == mark_id {
            mark.rect = geometry.clone();
            result = Some(mark.clone());
        }
    }
    draft.updated_at = STAMP.to_string();
    result
}

pub fn add_observation(
    draft: &mut Draft,
    source_id: Option<&str>,
    mark_id: Option<&str>,
    text: &str,
    author: &str,
) -> Option<Observation> {
    let source = find_source(draft, source_id?)?;
    let source_id = source.id.clone();
    let cleaned = text.trim();
    if cleaned.is_empty() {
        return None;
    }
    if let Some(id) = mark_id {
        let linked = find_mark(draft, id)?;
        if linked.source_id != source_id {
            return None;
        }
    }
    record(draft);
    draft.sequence.observation += 1;
    let observation = Observation {
        id: format!("obs-{}", draft.sequence.observation),
        source_id,
        mark_id: mark_id.map(str::to_string),
        text: cleaned.to_string(),
        author: author.to_string(),
        origin: "human".to_string(),
        review: "pending".to_string(),
        created_at: STAMP.to_string(),
    };
    draft.observations.push(observation.clone());
    draft.updated_at = STAMP.to_string();
    Some(observation)
}

pub fn update_observation(draft: &mut Draft, observation_id: &str, text: &str) -> Option<Observation> {
    if !draft
        .observations
        .iter()
        .any(|entry| entry.id == observation_id)
    {
        return None;
    }
    let cleaned = text.trim();
    if cleaned.is_empty() {
        return None;
    }
    record(draft);
    let mut result = None;
    for entry in &mut draft.observations {
        if entry.id == observation_id {
            entry.text = cleaned.to_string();
            entry.review = "pending".to_string();
            result = Some(entry.clone());
        }
    }
    draft.updated_at = STAMP.to_string();
    result
}

pub fn set_observation_review(
    draft: &mut Draft,
    observation_id: &str,
    review: &str,
) -> Option<Observation> {
    if review != "pending" && review != "confirmed" {
        return None;
    }
    if !draft
        .observations
        .iter()
        .any(|entry| entry.id == observation_id)
    {
        return None;
    }
    record(draft);
    let mut result = None;
    for entry in &mut draft.observations {
        if entry.id == observation_id {
            entry.review = review.to_string();
            result = Some(entry.clone());
        }
    }
    draft.updated_at = STAMP.to_string();
    result
}

