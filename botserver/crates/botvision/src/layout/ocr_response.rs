//! Tolerant reader for OCR engine answers (#3091).
//!
//! Different OCR builds answer with different shapes: a bare `text` field, a
//! `pages` array, or `blocks` with `bbox` corners in pixels or already
//! normalised. This reader accepts all of them, keeps the caller's page
//! numbering intact, and never fails: anything it does not understand becomes
//! an empty region instead of an error, so a scan with an unusual answer
//! degrades instead of breaking the document.

use super::ocr::{EngineBox, EngineCell, EnginePage, EngineRegion, EngineResponse};

const ENVELOPE_KEYS: &[&str] = &["result", "data", "output", "response", "layout"];
const PAGE_LIST_KEYS: &[&str] = &["pages", "results", "page_list"];
const REGION_KEYS: &[&str] = &[
    "regions",
    "blocks",
    "lines",
    "detections",
    "items",
    "elements",
    "layouts",
];
/// The engine's word list (#4000). These entries feed the review queue and are
/// deliberately not parsed as layout regions.
const WORD_KEYS: &[&str] = &["words"];
const TEXT_KEYS: &[&str] = &[
    "text",
    "content",
    "value",
    "transcription",
    "recognized",
    "markdown",
];
const LABEL_KEYS: &[&str] = &["label", "type", "kind", "class", "category", "block_type"];
const CONFIDENCE_KEYS: &[&str] = &["confidence", "score", "prob", "probability"];
const BOX_KEYS: &[&str] = &[
    "bbox",
    "box",
    "rect",
    "bounds",
    "bounding_box",
    "coordinates",
    "poly",
    "polygon",
];
const CELL_KEYS: &[&str] = &["cells", "rows", "table_cells"];

/// Reads whatever the engine answered into the parser's own shape.
pub fn parse(payload: &serde_json::Value) -> EngineResponse {
    let root = unwrap_envelope(payload, 0);
    if let Some(array) = find_array(root, PAGE_LIST_KEYS) {
        let pages = array
            .iter()
            .filter_map(|entry| parse_page_entry(entry))
            .collect::<Vec<_>>();
        if !pages.is_empty() {
            return EngineResponse { pages };
        }
    }
    let mut regions = find_array(root, REGION_KEYS)
        .map(|array| parse_regions(array, false))
        .unwrap_or_else(Default::default);
    if let Some(words) = find_array(root, WORD_KEYS) {
        regions.extend(parse_regions(words, true));
    }
    EngineResponse {
        pages: vec![EnginePage {
            page: None,
            text: text_of(root),
            regions,
        }],
    }
}

/// Walks down a `{ "result": { ... } }` envelope, but only when the candidate
/// actually carries page or region data — a `data` field holding a scalar is
/// not an envelope.
fn unwrap_envelope<'a>(value: &'a serde_json::Value, depth: usize) -> &'a serde_json::Value {
    if depth >= 2 {
        return value;
    }
    let Some(object) = value.as_object() else {
        return value;
    };
    for key in ENVELOPE_KEYS {
        let Some(inner) = object.get(*key) else {
            continue;
        };
        if !inner.is_object() || !has_useful_keys(inner) {
            continue;
        }
        return unwrap_envelope(inner, depth + 1);
    }
    value
}

/// True when the candidate already carries page or region data.
fn has_useful_keys(value: &serde_json::Value) -> bool {
    find_array(value, PAGE_LIST_KEYS).is_some()
        || find_array(value, REGION_KEYS).is_some()
        || find_array(value, WORD_KEYS).is_some()
}

fn parse_page_entry(value: &serde_json::Value) -> Option<EnginePage> {
    if let Some(text) = value.as_str() {
        return Some(EnginePage {
            page: None,
            text: text.to_string(),
            regions: Vec::new(),
        });
    }
    let object = value.as_object()?;
    let mut regions = find_array(value, REGION_KEYS)
        .map(|array| parse_regions(array, false))
        .unwrap_or_else(Default::default);
    if let Some(words) = find_array(value, WORD_KEYS) {
        regions.extend(parse_regions(words, true));
    }
    Some(EnginePage {
        page: page_number(object),
        text: text_of(value),
        regions,
    })
}

fn parse_regions(array: &[serde_json::Value], word: bool) -> Vec<EngineRegion> {
    array
        .iter()
        .filter_map(|entry| {
            if let Some(text) = entry.as_str() {
                return Some(EngineRegion {
                    page: None,
                    text: text.to_string(),
                    bbox: None,
                    label: None,
                    confidence: None,
                    cells: Vec::new(),
                    word,
                });
            }
            let object = entry.as_object()?;
            let text = text_of(entry);
            if text.is_empty() {
                return None;
            }
            Some(EngineRegion {
                page: page_number(object),
                text,
                bbox: box_of(entry),
                label: label_of(entry),
                confidence: confidence_of(entry),
                cells: parse_cells(entry),
                word,
            })
        })
        .collect()
}

fn parse_cells(entry: &serde_json::Value) -> Vec<EngineCell> {
    let Some(array) = find_array(entry, CELL_KEYS) else {
        return Vec::new();
    };
    let mut cells = Vec::new();
    for (row, row_value) in array.iter().enumerate() {
        match row_value {
            serde_json::Value::Array(inner) => {
                for (column, cell_value) in inner.iter().enumerate() {
                    push_cell(&mut cells, cell_value, row as u32, column as u32);
                }
            }
            other => push_cell(&mut cells, other, row as u32, 0),
        }
    }
    cells
}

