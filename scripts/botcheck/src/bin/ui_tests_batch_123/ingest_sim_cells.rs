use super::ingest_model::{
    cell_at, cell_key, cell_label, col_name, detect_profile, escape_html, is_data_row, is_low,
    is_unreadable, reviewable_cells, simulate_parse, to_number, Parse, MAX_FILES, MAX_OVERRIDES,
    THRESHOLD,
};
use super::ingest_state::{empty_state, ensure_parse, storage_key_for};
use super::support::{read, require_match, require_text};
use serde_json::{json, Value};
use std::collections::BTreeSet;

const CORE: &str = "botui/ui/suite/sheet/js/modules-sheet-advanced/59_ingest_core.js";
const SIM: &str = "botui/ui/suite/sheet/js/modules-sheet-advanced/59a_ingest_sim.js";
const CELLS: &str = "botui/ui/suite/sheet/js/modules-sheet-advanced/59b_ingest_cells.js";

fn empty_state_json() -> Value {
    json!({
        "version": 1,
        "localOnly": true,
        "activeFileId": "stmt",
        "files": [
            {"id": "stmt", "name": "march-statement.pdf", "status": "queued", "error": ""},
            {"id": "inv", "name": "invoice-batch.pdf", "status": "queued", "error": ""},
            {"id": "photo", "name": "receipt-photo.png", "status": "queued", "error": ""},
            {"id": "bad", "name": "corrupt-scan.pdf", "status": "queued", "error": ""}
        ],
        "parses": {},
        "mappings": {},
        "confirmations": {},
        "overrides": [],
        "preview": Value::Null,
        "policy": {
            "retainDays": 30,
            "ocrStored": true,
            "ocrText": "01/03/2026 OPENING BALANCE 1000.00 | 03/03/2026 OFFICE SUPPLIES 120.50",
            "lastRemoved": Value::Null
        }
    })
}

fn js_number(value: &Value) -> Option<f64> {
    match value {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                Some(0.0)
            } else {
                match trimmed.parse::<f64>() {
                    Ok(parsed) if parsed.is_finite() => Some(parsed),
                    _ => None,
                }
            }
        }
        Value::Bool(flag) => Some(if *flag { 1.0 } else { 0.0 }),
        Value::Null => Some(0.0),
        _ => None,
    }
}

fn clamp_days(value: &Value, fallback: i32) -> i32 {
    match js_number(value) {
        Some(parsed) => {
            let floored = parsed.floor() as i64;
            floored.clamp(1, 3650) as i32
        }
        None => fallback,
    }
}

fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::Number(number) => match number.as_f64() {
            Some(value) => value != 0.0,
            None => false,
        },
        Value::String(text) => !text.is_empty(),
        _ => true,
    }
}

fn string_value(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        Value::Bool(flag) => flag.to_string(),
        _ => String::new(),
    }
}

