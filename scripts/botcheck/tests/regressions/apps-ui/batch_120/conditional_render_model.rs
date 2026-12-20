//! Port of botui/ui/suite/tests/webtest-sheet-conditional/11_conditional_render.js.
//! Models sheet/js/modules-sheet-advanced/07_conditional_render.js over a
//! deterministic Rust grid/DOM double.

use serde_json::Value;
use std::collections::HashMap;
pub(super) const RENDER: &str = "sheet/js/modules-sheet-advanced/07_conditional_render.js";

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Style {
    pub(super) background: Option<String>,
    pub(super) color: Option<String>,
}

#[derive(Clone, Debug)]
pub(super) struct Rule {
    start_row: i64,
    end_row: i64,
    start_col: i64,
    end_col: i64,
    rule_type: String,
    pub(super) condition: String,
    pub(super) style: Option<Style>,
}
pub(super) fn s(text: &str) -> Option<String> {
    Some(text.to_string())
}
pub(super) fn st(bg: &str, color: &str) -> Option<Style> {
    Some(Style {
        background: s(bg),
        color: s(color),
    })
}
pub(super) fn make_rule(
    start_row: i64,
    end_row: i64,
    start_col: i64,
    end_col: i64,
    rule_type: &str,
    condition: &str,
    style: Option<Style>,
) -> Rule {
    Rule {
        start_row,
        end_row,
        start_col,
        end_col,
        rule_type: rule_type.to_string(),
        condition: condition.to_string(),
        style,
    }
}

pub(super) const RED: (&str, &str) = ("#f44336", "#ffffff");
pub(super) const GREEN: (&str, &str) = ("#4caf50", "#ffffff");
pub(super) fn red() -> Option<Style> {
    st(RED.0, RED.1)
}
pub(super) fn green() -> Option<Style> {
    st(GREEN.0, GREEN.1)
}

