//! Rust port of the core helper assertions in
//! botui/ui/suite/tests/webtest-sheet-structured/10_structured.js.
//! Runtime VM assertions are mirrored by pure-Rust models and static source
//! contracts against 38_structured_core.js and its sibling modules.

use super::support::{require_all, require_text, suite};
use regex::Regex;
use serde_json::{json, Value};

const CORE_SRC: &str = "sheet/js/modules-sheet-advanced/38_structured_core.js";
const COMMIT_SRC: &str = "sheet/js/modules-sheet-advanced/38a_structured_commit.js";
const SPARK_SRC: &str = "sheet/js/modules-sheet-advanced/39_structured_sparklines.js";
const SLICER_SRC: &str = "sheet/js/modules-sheet-advanced/40_structured_slicer.js";
const GOAL_SRC: &str = "sheet/js/modules-sheet-advanced/41_structured_goalseek.js";
const SCENARIOS_SRC: &str = "sheet/js/modules-sheet-advanced/42_structured_scenarios.js";

#[derive(Clone, Debug, PartialEq)]
pub struct StructuredRange {
    pub start_col: i64,
    pub start_row: i64,
    pub end_col: i64,
    pub end_row: i64,
}

pub fn parse_ref(input: Option<&str>) -> Option<(i64, i64)> {
    let text = match input {
        Some(found) => found.trim(),
        None => return None,
    };
    let rx = match Regex::new(r"^\$?([A-Za-z]{1,3})\$?([0-9]+)$") {
        Ok(found) => found,
        Err(_) => return None,
    };
    let caps = match rx.captures(text) {
        Some(found) => found,
        None => return None,
    };
    let letters = match caps.get(1) {
        Some(found) => found.as_str().to_uppercase(),
        None => return None,
    };
    let digits = match caps.get(2) {
        Some(found) => found.as_str(),
        None => return None,
    };
    let mut col: i64 = 0;
    for ch in letters.chars() {
        col = col * 26 + (ch as i64 - 64);
    }
    let row = match digits.parse::<i64>() {
        Ok(value) => value,
        Err(_) => return None,
    };
    if row < 1 || col > 16384 {
        return None;
    }
    Some((col - 1, row - 1))
}

pub fn parse_range(input: Option<&str>) -> Option<StructuredRange> {
    let text = match input {
        Some(found) => found,
        None => return None,
    };
    let parts: Vec<&str> = text.trim().split('!').collect();
    let last = match parts.last() {
        Some(found) => *found,
        None => return None,
    };
    let refs: Vec<&str> = last.split(':').collect();
    if refs.len() != 2 {
        return None;
    }
    let a = match parse_ref(Some(refs[0])) {
        Some(found) => found,
        None => return None,
    };
    let b = match parse_ref(Some(refs[1])) {
        Some(found) => found,
        None => return None,
    };
    Some(StructuredRange {
        start_col: a.0.min(b.0),
        start_row: a.1.min(b.1),
        end_col: a.0.max(b.0),
        end_row: a.1.max(b.1),
    })
}

pub fn col_name(index: i64) -> String {
    let mut n = index + 1;
    let mut out = String::new();
    while n > 0 {
        let rem = (n - 1) % 26;
        let letter = char::from(b'A' + rem as u8);
        out.insert(0, letter);
        n = (n - 1) / 26;
    }
    out
}

pub fn ref_of(row: i64, col: i64) -> String {
    format!("{}{}", col_name(col), row + 1)
}

pub enum NumInput<'a> {
    Missing,
    Null,
    Bool(bool),
    Number(f64),
    Text(&'a str),
}

pub fn numeric(value: NumInput<'_>) -> Option<f64> {
    let raw = match value {
        NumInput::Missing | NumInput::Null | NumInput::Bool(_) => return None,
        NumInput::Number(number) => {
            if !number.is_finite() {
                return None;
            }
            number.to_string()
        }
        NumInput::Text(text) => {
            if text.is_empty() {
                return None;
            }
            text.replace(',', "")
        }
    };
    match raw.replace(',', "").parse::<f64>() {
        Ok(parsed) if parsed.is_finite() => Some(parsed),
        _ => None,
    }
}

pub fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

#[derive(Clone, Debug, Default)]
pub struct StructuredStore {
    pub stored: Option<String>,
}

pub fn structured_empty() -> Value {
    json!({ "sparklines": [], "slicers": [], "scenarios": [], "localOnly": true })
}