fn normalize_json(parsed: &Value) -> Value {
    let base = empty_state_json();
    let object = match parsed.as_object() {
        Some(object) => object,
        None => return base,
    };
    let mut out = base;
    if let Some(files) = object.get("files").and_then(|value| value.as_array()) {
        let mut mapped = Vec::new();
        for file in files {
            let item = match file.as_object() {
                Some(item) => item,
                None => continue,
            };
            let id = match item.get("id").and_then(|value| value.as_str()) {
                Some(id) => id,
                None => continue,
            };
            let id_value: String = id.chars().take(60).collect();
            let name_raw = match item.get("name") {
                Some(Value::String(text)) if !text.is_empty() => text.clone(),
                _ => id_value.clone(),
            };
            let name_value: String = name_raw.chars().take(160).collect();
            let status_raw = item.get("status").and_then(|value| value.as_str());
            let status = super::ingest_model::one_of(
                status_raw,
                &["queued", "parsing", "review", "ready", "failed"],
                "queued",
            );
            let error_raw = match item.get("error") {
                Some(Value::String(text)) => text.clone(),
                _ => String::new(),
            };
            let error_value: String = error_raw.chars().take(200).collect();
            mapped.push(json!({
                "id": id_value,
                "name": name_value,
                "status": status,
                "error": error_value
            }));
            if mapped.len() == MAX_FILES {
                break;
            }
        }
        out["files"] = Value::Array(mapped);
    }
    if let Some(parses) = object.get("parses").filter(|value| value.is_object()) {
        out["parses"] = parses.clone();
    }
    if let Some(mappings) = object.get("mappings").filter(|value| value.is_object()) {
        out["mappings"] = mappings.clone();
    }
    if let Some(confirmations) = object
        .get("confirmations")
        .filter(|value| value.is_object())
    {
        out["confirmations"] = confirmations.clone();
    }
    if let Some(overrides) = object.get("overrides").and_then(|value| value.as_array()) {
        let selected: Vec<Value> = overrides.iter().take(MAX_OVERRIDES).cloned().collect();
        out["overrides"] = Value::Array(selected);
    }
    if let Some(preview) = object.get("preview").filter(|value| value.is_object()) {
        out["preview"] = preview.clone();
    }
    if let Some(policy) = object.get("policy").and_then(|value| value.as_object()) {
        let retain = match policy.get("retainDays") {
            Some(value) => clamp_days(value, 30),
            None => 30,
        };
        let stored = match policy.get("ocrStored") {
            Some(value) => truthy(value),
            None => false,
        };
        let text_raw = match policy.get("ocrText") {
            Some(value) => string_value(value),
            None => String::new(),
        };
        let ocr_text: String = text_raw.chars().take(4000).collect();
        let last_removed = match policy.get("lastRemoved") {
            Some(value) if truthy(value) => Value::String(string_value(value)),
            _ => Value::Null,
        };
        out["policy"] = json!({
            "retainDays": retain,
            "ocrStored": stored,
            "ocrText": ocr_text,
            "lastRemoved": last_removed
        });
    }
    if let Some(active) = object.get("activeFileId").and_then(|value| value.as_str()) {
        out["activeFileId"] = Value::String(active.to_string());
    }
    out
}

#[test]
fn all_nine_shipped_ingest_namespaces_install_into_one_sandbox() {
    let module_dir = "botui/ui/suite/sheet/js/modules-sheet-advanced/";
    let namespaces = [
        ("59_ingest_core.js", "window.SheetIngestCore = {"),
        ("59a_ingest_sim.js", "window.SheetIngestSim = {"),
        ("60_ingest_preview.js", "window.SheetIngestPreview = {"),
        ("61_ingest_map.js", "window.SheetIngestMap = {"),
        ("62_ingest_review.js", "window.SheetIngestReview = {"),
        ("63_ingest_batch.js", "window.SheetIngestBatch = {"),
        ("64_ingest_policy.js", "window.SheetIngestPolicy = {"),
        ("65_ingest_boot.js", "window.SheetIngest = {"),
    ];
    for (file, marker) in namespaces {
        let source = read(&format!("{module_dir}{file}"));
        require_text(&source, marker, &format!("{file} installs namespace"));
    }
    let core = read(CORE);
    let cells = read(CELLS);
    let combined = format!("{core}\n{cells}");
    for name in [
        "t", "sheetId", "storageKey", "state", "save", "mutate", "emptyState", "normalize",
        "oneOf", "clampDays", "element", "escapeHtml", "focusables", "setStatus", "makeDialog",
        "colName", "cellLabel", "cellAt", "isLow", "isUnreadable", "cellKey", "overrideFor",
        "isConfirmed", "isResolved", "effectiveValue", "formulaBlocked", "toNumber",
        "columnTypes", "detectProfile", "isDataRow", "runningBalance",
    ] {
        require_match(
            &combined,
            &format!(r"function\s+{name}\s*\("),
            &format!("core helper {name} is defined"),
        );
    }
    require_text(&core, "var THRESHOLD = 0.85;", "threshold constant");
    require_text(&core, "var MAX_FILES = 12;", "max files constant");
    require_text(&core, "var MAX_OVERRIDES = 200;", "max overrides constant");
    assert_eq!(THRESHOLD, 0.85);
    assert_eq!(MAX_FILES, 12);
    assert_eq!(MAX_OVERRIDES, 200);
}