#[derive(Clone, Debug, Default)]
pub(super) struct Cell {
    value: String,
    pub(super) has_comment: bool,
    pub(super) note: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Node {
    pub(super) bg: Option<String>,
    pub(super) color: Option<String>,
    pub(super) dot_count: usize,
    pub(super) comment_count: usize,
    pub(super) title: Option<String>,
    pub(super) row: Option<i64>,
    pub(super) col: Option<i64>,
}
pub(super) struct Grid {
    pub(super) cols: i64,
    pub(super) visible_end: i64,
    pub(super) cells: HashMap<(i64, i64), Cell>,
    pub(super) nodes: HashMap<(i64, i64), Node>,
    pub(super) render_count: usize,
}
pub(super) fn make_grid(rows: i64, cols: i64, visible_end: i64) -> Grid {
    let mut nodes = HashMap::new();
    for r in 0..rows {
        for c in 0..cols {
            nodes.insert((r, c), Node::default());
        }
    }
    Grid {
        cols,
        visible_end,
        cells: HashMap::new(),
        nodes,
        render_count: 0,
    }
}
pub(super) fn set_cell(grid: &mut Grid, row: i64, col: i64, value: &str) {
    grid.cells.insert(
        (row, col),
        Cell {
            value: value.to_string(),
            has_comment: false,
            note: None,
        },
    );
}
pub(super) fn set_note(grid: &mut Grid, row: i64, col: i64, value: &str, note: &str) {
    grid.cells.insert(
        (row, col),
        Cell {
            value: value.to_string(),
            has_comment: true,
            note: Some(note.to_string()),
        },
    );
}
pub(super) fn num(value: &str) -> f64 {
    if value.is_empty() {
        return f64::NAN;
    }
    match value.trim().parse::<f64>() {
        Ok(number) => number,
        Err(_) => f64::NAN,
    }
}
pub(super) fn eval_rule(rule: &Rule, cell_value: &str) -> bool {
    let cond = rule.condition.as_str();
    let cv = cell_value;
    let n = num(cell_value);
    if rule.rule_type == "colorScale" || rule.rule_type == "duplicates" {
        return true;
    }
    if let Some(needle) = cond.strip_prefix("text:contains:") {
        return cv.to_lowercase().contains(&needle.to_lowercase());
    }
    if let Some(needle) = cond.strip_prefix("text:startswith:") {
        return cv.to_lowercase().starts_with(&needle.to_lowercase());
    }
    if let Some(needle) = cond.strip_prefix("text:endswith:") {
        return cv.to_lowercase().ends_with(&needle.to_lowercase());
    }
    if let Some(rest) = cond.strip_prefix("between:") {
        let parts: Vec<&str> = rest.split(':').collect();
        let lo = match parts.first() {
            Some(text) => *text,
            None => "",
        };
        let hi = match parts.get(1) {
            Some(text) => *text,
            None => "",
        };
        let lo = num(lo);
        let hi = num(hi);
        return !n.is_nan() && n >= lo && n <= hi;
    }
    let (op, rhs) = if let Some(rest) = cond.strip_prefix(">=") {
        (">=", rest)
    } else if let Some(rest) = cond.strip_prefix("<=") {
        ("<=", rest)
    } else if let Some(rest) = cond.strip_prefix("<>") {
        ("<>", rest)
    } else if let Some(rest) = cond.strip_prefix('>') {
        (">", rest)
    } else if let Some(rest) = cond.strip_prefix('<') {
        ("<", rest)
    } else if let Some(rest) = cond.strip_prefix('=') {
        ("=", rest)
    } else {
        return false;
    };
    let rhs = rhs.trim();
    if rhs.is_empty() {
        return false;
    }
    let rhs_num = num(rhs);
    if !rhs_num.is_nan() && !n.is_nan() {
        return match op {
            ">" => n > rhs_num,
            "<" => n < rhs_num,
            ">=" => n >= rhs_num,
            "<=" => n <= rhs_num,
            "=" => n == rhs_num,
            "<>" => n != rhs_num,
            _ => false,
        };
    }
    match op {
        ">" => cv > rhs,
        "<" => cv < rhs,
        ">=" => cv >= rhs,
        "<=" => cv <= rhs,
        "=" => cv == rhs,
        "<>" => cv != rhs,
        _ => false,
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct Validation {
    pub(super) validation_type: String,
    pub(super) error_message: Option<String>,
    pub(super) allowed_values: Vec<String>,
    pub(super) value1: Option<i64>,
    pub(super) value2: Option<i64>,
}
pub(super) fn integer_like(text: &str) -> bool {
    let bytes = text.as_bytes();
    if bytes.is_empty() {
        return false;
    }
    let start = if bytes[0] == b'-' { 1 } else { 0 };
    start < bytes.len() && bytes[start..].iter().all(|b| b.is_ascii_digit())
}
pub(super) fn date_like(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes
            .iter()
            .enumerate()
            .all(|(index, byte)| index == 4 || index == 7 || byte.is_ascii_digit())
}
pub(super) fn validate_cell_value(value: &str, rule: &Validation) -> bool {
    match rule.validation_type.as_str() {
        "number" => !value.is_empty() && !num(value).is_nan(),
        "integer" => integer_like(value.trim()),
        "list" => {
            if rule.allowed_values.is_empty() {
                true
            } else {
                rule.allowed_values.iter().any(|item| item == value)
            }
        }
        "date" => date_like(value),
        "text_length" => {
            let len = value.chars().count() as i64;
            let min = match rule.value1 {
                Some(value) => value,
                None => 0,
            };
            let max = match rule.value2 {
                Some(value) => value,
                None => i64::MAX,
            };
            len >= min && len <= max
        }
        _ => true,
    }
}
pub(super) fn validate_edit(
    validations: &HashMap<(i64, i64), Validation>,
    row: i64,
    col: i64,
    value: &str,
    i18n_calls: &mut Vec<(String, String)>,
) -> (bool, Option<String>) {
    let rule = match validations.get(&(row, col)) {
        Some(rule) => rule,
        None => return (true, None),
    };
    let valid = validate_cell_value(value, rule);
    if valid {
        return (true, None);
    }
    let message = match &rule.error_message {
        Some(error) => error.clone(),
        None => {
            let fallback = "Invalid value".to_string();
            i18n_calls.push(("sheet-invalid-value".to_string(), fallback.clone()));
            fallback
        }
    };
    (false, Some(message))
}
pub(super) fn count_in_range(grid: &Grid, rule: &Rule, value: &str) -> usize {
    let mut count = 0usize;
    for r in rule.start_row..=rule.end_row {
        for c in rule.start_col..=rule.end_col {
            let v = match grid.cells.get(&(r, c)) {
                Some(cell) => cell.value.as_str(),
                None => "",
            };
            if v == value {
                count += 1;
            }
        }
    }
    count
}
pub(super) fn apply_style(node: &mut Node, style: &Style) {
    if let Some(background) = &style.background {
        node.bg = Some(background.clone());
    }
    if let Some(color) = &style.color {
        node.color = Some(color.clone());
    }
}
pub(super) fn apply_rules(
    grid: &mut Grid,
    rules: &[Rule],
    validations: &HashMap<(i64, i64), Validation>,
) {
    for rule in rules {
        let from = rule.start_row.max(0);
        let to = rule.end_row.min(grid.visible_end - 1);
        if from > to {
            continue;
        }
        for r in from..=to {
            for c in rule.start_col..=rule.end_col {
                let display = match grid.cells.get(&(r, c)) {
                    Some(cell) => cell.value.clone(),
                    None => continue,
                };
                let mut hit = eval_rule(rule, &display);
                if hit && rule.rule_type == "duplicates" {
                    hit = count_in_range(grid, rule, &display) > 1 && !display.is_empty();
                }
                if !hit {
                    continue;
                }
                if let Some(style) = &rule.style {
                    if let Some(node) = grid.nodes.get_mut(&(r, c)) {
                        apply_style(node, style);
                    }
                }
            }
        }
    }
    let has_vals = !validations.is_empty();
    for r in 0..grid.visible_end {
        for c in 0..grid.cols {
            let key = (r, c);
            let has_val = has_vals && validations.contains_key(&key);
            let (has_comment, note) = match grid.cells.get(&key) {
                Some(cell) => (cell.has_comment || cell.note.is_some(), cell.note.clone()),
                None => (false, None),
            };
            if !has_val && !has_comment {
                continue;
            }
            if let Some(node) = grid.nodes.get_mut(&key) {
                if has_val && node.dot_count == 0 {
                    node.dot_count = 1;
                }
                if has_comment && node.comment_count == 0 {
                    node.comment_count = 1;
                    node.row = Some(r);
                    node.col = Some(c);
                    if let Some(text) = note {
                        node.title = Some(text);
                    }
                }
            }
        }
    }
}
pub(super) fn bg(grid: &Grid, r: i64, c: i64) -> Option<String> {
    grid.nodes
        .get(&(r, c))
        .and_then(|node| node.bg.clone())
}
pub(super) fn clear_styles(grid: &mut Grid) {
    for node in grid.nodes.values_mut() {
        node.bg = None;
        node.color = None;
    }
}
pub(super) fn snapshot(grid: &Grid) -> String {
    let mut out = String::new();
    let mut keys: Vec<(i64, i64)> = grid.nodes.keys().copied().collect();
    keys.sort();
    for key in keys {
        if let Some(node) = grid.nodes.get(&key) {
            let bg_text = match &node.bg {
                Some(text) => text.clone(),
                None => String::new(),
            };
            let color_text = match &node.color {
                Some(text) => text.clone(),
                None => String::new(),
            };
            out.push_str(&format!(
                "{}:{}|{}|{};",
                key.0, key.1, bg_text, color_text
            ));
        }
    }
    out
}
pub(super) fn rule_from_payload(value: &Value) -> Rule {
    let text = |key: &str, default: &str| -> String {
        match value.get(key).and_then(|item| item.as_str()) {
            Some(found) => found.to_string(),
            None => default.to_string(),
        }
    };
    let number = |key: &str| -> i64 {
        match value.get(key).and_then(|item| item.as_i64()) {
            Some(found) => found,
            None => 0,
        }
    };
    let style_value = value.get("style");
    let style_bg = match style_value
        .and_then(|style| style.get("background"))
        .and_then(|item| item.as_str())
    {
        Some(color) => Some(color.to_string()),
        None => None,
    };
    let style_color = match style_value
        .and_then(|style| style.get("color"))
        .and_then(|item| item.as_str())
    {
        Some(color) => Some(color.to_string()),
        None => None,
    };
    Rule {
        start_row: number("start_row"),
        end_row: number("end_row"),
        start_col: number("start_col"),
        end_col: number("end_col"),
        rule_type: text("rule_type", "cellValue"),
        condition: text("condition", ""),
        style: Some(Style {
            background: style_bg,
            color: style_color,
        }),
    }
}