pub fn structured_normalize(raw: &str) -> Value {
    let parsed = match serde_json::from_str::<Value>(raw) {
        Ok(found) => found,
        Err(_) => return structured_empty(),
    };
    let mut base = structured_empty();
    let object = match base.as_object_mut() {
        Some(found) => found,
        None => return structured_empty(),
    };
    for key in ["sparklines", "slicers", "scenarios"] {
        if let Some(Value::Array(items)) = parsed.get(key) {
            object.insert(key.to_string(), Value::Array(items.clone()));
        }
    }
    base
}

impl StructuredStore {
    pub fn storage_key(&self) -> String {
        "gb-sheet-structured:current".to_string()
    }

    pub fn state(&self) -> Value {
        match &self.stored {
            Some(raw) => structured_normalize(raw),
            None => structured_empty(),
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

#[test]
fn structured_core_and_feature_exports() {
    let core = suite(CORE_SRC);
    for name in [
        "t", "state", "save", "mutate", "parseRef", "parseRange", "colName", "refOf",
        "cellData", "cellValue", "numeric", "escapeHtml", "createDialog", "setStatus", "notify",
    ] {
        require_text(&core, &format!("    {name}: {name},"), "core helper export");
    }
    let commit = suite(COMMIT_SRC);
    require_text(&commit, "S.writeValue = writeValue;", "commit installs writeValue");
    require_text(&commit, "S.writeValues = writeValues;", "commit installs writeValues");

    let spark = suite(SPARK_SRC);
    for needle in [
        "open: openList,",
        "openEditor: open,",
        "svg: sparklineSvg,",
        "values: numericValues,",
        "repaint: function () { ensureObserver(); scheduleRepaint(); },",
        "window.SheetStructuredSparklines = {",
    ] {
        require_text(&spark, needle, "sparklines entry point");
    }
    let slicer = suite(SLICER_SRC);
    for needle in [
        "open: openList,", "table: readTable,", "openSlicer: openSlicer }",
        "window.SheetStructuredSlicer = {",
    ] {
        require_text(&slicer, needle, "slicer entry point");
    }
    let goal = suite(GOAL_SRC);
    for needle in [
        "open: open,", "solve: Solver.solve,", "simpleModel: Solver.simpleModel,",
        "window.SheetStructuredGoalSeek = {",
    ] {
        require_text(&goal, needle, "goal seek entry point");
    }
    let scenarios = suite(SCENARIOS_SRC);
    for needle in [
        "open: open,", "apply: applyScenario,", "capture: capture }",
        "window.SheetStructuredScenarios = {",
    ] {
        require_text(&scenarios, needle, "scenarios entry point");
    }
}

#[test]
fn structured_parse_ref_resolves_and_rejects_edges() {
    assert_eq!(parse_ref(Some("A1")), Some((0, 0)));
    assert_eq!(parse_ref(Some("$B$7")), Some((1, 6)));
    assert_eq!(parse_ref(Some("AA3")), Some((26, 2)));
    for bad in [None, Some(""), Some("A"), Some("1A"), Some("A-1")] {
        assert_eq!(parse_ref(bad), None, "malformed reference rejected");
    }
    assert_eq!(parse_ref(Some("A0")), None, "row zero rejected");
    assert_eq!(parse_ref(Some("XFE1")), None, "column beyond XFD rejected");
    assert!(parse_ref(Some("XFD1")).is_some(), "last valid column XFD accepted");
    assert!(parse_ref(Some("A1")).is_some(), "first valid cell accepted");

    let core = suite(CORE_SRC);
    require_all(
        &core,
        &[
            "function parseRef(ref) {",
            "if (typeof ref !== \"string\") return null;",
            "const match = /^\\$?([A-Za-z]{1,3})\\$?([0-9]+)$/.exec(ref.trim());",
            "return (parseInt(match[2], 10) < 1 || col > 16384) ? null : { col: col - 1, row: parseInt(match[2], 10) - 1 };",
        ],
        "parseRef contract",
    );
}

#[test]
fn structured_parse_range_and_column_round_trip() {
    assert_eq!(
        parse_range(Some("Sheet!C3:A1")),
        Some(StructuredRange { start_col: 0, start_row: 0, end_col: 2, end_row: 2 })
    );
    assert_eq!(parse_range(Some("A1")), None, "single cell rejected as range");
    assert_eq!(parse_range(Some("nonsense")), None, "invalid range rejected");
    assert_eq!(parse_range(None), None, "null range rejected");

    for (index, name) in [(0_i64, "A"), (25, "Z"), (26, "AA"), (27, "AB"), (701, "ZZ")] {
        assert_eq!(col_name(index), name, "colName({index})");
        assert_eq!(ref_of(0, index), format!("{name}1"), "refOf({index})");
    }

    let core = suite(CORE_SRC);
    require_all(
        &core,
        &[
            "function parseRange(text) {",
            "const parts = text.trim().split(\"!\");",
            "const refs = parts[parts.length - 1].split(\":\");",
            "if (refs.length !== 2) return null;",
            "start: { row: Math.min(a.row, b.row), col: Math.min(a.col, b.col) },",
            "function colName(index) {",
            "function refOf(row, col) {",
            "return colName(col) + (row + 1);",
        ],
        "parseRange/column contract",
    );
}

#[test]
fn structured_numeric_and_escape_html() {
    assert_eq!(numeric(NumInput::Text("1,234")), Some(1234.0));
    assert_eq!(numeric(NumInput::Number(0.0)), Some(0.0));
    assert_eq!(numeric(NumInput::Text("")), None);
    assert_eq!(numeric(NumInput::Null), None);
    assert_eq!(numeric(NumInput::Missing), None);
    assert_eq!(numeric(NumInput::Bool(true)), None);
    assert_eq!(numeric(NumInput::Text("abc")), None);
    assert_eq!(numeric(NumInput::Number(f64::NAN)), None);
    assert_eq!(
        escape_html("<a & \"b\" 'c'>"),
        "&lt;a &amp; &quot;b&quot; &#39;c&#39;&gt;"
    );
    let core = suite(CORE_SRC);
    require_all(
        &core,
        &[
            "function numeric(value) {",
            "if (value === \"\" || value === null || value === undefined || typeof value === \"boolean\") return null;",
            "const n = Number(String(value).replace(/,/g, \"\"));",
            "return Number.isFinite(n) ? n : null;",
            "function escapeHtml(value) {",
            ".replace(/&/g, \"&amp;\").replace(/</g, \"&lt;\").replace(/>/g, \"&gt;\")",
            ".replace(/\"/g, \"&quot;\").replace(/'/g, \"&#39;\");",
        ],
        "numeric/escapeHtml contract",
    );
}

#[test]
fn structured_state_empty_mutate_and_malformed_fallback() {
    let mut store = StructuredStore::default();
    assert_eq!(store.storage_key(), "gb-sheet-structured:current");
    let initial = store.state();
    assert_eq!(initial.get("sparklines").and_then(Value::as_array).map(|v| v.len()), Some(0));
    assert_eq!(initial.get("slicers").and_then(Value::as_array).map(|v| v.len()), Some(0));
    assert_eq!(initial.get("scenarios").and_then(Value::as_array).map(|v| v.len()), Some(0));
    assert_eq!(initial.get("localOnly").and_then(Value::as_bool), Some(true));

    store.mutate(|state| {
        if let Some(list) = state.get_mut("scenarios").and_then(|v| v.as_array_mut()) {
            list.push(json!({ "id": "sc-1", "name": "Base", "values": [] }));
        }
    });
    store.mutate(|state| {
        if let Some(first) = state
            .get_mut("scenarios")
            .and_then(|v| v.as_array_mut())
            .and_then(|list| list.get_mut(0))
            .and_then(|entry| entry.as_object_mut())
        {
            first.insert("name".to_string(), json!("Renamed"));
        }
    });
    let state = store.state();
    let scenarios = match state.get("scenarios").and_then(Value::as_array) {
        Some(items) => items.clone(),
        None => Vec::new(),
    };
    assert_eq!(scenarios.len(), 1);
    assert_eq!(
        scenarios.get(0).and_then(|entry| entry.get("name")).and_then(Value::as_str),
        Some("Renamed")
    );

    let mut malformed = StructuredStore { stored: Some("{broken".to_string()) };
    let broken = malformed.state();
    assert_eq!(
        broken.get("scenarios").and_then(Value::as_array).map(|items| items.len()),
        Some(0)
    );
    malformed.stored = None;
    assert_eq!(malformed.state(), structured_empty());

    let core = suite(CORE_SRC);
    require_all(
        &core,
        &[
            "function storageKey() {",
            "return \"gb-sheet-structured:\" + sheetId();",
            "function emptyState() {",
            "return { sparklines: [], slicers: [], scenarios: [], localOnly: true };",
            "function state() {",
            "const parsed = JSON.parse(raw);",
            "[\"sparklines\", \"slicers\", \"scenarios\"].forEach(function (name) {",
            "function save(next) {",
            "function mutate(fn) {",
            "const result = fn(current);",
            "save(current);",
            "return result;",
        ],
        "structured state contract",
    );
}