#[test]
fn default_state_is_workbook_scoped_local_only_and_deterministic() {
    let state = empty_state();
    assert!(state.local_only);
    assert_eq!(state.version, 1);
    assert_eq!(state.active_file_id, "stmt");
    let ids: Vec<&str> = state.files.iter().map(|file| file.id.as_str()).collect();
    assert_eq!(ids, vec!["stmt", "inv", "photo", "bad"]);
    assert!(state
        .files
        .iter()
        .all(|file| file.status == "queued" && file.error.is_empty()));
    assert!(state.overrides.is_empty());
    assert!(state.preview.is_none());
    assert_eq!(state.policy.retain_days, 30);
    assert!(state.policy.ocr_stored);
    match state.policy.ocr_text.find("OPENING BALANCE") {
        Some(index) => assert!(index > 0, "opening balance marker should not be first"),
        None => assert!(false, "default OCR text must include OPENING BALANCE"),
    }
    assert_eq!(storage_key_for("sheet-A"), "gb-sheet-ingest:sheet-A");
    let core = read(CORE);
    require_text(&core, "\"gb-sheet-ingest:\" + sheetId()", "storage key prefix");
}

#[test]
fn normalize_clamps_enums_lengths_and_policy_values_from_untrusted_state() {
    let files: Vec<Value> = (0..20)
        .map(|index| json!({"id": format!("f{index}"), "status": "bogus", "name": Value::Null}))
        .collect();
    let overrides: Vec<Value> = (0..300)
        .map(|index| json!({"key": format!("k{index}")}))
        .collect();
    let ocr_text = "x".repeat(4999);
    let input = json!({
        "files": files,
        "overrides": overrides,
        "policy": {"retainDays": 99999, "ocrStored": "yes", "ocrText": ocr_text},
        "activeFileId": 42
    });
    let result = normalize_json(&input);
    assert_eq!(
        result["files"].as_array().map(|items| items.len()),
        Some(12)
    );
    assert_eq!(result["files"][0]["status"].as_str(), Some("queued"));
    assert_eq!(result["files"][0]["name"].as_str(), Some("f0"));
    assert_eq!(
        result["overrides"].as_array().map(|items| items.len()),
        Some(200)
    );
    assert_eq!(result["policy"]["retainDays"].as_i64(), Some(3650));
    assert_eq!(result["policy"]["ocrStored"].as_bool(), Some(true));
    assert_eq!(
        result["policy"]["ocrText"]
            .as_str()
            .map(|text| text.chars().count()),
        Some(4000)
    );
    assert_eq!(result["activeFileId"].as_str(), Some("stmt"));
    assert_eq!(clamp_days(&json!("abc"), 7), 7);
    assert_eq!(clamp_days(&json!(-4), 7), 1);
    let core = read(CORE);
    require_text(&core, ".slice(0, MAX_FILES)", "normalize clamps files");
    require_text(&core, ".slice(0, MAX_OVERRIDES)", "normalize clamps overrides");
    require_text(&core, "Math.min(3650, Math.max(1, Math.floor(parsed)))", "clampDays bounds");
}

#[test]
fn normalize_returns_fresh_safe_defaults_for_malformed_input() {
    let expected = empty_state_json();
    assert_eq!(normalize_json(&Value::Null), expected);
    assert_eq!(normalize_json(&json!("bad")), expected);
    assert_eq!(normalize_json(&json!(7)), expected);
}