fn push_cell(cells: &mut Vec<EngineCell>, value: &serde_json::Value, row: u32, column: u32) {
    let text = text_of(value);
    if text.is_empty() {
        return;
    }
    let (row, column) = match value.as_object() {
        Some(object) => (
            object
                .get("row")
                .and_then(|value| value.as_u64())
                .map(|value| value as u32)
                .unwrap_or(row),
            object
                .get("column")
                .or_else(|| object.get("col"))
                .and_then(|value| value.as_u64())
                .map(|value| value as u32)
                .unwrap_or(column),
        ),
        None => (row, column),
    };
    cells.push(EngineCell {
        row,
        column,
        text,
        bbox: box_of(value),
    });
}

fn find_array<'a>(
    value: &'a serde_json::Value,
    keys: &[&str],
) -> Option<&'a Vec<serde_json::Value>> {
    let object = value.as_object()?;
    for key in keys {
        if let Some(array) = object.get(*key).and_then(|found| found.as_array()) {
            if !array.is_empty() {
                return Some(array);
            }
        }
    }
    None
}

fn text_of(value: &serde_json::Value) -> String {
    let Some(object) = value.as_object() else {
        return String::new();
    };
    for key in TEXT_KEYS {
        if let Some(text) = object.get(*key).and_then(|found| found.as_str()) {
            return text.to_string();
        }
    }
    String::new()
}

fn label_of(value: &serde_json::Value) -> Option<String> {
    let object = value.as_object()?;
    for key in LABEL_KEYS {
        if let Some(text) = object.get(*key).and_then(|found| found.as_str()) {
            return Some(text.to_string());
        }
    }
    None
}

fn confidence_of(value: &serde_json::Value) -> Option<f32> {
    let object = value.as_object()?;
    for key in CONFIDENCE_KEYS {
        if let Some(score) = object.get(*key).and_then(|found| found.as_f64()) {
            let score = if score > 1.0 && score <= 100.0 {
                score / 100.0
            } else {
                score
            };
            return Some(score.clamp(0.0, 1.0) as f32);
        }
    }
    None
}

/// Reads the page number an engine attaches to a page or region object.
/// Zero-based fields (`index`, `page_index`) are shifted to the caller's
/// one-based numbering.
fn page_number(object: &serde_json::Map<String, serde_json::Value>) -> Option<u32> {
    for key in ["page", "page_number", "page_no"] {
        if let Some(page) = object.get(key).and_then(|value| value.as_u64()) {
            return Some(page as u32);
        }
    }
    for key in ["page_index", "index"] {
        if let Some(index) = object.get(key).and_then(|value| value.as_u64()) {
            return Some(index as u32 + 1);
        }
    }
    None
}

fn box_of(value: &serde_json::Value) -> Option<EngineBox> {
    let object = value.as_object()?;
    for key in BOX_KEYS {
        if let Some(found) = object.get(*key) {
            if let Some(parsed) = parse_box(found) {
                return Some(parsed);
            }
        }
    }
    None
}

/// Accepts `[x0, y0, x1, y1]`, `[x, y, width, height]`, a polygon, or an
/// object with either corner or size keys.
fn parse_box(value: &serde_json::Value) -> Option<EngineBox> {
    if let Some(array) = value.as_array() {
        if let Some(points) = array.first().and_then(|first| first.as_array()) {
            let mut x0 = f32::MAX;
            let mut y0 = f32::MAX;
            let mut x1 = f32::MIN;
            let mut y1 = f32::MIN;
            for point in points {
                let pair = point.as_array()?;
                let x = pair.first()?.as_f64()? as f32;
                let y = pair.get(1)?.as_f64()? as f32;
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
            }
            return finish_box(x0, y0, x1, y1);
        }
        let numbers = array
            .iter()
            .filter_map(|number| number.as_f64())
            .map(|number| number as f32)
            .collect::<Vec<f32>>();
        if numbers.len() < 4 {
            return None;
        }
        let (a, b, c, d) = (numbers[0], numbers[1], numbers[2], numbers[3]);
        if c > a && d > b {
            return finish_box(a, b, c, d);
        }
        return finish_box(a, b, a + c, b + d);
    }
    let object = value.as_object()?;
    let number = |key: &str| -> Option<f32> {
        object
            .get(key)
            .and_then(|value| value.as_f64())
            .map(|value| value as f32)
    };
    if let (Some(x0), Some(y0), Some(x1), Some(y1)) =
        (number("x0"), number("y0"), number("x1"), number("y1"))
    {
        return finish_box(x0, y0, x1, y1);
    }
    if let (Some(left), Some(top), Some(right), Some(bottom)) = (
        number("left"),
        number("top"),
        number("right"),
        number("bottom"),
    ) {
        return finish_box(left, top, right, bottom);
    }
    // BotModels reports each word as left/top plus a width/height (#4000).
    if let (Some(left), Some(top), Some(width), Some(height)) = (
        number("left"),
        number("top"),
        number("width"),
        number("height"),
    ) {
        return finish_box(left, top, left + width, top + height);
    }
    if let (Some(x), Some(y)) = (number("x"), number("y")) {
        let width = number("width").or_else(|| number("w"))?;
        let height = number("height").or_else(|| number("h"))?;
        return finish_box(x, y, x + width, y + height);
    }
    None
}

/// Marks a box normalised when every component already sits in `0.0..=1.0`.
fn finish_box(x0: f32, y0: f32, x1: f32, y1: f32) -> Option<EngineBox> {
    if ![x0, y0, x1, y1].iter().all(|value| value.is_finite()) {
        return None;
    }
    let normalized = [x0, y0, x1, y1]
        .iter()
        .all(|value| *value >= 0.0 && *value <= 1.0);
    Some(EngineBox {
        x0,
        y0,
        x1,
        y1,
        normalized,
    })
}
