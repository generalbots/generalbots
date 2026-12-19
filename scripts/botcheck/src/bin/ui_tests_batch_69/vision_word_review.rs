use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WordBox {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub id: String,
    pub index: usize,
    pub text: String,
    pub confidence: Option<f64>,
    pub box_: Option<WordBox>,
    pub page: Option<i64>,
    pub start: Option<usize>,
    pub end: Option<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TrailEntry {
    pub kind: String,
    pub word_id: String,
    pub index: usize,
    pub original: String,
    pub previous: Option<String>,
    pub current: String,
    pub was_reviewed: bool,
    pub run_id: String,
    pub digest: String,
    pub seq: i64,
}

#[derive(Clone, Debug)]
pub struct ReviewState {
    pub threshold: f64,
    pub current: Option<String>,
    pub reviewed: BTreeSet<String>,
    pub edits: BTreeMap<String, String>,
    pub trail: Vec<TrailEntry>,
    pub redo: Vec<TrailEntry>,
    pub seq: i64,
}

#[derive(Clone, Debug)]
pub struct FocusBox {
    pub hidden: bool,
    pub left: String,
    pub top: String,
    pub width: String,
    pub height: String,
}

#[derive(Clone, Debug, Default)]
pub struct WordReview {
    states: BTreeMap<String, ReviewState>,
    records: BTreeMap<String, Value>,
}

fn digest_of(record: &Value) -> String {
    match record
        .get("evidence")
        .and_then(|evidence| evidence.get("sha256"))
        .and_then(|value| value.as_str())
    {
        Some(value) => value.to_string(),
        None => String::new(),
    }
}

fn run_id_of(record: &Value) -> String {
    match record.get("id") {
        Some(value) if !value.is_null() => match value {
            Value::String(text) => text.clone(),
            other => other.to_string(),
        },
        _ => String::new(),
    }
}

fn run_key(record: &Value) -> String {
    let run = run_id_of(record);
    if !run.is_empty() {
        return format!("run:{run}");
    }
    let digest = digest_of(record);
    if !digest.is_empty() {
        return format!("digest:{digest}");
    }
    "anonymous".to_string()
}

fn text_of(record: &Value) -> String {
    if let Some(text) = record.get("text").and_then(|value| value.as_str()) {
        return text.to_string();
    }
    match record
        .get("evidence")
        .and_then(|evidence| evidence.get("ocr_text"))
        .and_then(|value| value.as_str())
    {
        Some(text) => text.to_string(),
        None => String::new(),
    }
}

fn source_words(record: &Value) -> Vec<Value> {
    if let Some(words) = record.get("words").and_then(|value| value.as_array()) {
        return words.clone();
    }
    match record
        .get("evidence")
        .and_then(|evidence| evidence.get("ocr_words"))
        .and_then(|value| value.as_array())
    {
        Some(words) => words.clone(),
        None => Vec::new(),
    }
}

fn number_value(value: Option<&Value>) -> Option<f64> {
    let value = value?;
    if value.is_null() {
        return None;
    }
    let number = match value {
        Value::Number(n) => n.as_f64(),
        Value::String(text) => {
            if text.is_empty() {
                None
            } else {
                text.parse::<f64>().ok()
            }
        }
        _ => None,
    }?;
    if number.is_finite() {
        Some(number)
    } else {
        None
    }
}

fn image_size(record: &Value) -> Option<(f64, f64)> {
    let image = record.get("image");
    let evidence = record.get("evidence");
    let width = match image.and_then(|value| value.get("width")) {
        Some(value) if !value.is_null() => number_value(Some(value)),
        _ => number_value(evidence.and_then(|value| value.get("width"))),
    };
    let height = match image.and_then(|value| value.get("height")) {
        Some(value) if !value.is_null() => number_value(Some(value)),
        _ => number_value(evidence.and_then(|value| value.get("height"))),
    };
    match (width, height) {
        (Some(w), Some(h)) if w > 0.0 && h > 0.0 => Some((w, h)),
        _ => None,
    }
}

fn score_of(value: Option<&Value>) -> Option<f64> {
    let value = value?;
    if value.is_null() {
        return None;
    }
    if let Value::String(text) = value {
        if text.is_empty() {
            return None;
        }
    }
    let mut number = number_value(Some(value))?;
    if number < 0.0 {
        return None;
    }
    if number > 1.0 && number <= 100.0 {
        number /= 100.0;
    }
    if number > 1.0 {
        return None;
    }
    Some(number)
}

fn box_of(word: &Value, size: Option<(f64, f64)>) -> Option<WordBox> {
    let raw = match word.get("box") {
        Some(value) if !value.is_null() => value,
        _ => word.get("bbox")?,
    };
    if !raw.is_object() {
        return None;
    }
    let x = match raw.get("x") {
        Some(value) if !value.is_null() => number_value(Some(value)),
        _ => number_value(raw.get("left")),
    }?;
    let y = match raw.get("y") {
        Some(value) if !value.is_null() => number_value(Some(value)),
        _ => number_value(raw.get("top")),
    }?;
    let mut width = number_value(raw.get("width"))?;
    let mut height = number_value(raw.get("height"))?;
    if width <= 0.0 || height <= 0.0 {
        return None;
    }
    let mut x = x;
    let mut y = y;
    if x.max(y).max(width).max(height) > 1.0 {
        let (size_w, size_h) = size?;
        x /= size_w;
        y /= size_h;
        width /= size_w;
        height /= size_h;
    }
    let left = x.min(1.0).max(0.0);
    let top = y.min(1.0).max(0.0);
    let box_width = (1.0 - left).min(width.max(0.0));
    let box_height = (1.0 - top).min(height.max(0.0));
    if box_width > 0.0 && box_height > 0.0 {
        Some(WordBox {
            x: left,
            y: top,
            width: box_width,
            height: box_height,
        })
    } else {
        None
    }
}

pub fn normalize_words(record: &Value) -> Vec<Word> {
    let size = image_size(record);
    let mut words = Vec::new();
    for (index, raw) in source_words(record).iter().enumerate() {
        let text = match raw.get("text") {
            Some(value) if !value.is_null() => match value {
                Value::String(text) => text.clone(),
                other => other.to_string(),
            },
            _ => String::new(),
        };
        if text.trim().is_empty() {
            continue;
        }
        let id = match raw.get("id") {
            Some(value) if !value.is_null() => match value {
                Value::String(text) => text.clone(),
                other => other.to_string(),
            },
            _ => format!("w{index}"),
        };
        let page = match raw.get("page") {
            Some(value) if !value.is_null() => number_value(Some(value)).map(|n| n as i64),
            _ => None,
        };
        words.push(Word {
            id,
            index,
            text,
            confidence: score_of(raw.get("confidence")),
            box_: box_of(raw, size),
            page,
            start: None,
            end: None,
        });
    }
    locate_offsets(&mut words, &text_of(record));
    words
}

fn locate_offsets(words: &mut [Word], text: &str) {
    let mut cursor = 0usize;
    for word in words.iter_mut() {
        if word.text.is_empty() || text.is_empty() || cursor > text.len() {
            word.start = None;
            word.end = None;
            continue;
        }
        match text.get(cursor..).and_then(|rest| rest.find(&word.text)) {
            Some(relative) => {
                let at = cursor + relative;
                word.start = Some(at);
                word.end = Some(at + word.text.len());
                cursor = at + word.text.len();
            }
            None => {
                word.start = None;
                word.end = None;
            }
        }
    }
}


#[path = "vision_word_review_part2.rs"]
mod vision_word_review_part2;