#[test]
fn simulate_parse_builds_a_three_page_bank_fixture_with_structure_tags() {
    let parse = simulate_parse("march-statement.pdf");
    assert_eq!(parse.kind, "bank");
    assert_eq!(parse.pages, 3);
    assert_eq!(parse.rows.len(), 10);
    let headers: Vec<&str> = parse
        .columns
        .iter()
        .map(|column| column.header.as_str())
        .collect();
    assert_eq!(
        headers,
        vec!["Date", "Description", "Debit", "Credit", "Balance"]
    );
    let targets: Vec<&str> = parse
        .columns
        .iter()
        .map(|column| column.target.as_str())
        .collect();
    assert_eq!(
        targets,
        vec!["date", "text", "currency", "currency", "currency"]
    );
    let structures: Vec<(&str, usize, i32, usize, usize)> = parse
        .structures
        .iter()
        .map(|item| {
            (
                item.kind.as_str(),
                item.row,
                item.page,
                item.col,
                item.col_span,
            )
        })
        .collect();
    assert_eq!(
        structures,
        vec![
            ("subtotal", 6, 2, 0, 1),
            ("merged", 6, 2, 1, 2),
            ("repeated-header", 7, 3, 0, 5),
        ]
    );
    let mut pages = BTreeSet::new();
    for row in &parse.rows {
        for item in row {
            pages.insert(item.page);
        }
    }
    let page_list: Vec<i32> = pages.into_iter().collect();
    assert_eq!(page_list, vec![1, 2, 3]);
    let sim = read(SIM);
    require_match(
        &sim,
        r"return /invoice/i\.test\(String\(name \|\| \"\"\)\) \? invoiceParse\(name\) : statementParse\(name\);",
        "simulateParse selects invoice by name",
    );
}

#[test]
fn simulate_parse_selects_the_invoice_fixture_by_name_and_keeps_its_flags() {
    let parse = simulate_parse("invoice-batch.pdf");
    assert_eq!(parse.kind, "invoice");
    assert_eq!(parse.pages, 1);
    assert_eq!(parse.rows.len(), 3);
    assert!(parse.structures.is_empty());
    let targets: Vec<&str> = parse
        .columns
        .iter()
        .map(|column| column.target.as_str())
        .collect();
    assert_eq!(targets, vec!["text", "number", "currency", "currency"]);
    assert_eq!(parse.rows[2][3].confidence, 0.2);
    assert!(parse.rows[2][3].unreadable);
}

#[test]
fn ensure_parse_caches_a_parse_per_file_id_and_is_idempotent() {
    let mut state = empty_state();
    ensure_parse(&mut state, "stmt");
    let first_name = match state.parses.get("stmt") {
        Some(parse) => parse.name.clone(),
        None => String::new(),
    };
    ensure_parse(&mut state, "stmt");
    assert_eq!(state.parses.len(), 1);
    assert_eq!(first_name, "march-statement.pdf");
    ensure_parse(&mut state, "inv");
    assert_eq!(state.parses.len(), 2);
    match state.parses.get("inv") {
        Some(parse) => assert_eq!(parse.kind, "invoice"),
        None => assert!(false, "ensureParse should create inv parse"),
    }
    assert_ne!(
        first_name,
        match state.parses.get("inv") {
            Some(parse) => parse.name.clone(),
            None => String::new(),
        }
    );
    let sim = read(SIM);
    require_text(
        &sim,
        "if (target.parses[fileId]) return target.parses[fileId];",
        "ensureParse caches per file id",
    );
}

#[test]
fn col_name_and_cell_label_produce_spreadsheet_addresses() {
    let inputs = [0, 25, 26, 27, 701];
    let names: Vec<String> = inputs.iter().map(|index| col_name(*index)).collect();
    assert_eq!(names, vec!["A", "Z", "AA", "AB", "ZZ"]);
    assert_eq!(col_name(-5), "A");
    let parse = simulate_parse("stmt");
    assert_eq!(cell_label(Some(&parse), 0, 0), "A1");
    assert_eq!(cell_label(Some(&parse), 8, 4), "E9");
    assert_eq!(cell_label(None, 0, 0), "?");
}

#[test]
fn cell_at_and_is_low_classify_confidence_against_the_shipped_threshold() {
    let parse = simulate_parse("stmt");
    let low_cell = match cell_at(Some(&parse), 2, 2) {
        Some(item) => item,
        None => {
            assert!(false, "fixture cell 2,2 missing");
            return;
        }
    };
    assert_eq!(low_cell.value, "120.50");
    assert!(is_low(Some(low_cell)));
    assert!(!is_low(cell_at(Some(&parse), 1, 0)));
    assert!(cell_at(Some(&parse), 99, 0).is_none());
    assert!(cell_at(None, 0, 0).is_none());
}
