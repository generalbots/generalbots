//! Rust port of botui/ui/suite/tests/webtest-sheet-reporting/10_reporting.js
//! (core helpers, normalization, storage and escaping).
//! Runtime VM assertions are mirrored by pure-Rust models and static source
//! contracts against 53_reporting_core.js.
use regex::Regex;
use serde_json::{json, Value};
pub const MAX_ITEMS: usize = 200;
pub const CORE_SRC: &str = "sheet/js/modules-sheet-advanced/53_reporting_core.js";
#[derive(Clone, Debug, PartialEq)]
pub struct Margins {
    pub top: f64,
    pub bottom: f64,
    pub left: f64,
    pub right: f64,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    pub left: String,
    pub center: String,
    pub right: String,
}
#[derive(Clone, Debug, PartialEq)]
pub struct ManualBreak {
    pub axis: String,
    pub before: i64,
}
#[derive(Clone, Debug, PartialEq)]
pub struct PageSetup {
    pub orientation: String,
    pub paper: String,
    pub margins: Margins,
    pub scale_mode: String,
    pub fit_to_width: f64,
    pub fit_to_height: f64,
    pub percent: f64,
    pub header: Section,
    pub footer: Section,
    pub header_variant: String,
    pub footer_variant: String,
    pub repeat_rows: String,
    pub repeat_cols: String,
    pub manual_breaks: Vec<ManualBreak>,
    pub page_order: String,
    pub gridlines: bool,
    pub headings: bool,
    pub black_white: bool,
}
pub fn default_setup() -> PageSetup {
    PageSetup {
        orientation: "portrait".to_string(),
        paper: "A4".to_string(),
        margins: Margins { top: 0.5, bottom: 0.5, left: 0.5, right: 0.5 },
        scale_mode: "fit".to_string(),
        fit_to_width: 1.0,
        fit_to_height: 0.0,
        percent: 100.0,
        header: Section { left: String::new(), center: String::new(), right: String::new() },
        footer: Section {
            left: String::new(),
            center: "page".to_string(),
            right: "sheet".to_string(),
        },
        header_variant: "all".to_string(),
        footer_variant: "all".to_string(),
        repeat_rows: String::new(),
        repeat_cols: String::new(),
        manual_breaks: Vec::new(),
        page_order: "down".to_string(),
        gridlines: false,
        headings: false,
        black_white: false,
    }
}
pub fn paper_capacity(paper: &str) -> (i64, i64) {
    match paper {
        "A4" => (8, 45),
        "A3" => (12, 60),
        "Letter" => (9, 42),
        "Legal" => (9, 52),
        _ => (8, 45),
    }
}
fn section_to_json(section: &Section) -> Value {
    json!({ "left": section.left, "center": section.center, "right": section.right })
}
pub fn setup_to_json(setup: &PageSetup) -> Value {
    let breaks: Vec<Value> = setup
        .manual_breaks
        .iter()
        .map(|item| json!({ "axis": item.axis, "before": item.before }))
        .collect();
    json!({
        "orientation": setup.orientation,
        "paper": setup.paper,
        "margins": {
            "top": setup.margins.top, "bottom": setup.margins.bottom,
            "left": setup.margins.left, "right": setup.margins.right
        },
        "scaleMode": setup.scale_mode,
        "fitToWidth": setup.fit_to_width,
        "fitToHeight": setup.fit_to_height,
        "percent": setup.percent,
        "header": section_to_json(&setup.header),
        "footer": section_to_json(&setup.footer),
        "headerVariant": setup.header_variant,
        "footerVariant": setup.footer_variant,
        "repeatRows": setup.repeat_rows,
        "repeatCols": setup.repeat_cols,
        "manualBreaks": breaks,
        "pageOrder": setup.page_order,
        "gridlines": setup.gridlines,
        "headings": setup.headings,
        "blackWhite": setup.black_white,
    })
}
fn js_number(raw: Option<&Value>) -> f64 {
    match raw {
        None => f64::NAN,
        Some(Value::Null) => 0.0,
        Some(Value::Bool(flag)) => {
            if *flag { 1.0 } else { 0.0 }
        }
        Some(Value::Number(number)) => match number.as_f64() {
            Some(value) => value,
            None => f64::NAN,
        },
        Some(Value::String(text)) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                0.0
            } else {
                match trimmed.parse::<f64>() {
                    Ok(value) => value,
                    Err(_) => f64::NAN,
                }
            }
        }
        Some(_) => f64::NAN,
    }
}
fn js_truthy(raw: Option<&Value>) -> bool {
    match raw {
        None | Some(Value::Null) => false,
        Some(Value::Bool(flag)) => *flag,
        Some(Value::Number(number)) => match number.as_f64() {
            Some(value) => value != 0.0 && !value.is_nan(),
            None => false,
        },
        Some(Value::String(text)) => !text.is_empty(),
        Some(_) => true,
    }
}
fn js_string(raw: Option<&Value>) -> String {
    match raw {
        None | Some(Value::Null) => String::new(),
        Some(Value::Bool(flag)) => flag.to_string(),
        Some(Value::Number(number)) => number.to_string(),
        Some(Value::String(text)) => text.clone(),
        Some(_) => String::new(),
    }
}
fn one_of(value: Option<String>, allowed: &[&str], fallback: &str) -> String {
    match value {
        Some(found) if allowed.iter().any(|item| *item == found.as_str()) => found,
        _ => fallback.to_string(),
    }
}
fn number_in(raw: Option<&Value>, min: f64, max: f64, fallback: f64) -> f64 {
    let parsed = js_number(raw);
    if !parsed.is_finite() {
        return fallback;
    }
    parsed.max(min).min(max)
}
fn string_field(raw: Option<&Value>, max: usize) -> String {
    js_string(raw).chars().take(max).collect()
}
pub fn normalize_setup(raw: Option<&Value>) -> PageSetup {
    let mut base = default_setup();
    let parsed = match raw {
        Some(value) if value.is_object() => value,
        _ => return base,
    };
    let text_field = |key: &str| match parsed.get(key) {
        Some(Value::String(text)) => Some(text.clone()),
        _ => None,
    };
    base.orientation = one_of(text_field("orientation"), &["portrait", "landscape"], &base.orientation);
    base.paper = one_of(text_field("paper"), &["A4", "A3", "Letter", "Legal"], &base.paper);
    base.scale_mode = one_of(text_field("scaleMode"), &["fit", "percent"], &base.scale_mode);
    base.fit_to_width = number_in(parsed.get("fitToWidth"), 0.0, 20.0, base.fit_to_width);
    base.fit_to_height = number_in(parsed.get("fitToHeight"), 0.0, 20.0, base.fit_to_height);
    base.percent = number_in(parsed.get("percent"), 10.0, 400.0, base.percent);
    base.header_variant = one_of(
        text_field("headerVariant"),
        &["all", "first", "even", "odd"],
        &base.header_variant,
    );
    base.footer_variant = one_of(
        text_field("footerVariant"),
        &["all", "first", "even", "odd"],
        &base.footer_variant,
    );
    base.page_order = one_of(text_field("pageOrder"), &["down", "over"], &base.page_order);
    if let Some(Value::Object(margins)) = parsed.get("margins") {
        base.margins.top = number_in(margins.get("top"), 0.0, 3.0, base.margins.top);
        base.margins.bottom = number_in(margins.get("bottom"), 0.0, 3.0, base.margins.bottom);
        base.margins.left = number_in(margins.get("left"), 0.0, 3.0, base.margins.left);
        base.margins.right = number_in(margins.get("right"), 0.0, 3.0, base.margins.right);
    }
    if let Some(Value::Object(header)) = parsed.get("header") {
        base.header.left = string_field(header.get("left"), 120);
        base.header.center = string_field(header.get("center"), 120);
        base.header.right = string_field(header.get("right"), 120);
    }
    if let Some(Value::Object(footer)) = parsed.get("footer") {
        base.footer.left = string_field(footer.get("left"), 120);
        base.footer.center = string_field(footer.get("center"), 120);
        base.footer.right = string_field(footer.get("right"), 120);
    }
    base.repeat_rows = string_field(parsed.get("repeatRows"), 40);
    base.repeat_cols = string_field(parsed.get("repeatCols"), 40);
    if let Some(Value::Array(items)) = parsed.get("manualBreaks") {
        let mut breaks = Vec::new();
        for item in items {
            if breaks.len() >= 50 {
                break;
            }
            let object = match item.as_object() {
                Some(found) => found,
                None => continue,
            };
            let axis = match object.get("axis").and_then(Value::as_str) {
                Some("col") => "col",
                Some("row") => "row",
                _ => continue,
            };
            let before = match object.get("before").and_then(Value::as_i64) {
                Some(value) if value >= 0 => value,
                _ => continue,
            };
            breaks.push(ManualBreak { axis: axis.to_string(), before });
        }
        base.manual_breaks = breaks;
    }
    base.gridlines = js_truthy(parsed.get("gridlines"));
    base.headings = js_truthy(parsed.get("headings"));
    base.black_white = js_truthy(parsed.get("blackWhite"));
    base
}
pub fn empty_state() -> Value {
    json!({
        "version": 1,
        "localOnly": false,
        "printAreas": [],
        "pageSetup": setup_to_json(&default_setup()),
        "dashboards": [],
        "schedules": [],
    })
}
pub fn normalize_state(raw: Option<&Value>) -> Value {
    let mut base = empty_state();
    let parsed = match raw {
        Some(value) if value.is_object() => value,
        _ => return base,
    };
    let object = match base.as_object_mut() {
        Some(found) => found,
        None => return base,
    };
    for key in ["printAreas", "dashboards", "schedules"] {
        if let Some(Value::Array(items)) = parsed.get(key) {
            let sliced: Vec<Value> = items.iter().take(MAX_ITEMS).cloned().collect();
            object.insert(key.to_string(), Value::Array(sliced));
        }
    }
    let setup = normalize_setup(parsed.get("pageSetup"));
    object.insert("pageSetup".to_string(), setup_to_json(&setup));
    base
}
#[derive(Clone, Debug)]
pub struct StateStore {
    pub sheet_id: String,
    pub stored: Option<String>,
}
impl StateStore {
    pub fn new(sheet_id: &str) -> Self {
        StateStore { sheet_id: sheet_id.to_string(), stored: None }
    }
    pub fn storage_key(&self) -> String {
        format!("gb-sheet-reporting:{}", self.sheet_id)
    }
    pub fn state(&self) -> Value {
        let raw = match &self.stored {
            Some(text) => text,
            None => return empty_state(),
        };
        match serde_json::from_str::<Value>(raw) {
            Ok(parsed) => normalize_state(Some(&parsed)),
            Err(_) => empty_state(),
        }
    }
    pub fn save(&mut self, next: &Value) -> bool {
        match serde_json::to_string(next) {
            Ok(text) => {
                self.stored = Some(text);
                true
            }
            Err(_) => false,
        }
    }
    pub fn mutate<F, R>(&mut self, callback: F) -> R
    where
        F: FnOnce(&mut Value) -> R,
    {
        let mut current = self.state();
        let result = callback(&mut current);
        self.save(&current);
        result
    }
}
pub fn col_to_number(input: Option<&str>) -> i64 {
    let upper = match input {
        Some(text) => text.to_uppercase(),
        None => String::new(),
    };
    let mut value: i64 = 0;
    for ch in upper.chars() {
        let code = ch as i64 - 64;
        if !(1..=26).contains(&code) {
            return -1;
        }
        value = value * 26 + code;
    }
    if value > 0 { value - 1 } else { -1 }
}
pub fn number_to_col(index: i64) -> String {
    let mut value = index.max(0) + 1;
    let mut out = String::new();
    while value > 0 {
        let remainder = (value - 1) % 26;
        let letter = char::from(b'A' + remainder as u8);
        out.insert(0, letter);
        value = (value - 1) / 26;
    }
    out
}
#[derive(Clone, Debug, PartialEq)]
pub struct Range {
    pub sheet: String,
    pub start_col: i64,
    pub end_col: i64,
    pub start_row: i64,
    pub end_row: i64,
    pub cols: i64,
    pub rows: i64,
}
pub fn parse_range(value: Option<&str>) -> Option<Range> {
    let raw = match value {
        Some(text) => text.trim().to_uppercase(),
        None => String::new(),
    };
    let rx = match Regex::new(r"^(?:([A-Z0-9_]+)!)?([A-Z]+[1-9][0-9]*):([A-Z]+[1-9][0-9]*)$") {
        Ok(found) => found,
        Err(_) => return None,
    };
    let caps = match rx.captures(&raw) {
        Some(found) => found,
        None => return None,
    };
    let sheet = match caps.get(1) {
        Some(found) => found.as_str().to_string(),
        None => String::new(),
    };
    let first = match caps.get(2) {
        Some(found) => found.as_str().to_string(),
        None => return None,
    };
    let last = match caps.get(3) {
        Some(found) => found.as_str().to_string(),
        None => return None,
    };
    let ref_rx = match Regex::new(r"^([A-Z]+)([1-9][0-9]*)$") {
        Ok(found) => found,
        Err(_) => return None,
    };
    let first_caps = match ref_rx.captures(&first) {
        Some(found) => found,
        None => return None,
    };
    let last_caps = match ref_rx.captures(&last) {
        Some(found) => found,
        None => return None,
    };
    let c1 = col_to_number(first_caps.get(1).map(|m| m.as_str()));
    let c2 = col_to_number(last_caps.get(1).map(|m| m.as_str()));
    if c1 < 0 || c2 < 0 {
        return None;
    }
    let r1 = match first_caps.get(2).and_then(|m| m.as_str().parse::<i64>().ok()) {
        Some(value) => value - 1,
        None => return None,
    };
    let r2 = match last_caps.get(2).and_then(|m| m.as_str().parse::<i64>().ok()) {
        Some(value) => value - 1,
        None => return None,
    };
    Some(Range {
        sheet,
        start_col: c1.min(c2),
        end_col: c1.max(c2),
        start_row: r1.min(r2),
        end_row: r1.max(r2),
        cols: (c2 - c1).abs() + 1,
        rows: (r2 - r1).abs() + 1,
    })
}
pub fn escape_html(value: Option<&str>) -> String {
    let raw = match value {
        Some(text) => text,
        None => "",
    };
    raw.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
