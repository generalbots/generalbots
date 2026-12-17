//! Rust port of the validateArea/addArea assertions in
//! botui/ui/suite/tests/webtest-sheet-reporting/10_reporting.js.

use super::reporting_model::{parse_range, StateStore};
use super::support::{require_all, require_text, suite};
use regex::Regex;
use serde_json::json;

#[derive(Clone, Debug, PartialEq)]
pub struct AreaValidation {
    pub ok: bool,
    pub key: String,
    pub name: String,
    pub range: String,
}

fn area_id(prefix: &str, now_ms: u64, random: f64) -> String {
    let micro = (random * 100000.0).floor() as u64;
    format!("{prefix}-{}-{}", base36(now_ms), base36(micro))
}

fn base36(mut value: u64) -> String {
    if value == 0 {
        return "0".to_string();
    }
    let mut digits = Vec::new();
    while value > 0 {
        let rem = (value % 36) as u8;
        let ch = if rem < 10 { b'0' + rem } else { b'a' + (rem - 10) };
        digits.push(ch as char);
        value /= 36;
    }
    digits.reverse();
    digits.into_iter().collect()
}

pub fn validate_area(name: &str, range: &str) -> AreaValidation {
    let trimmed_name = name.trim();
    let trimmed_range = range.trim();
    if trimmed_name.is_empty() || trimmed_range.is_empty() {
        return AreaValidation {
            ok: false,
            key: "sheet-rpt-needs-fields".to_string(),
            name: String::new(),
            range: String::new(),
        };
    }
    if parse_range(Some(trimmed_range)).is_none() {
        return AreaValidation {
            ok: false,
            key: "sheet-rpt-invalid-range".to_string(),
            name: String::new(),
            range: String::new(),
        };
    }
    AreaValidation {
        ok: true,
        key: String::new(),
        name: trimmed_name.chars().take(80).collect(),
        range: trimmed_range.to_uppercase(),
    }
}

pub fn add_area(store: &mut StateStore, name: &str, range: &str) -> AreaValidation {
    let valid = validate_area(name, range);
    if !valid.ok {
        return valid;
    }
    let count = area_count(store) as u64;
    let id = area_id("area", 1767225600000 + count, 0.5);
    let item = json!({ "id": id, "name": valid.name, "range": valid.range });
    store.mutate(move |state| {
        if let Some(list) = state.get_mut("printAreas").and_then(|v| v.as_array_mut()) {
            list.push(item);
        }
    });
    valid
}

pub fn area_count(store: &StateStore) -> usize {
    match store.state().get("printAreas").and_then(|v| v.as_array()) {
        Some(items) => items.len(),
        None => 0,
    }
}

pub fn area_name(store: &StateStore, index: usize) -> String {
    let state = store.state();
    let items = match state.get("printAreas").and_then(|v| v.as_array()) {
        Some(found) => found,
        None => return String::new(),
    };
    match items.get(index).and_then(|v| v.get("name")).and_then(|v| v.as_str()) {
        Some(text) => text.to_string(),
        None => String::new(),
    }
}

pub fn area_id_at(store: &StateStore, index: usize) -> String {
    let state = store.state();
    let items = match state.get("printAreas").and_then(|v| v.as_array()) {
        Some(found) => found,
        None => return String::new(),
    };
    match items.get(index).and_then(|v| v.get("id")).and_then(|v| v.as_str()) {
        Some(text) => text.to_string(),
        None => String::new(),
    }
}

pub fn clear_area(store: &mut StateStore, id: &str) {
    store.mutate(|state| {
        if let Some(list) = state.get_mut("printAreas").and_then(|v| v.as_array_mut()) {
            list.retain(|item| item.get("id").and_then(|v| v.as_str()) != Some(id));
        }
    });
}

pub fn clear_areas(store: &mut StateStore) {
    store.mutate(|state| {
        if let Some(object) = state.as_object_mut() {
            object.insert("printAreas".to_string(), json!([]));
        }
    });
}

#[test]
fn reporting_validate_area_rejects_missing_fields_and_bad_ranges() {
    let missing = validate_area("<n>", "");
    assert!(!missing.ok);
    assert_eq!(missing.key, "sheet-rpt-needs-fields");
    let bad = validate_area("<n>", "A1");
    assert!(!bad.ok);
    assert_eq!(bad.key, "sheet-rpt-invalid-range");

    let print = suite("sheet/js/modules-sheet-advanced/54_reporting_print.js");
    require_all(
        &print,
        &[
            "function validateArea(fields) {",
            "var name = String((fields && fields.name) || \"\").trim();",
            "var range = String((fields && fields.range) || \"\").trim();",
            "if (!name || !range) return { ok: false, key: \"sheet-rpt-needs-fields\", fallback: \"Enter a name and a range.\" };",
            "if (!C.parseRange(range)) return { ok: false, key: \"sheet-rpt-invalid-range\", fallback: \"Enter a valid range such as A1:H60.\" };",
        ],
        "validateArea rejection contract",
    );
}

#[test]
fn reporting_validate_area_uppercases_range_and_caps_name() {
    let long_name = "n".repeat(89);
    let valid = validate_area(&long_name, " a1:h60 ");
    assert!(valid.ok);
    assert_eq!(valid.range, "A1:H60");
    assert_eq!(valid.name.chars().count(), 80);
    let print = suite("sheet/js/modules-sheet-advanced/54_reporting_print.js");
    require_text(
        &print,
        "return { ok: true, name: name.slice(0, 80), range: range.toUpperCase() };",
        "validateArea success normalization",
    );
}

#[test]
fn reporting_areas_add_clear_and_clear_all() {
    let mut store = StateStore::new("sheet-A");
    let added = add_area(&mut store, "<one>", "A1:H60");
    assert!(added.ok);
    let id = area_id_at(&store, 0);
    let id_rx = match Regex::new(r"^area-[a-z0-9]+-[a-z0-9]+$") {
        Ok(rx) => rx,
        Err(_) => {
            assert!(false, "bad id regex");
            return;
        }
    };
    assert!(id_rx.is_match(&id), "area id matches shipped pattern: {id}");
    assert!(add_area(&mut store, "<two>", "J1:M20").ok);
    assert_eq!(area_count(&store), 2, "two print areas tracked");
    clear_area(&mut store, &id);
    assert_eq!(area_count(&store), 1, "clearArea removes one entry");
    assert_eq!(area_name(&store, 0), "<two>", "remaining area stays");
    clear_areas(&mut store);
    assert_eq!(area_count(&store), 0, "clearAreas empties the list");

    let print = suite("sheet/js/modules-sheet-advanced/54_reporting_print.js");
    require_all(
        &print,
        &[
            "function makeId(prefix) {",
            "return prefix + \"-\" + Date.now().toString(36) + \"-\" + Math.floor(Math.random() * 1e5).toString(36);",
            "function addArea(fields) {",
            "state.printAreas.push({ id: makeId(\"area\"), name: valid.name, range: valid.range });",
            "function clearArea(id) {",
            "state.printAreas = state.printAreas.filter(function (area) { return area.id !== id; });",
            "function clearAreas() {",
            "C.mutate(function (state) { state.printAreas = []; });",
            "function summary() {",
            "return { count: areas.length, key: \"sheet-rpt-area-summary\", fallback: \"{count} print area(s) defined locally.\" };",
        ],
        "print area management contract",
    );
}
