use serde_json::{json, Map, Value};

pub const MERGED_KEY: &str = "sheet-a11y-finding-merged";
pub const COLOUR_KEY: &str = "sheet-a11y-finding-color-only";
pub const NOALT_KEY: &str = "sheet-a11y-finding-no-alt";
pub const HEADER_KEY: &str = "sheet-a11y-finding-no-header";

#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub kind: String,
    pub key: String,
    pub fallback: String,
    pub params: Value,
    pub sheet_name: String,
    pub severity: String,
}

fn as_obj(value: &Value) -> Option<&Map<String, Value>> {
    match value {
        Value::Object(map) => Some(map),
        _ => None,
    }
}

fn arr_of<'a>(value: Option<&'a Value>) -> &'a [Value] {
    match value {
        Some(Value::Array(items)) => items.as_slice(),
        _ => &[],
    }
}

fn js_text(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        Value::Bool(flag) => flag.to_string(),
        Value::Number(number) => number.to_string(),
        other => other.to_string(),
    }
}

pub(super) fn text_at(map: &Map<String, Value>, key: &str) -> String {
    match map.get(key) {
        Some(value) => js_text(value),
        None => String::new(),
    }
}

fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::Number(number) => number.as_f64().map(|n| n != 0.0).unwrap_or(false),
        Value::String(text) => !text.is_empty(),
        _ => true,
    }
}

fn first_truthy_text(map: &Map<String, Value>, keys: &[&str]) -> String {
    for key in keys {
        if let Some(value) = map.get(*key) {
            if truthy(value) {
                return js_text(value);
            }
        }
    }
    String::new()
}

fn js_number(value: Option<&Value>) -> f64 {
    match value {
        Some(Value::Number(number)) => number.as_f64().unwrap_or(0.0),
        Some(Value::String(text)) => text.parse::<f64>().unwrap_or(0.0),
        Some(Value::Bool(flag)) => {
            if *flag {
                1.0
            } else {
                0.0
            }
        }
        _ => 0.0,
    }
}

fn cell_ref(row: i64, col: i64) -> String {
    let mut letters = String::new();
    let mut n = col.max(0) + 1;
    while n > 0 {
        let rem = (n - 1) % 26;
        let ch = (65 + rem) as u8 as char;
        letters.insert(0, ch);
        n = (n - 1) / 26;
    }
    format!("{letters}{}", row.max(0) + 1)
}

fn range_ref(rule: &Map<String, Value>) -> String {
    let start = cell_ref(
        js_number(rule.get("start_row")) as i64,
        js_number(rule.get("start_col")) as i64,
    );
    let end = cell_ref(
        js_number(rule.get("end_row")) as i64,
        js_number(rule.get("end_col")) as i64,
    );
    if start == end {
        start
    } else {
        format!("{start}:{end}")
    }
}

fn is_colour_only(style: Option<&Value>) -> bool {
    let empty = Map::new();
    let map = match style {
        Some(value) => as_obj(value).unwrap_or(&empty),
        None => &empty,
    };
    let colour_keys = [
        "color",
        "background",
        "background_color",
        "bg_color",
        "fill",
        "text_color",
    ];
    let other_keys = [
        "icon",
        "pattern",
        "text_decoration",
        "font_weight",
        "border",
        "number_format",
        "label",
        "symbol",
        "font_style",
    ];
    let has_colour = colour_keys
        .iter()
        .any(|key| !text_at(map, key).trim().is_empty());
    let has_other = other_keys
        .iter()
        .any(|key| !text_at(map, key).trim().is_empty());
    has_colour && !has_other
}

fn first_row_has_header(ws: &Map<String, Value>) -> bool {
    let empty = Map::new();
    let data = match ws.get("data") {
        Some(value) => as_obj(value).unwrap_or(&empty),
        None => &empty,
    };
    let mut row_zero = false;
    let mut data_below = false;
    for (key, value) in data {
        let row = match key.split(',').next().and_then(|p| p.parse::<i64>().ok()) {
            Some(row) => row,
            None => continue,
        };
        let cell = match as_obj(value) {
            Some(map) => map,
            None => continue,
        };
        let mut content = text_at(cell, "value");
        if content.is_empty() {
            content = text_at(cell, "formula");
        }
        if content.trim().is_empty() {
            continue;
        }
        if row == 0 {
            row_zero = true;
        } else if row > 0 {
            data_below = true;
        }
    }
    !data_below || row_zero
}

fn finding(
    kind: &str,
    key: &str,
    fallback: &str,
    params: Value,
    sheet_name: &str,
    severity: &str,
) -> Finding {
    Finding {
        kind: kind.to_string(),
        key: key.to_string(),
        fallback: fallback.to_string(),
        params,
        sheet_name: sheet_name.to_string(),
        severity: severity.to_string(),
    }
}

pub fn collect_findings(workbook: &Value, sheet_index: i64) -> Vec<Finding> {
    let mut findings = Vec::new();
    let empty_book = Map::new();
    let book = as_obj(workbook).unwrap_or(&empty_book);
    let sheets = arr_of(book.get("worksheets"));
    if sheets.is_empty() {
        return findings;
    }
    let mut index = sheet_index;
    if index < 0 || index >= sheets.len() as i64 {
        index = 0;
    }
    let empty_ws = Map::new();
    let ws = sheets
        .get(index as usize)
        .and_then(as_obj)
        .unwrap_or(&empty_ws);
    let mut sheet_name = text_at(ws, "name");
    if sheet_name.is_empty() {
        sheet_name = format!("Sheet {}", index + 1);
    }

    for item in arr_of(ws.get("merged_cells")) {
        let map = match as_obj(item) {
            Some(map) => map,
            None => continue,
        };
        findings.push(finding(
            "merged",
            MERGED_KEY,
            "Merged cells at {range} can confuse screen readers; avoid merging in accessible workbooks.",
            json!({ "range": range_ref(map) }),
            &sheet_name,
            "warning",
        ));
    }

    for rule in arr_of(ws.get("conditional_formats")) {
        let map = match as_obj(rule) {
            Some(map) => map,
            None => continue,
        };
        if !is_colour_only(map.get("style")) {
            continue;
        }
        findings.push(finding(
            "color-only",
            COLOUR_KEY,
            "Conditional format at {range} uses colour only; add an icon, label or pattern.",
            json!({ "range": range_ref(map) }),
            &sheet_name,
            "warning",
        ));
    }

    let mut images: Vec<&Value> = Vec::new();
    images.extend(arr_of(ws.get("images")));
    images.extend(arr_of(ws.get("drawings")));
    images.extend(arr_of(book.get("images")));
    for image in images {
        let empty = Map::new();
        let map = as_obj(image).unwrap_or(&empty);
        let alt = first_truthy_text(map, &["alt", "alt_text", "description"]);
        if !alt.trim().is_empty() {
            continue;
        }
        let mut name = first_truthy_text(map, &["name", "id"]);
        if name.is_empty() {
            name = "unnamed".to_string();
        }
        findings.push(finding(
            "no-alt",
            NOALT_KEY,
            "Image {name} has no alternative text.",
            json!({ "name": name }),
            &sheet_name,
            "warning",
        ));
    }

    if !first_row_has_header(ws) {
        findings.push(finding(
            "no-header",
            HEADER_KEY,
            "Worksheet {sheet} has data but no header row.",
            json!({ "sheet": sheet_name }),
            &sheet_name,
            "warning",
        ));
    }
    findings
}

