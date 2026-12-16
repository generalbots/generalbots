//! Offline, deterministic importer for legacy XRM OKR, knowledge, product and
//! work-item records (import_okr.py).

use crate::xrm_tools::okr_mapping::{
    adapt_row, area_for_table, columns_for, version_key, AREAS, TABLES,
};
use crate::xrm_tools::okr_store::Store;
use crate::xrm_tools::value::{
    json_dumps_indent, obj, path_suffix, py_repr_str, py_str, py_truthy, row_to_value,
    str_or_empty, value_to_row, Row, Value,
};
use serde_json::Number;
use std::collections::BTreeMap;
use std::path::Path;

fn load_jsonl(path: &str) -> Result<Vec<Row>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{e}"))?;
    let mut rows = Vec::new();
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let parsed: Value = serde_json::from_str(line).map_err(|e| format!("{e}"))?;
        if !parsed.is_object() {
            return Err(format!("{path}: every JSONL line must be an object"));
        }
        rows.push(value_to_row(&parsed));
    }
    Ok(rows)
}

fn load_source(source: &str) -> Result<(Vec<Row>, Row), String> {
    let path = Path::new(source);
    if !path.exists() {
        return Err(format!("source fixture not found: {source}"));
    }
    let suffix = path_suffix(source).to_lowercase();
    let (rows, kind) = if matches!(suffix.as_str(), ".jsonl" | ".ndjson") {
        (load_jsonl(source)?, "jsonl")
    } else if suffix == ".json" {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{e}"))?;
        let parsed: Value = serde_json::from_str(&text).map_err(|e| format!("{e}"))?;
        let list = match parsed {
            Value::Object(map) => map.get("rows").cloned().unwrap_or(Value::Array(Vec::new())),
            other => other,
        };
        match list {
            Value::Array(items) if items.iter().all(|item| item.is_object()) => {
                (items.iter().map(value_to_row).collect(), "json")
            }
            _ => return Err(format!("{source}: expected a JSON array of objects")),
        }
    } else {
        return Err(format!("unsupported fixture extension: {}", path_suffix(source)));
    };
    let mut meta = Row::new();
    meta.insert("type".to_string(), Value::String(kind.to_string()));
    meta.insert("path".to_string(), Value::String(source.to_string()));
    meta.insert("rows".to_string(), Value::Number(Number::from(rows.len() as i64)));
    Ok((rows, meta))
}

fn empty_counts() -> BTreeMap<String, BTreeMap<String, i64>> {
    let mut out = BTreeMap::new();
    for table in TABLES {
        let mut row = BTreeMap::new();
        for key in ["insert", "update", "skip", "duplicate"] {
            row.insert(key.to_string(), 0);
        }
        out.insert(table.to_string(), row);
    }
    out
}

fn inc(counts: &mut BTreeMap<String, BTreeMap<String, i64>>, table: &str, status: &str) {
    if let Some(row) = counts.get_mut(table) {
        if let Some(value) = row.get_mut(status) {
            *value += 1;
        }
    }
}

fn choose_current_plan(plans: &[Row]) -> String {
    if plans.is_empty() {
        return String::new();
    }
    let marked: Vec<&Row> = plans
        .iter()
        .filter(|entity| entity.get("_current").map(py_truthy).unwrap_or(false))
        .collect();
    let candidates: Vec<&Row> = if marked.is_empty() {
        plans.iter().collect()
    } else {
        marked
    };
    let mut best: Option<(Vec<crate::xrm_tools::okr_mapping::VersionPart>, String, String)> = None;
    let mut best_id = String::new();
    for entity in candidates {
        let version_value = entity.get("version").cloned().unwrap_or(Value::Null);
        let key = (
            version_key(&version_value),
            str_or_empty(entity.get("language")),
            str_or_empty(entity.get("legacy_id")),
        );
        let replace = match &best {
            None => true,
            Some(current) => &key > current,
        };
        if replace {
            best_id = str_or_empty(entity.get("legacy_id"));
            best = Some(key);
        }
    }
    best_id
}

pub fn run(
    rows: &[Row],
    source_meta: &Row,
    target: &str,
    dry_run: bool,
    area: Option<&str>,
) -> Result<Value, String> {
    if let Some(area_value) = area {
        if !AREAS.iter().any(|entry| entry.0 == area_value) {
            return Err(format!("unknown area: {}", py_repr_str(area_value)));
        }
    }
    let mut store = Store::new(target, dry_run)?;
    let mut counts = empty_counts();
    let mut warnings: Vec<Value> = Vec::new();
    let mut unique: BTreeMap<(String, String), (String, Row)> = BTreeMap::new();
    let mut order: Vec<(String, String)> = Vec::new();
    for raw in rows {
        let adapted = match adapt_row(raw) {
            Some(adapted) => adapted,
            None => {
                let mut kind_value = raw.get("kind").cloned().unwrap_or(Value::Null);
                if !py_truthy(&kind_value) {
                    kind_value = raw.get("type").cloned().unwrap_or(Value::Null);
                }
                warnings.push(obj(vec![
                    ("code", Value::String("unknown_kind".to_string())),
                    ("row", kind_value),
                ]));
                continue;
            }
        };
        let (table, entity) = adapted;
        if let Some(area_value) = area {
            if area_for_table(&table) != area_value {
                continue;
            }
        }
        let legacy = str_or_empty(entity.get("legacy_id"));
        let key = (table.clone(), legacy.clone());
        if unique.contains_key(&key) {
            inc(&mut counts, &table, "duplicate");
            warnings.push(obj(vec![
                ("code", Value::String("duplicate_legacy_id".to_string())),
                ("table", Value::String(table)),
                ("legacy_id", Value::String(legacy)),
                (
                    "note",
                    Value::String("later row with the same legacy_id was skipped".to_string()),
                ),
            ]));
            continue;
        }
        order.push(key.clone());
        unique.insert(key, (table, entity));
    }
    let plan_keys: Vec<(String, String)> = order
        .iter()
        .filter(|key| key.0 == "business_plans")
        .cloned()
        .collect();
    let plan_rows: Vec<Row> = plan_keys
        .iter()
        .filter_map(|key| unique.get(key).map(|(_, row)| row.clone()))
        .collect();
    let current_id = choose_current_plan(&plan_rows);
    for key in &plan_keys {
        if let Some((_, entity)) = unique.get_mut(key) {
            let is_current = if str_or_empty(entity.get("legacy_id")) == current_id { 1 } else { 0 };
            entity.insert("is_current".to_string(), Value::Number(Number::from(is_current)));
        }
    }
    store.ensure_single_current(&current_id)?;
    let mut ordered_plans: Vec<(String, Row)> = order
        .iter()
        .filter(|key| key.0 == "business_plans")
        .filter_map(|key| {
            unique
                .get(key)
                .map(|(table, row)| (table.clone(), row.clone()))
        })
        .collect();
    ordered_plans.sort_by_key(|(_, row)| str_or_empty(row.get("legacy_id")) == current_id);
    let normal: Vec<(String, Row)> = order
        .iter()
        .filter(|key| key.0 != "business_plans")
        .filter_map(|key| {
            unique
                .get(key)
                .map(|(table, row)| (table.clone(), row.clone()))
        })
        .collect();
    for (table, entity) in normal.into_iter().chain(ordered_plans.into_iter()) {
        let mut row = Row::new();
        for column in columns_for(&table) {
            row.insert(
                column.to_string(),
                entity.get(*column).cloned().unwrap_or(Value::Null),
            );
        }
        let (status, _stored) = store.upsert(&table, &row)?;
        inc(&mut counts, &table, &status);
    }
    let mut totals = serde_json::Map::new();
    for key in ["insert", "update", "skip", "duplicate"] {
        let mut total = 0i64;
        for table in TABLES {
            total += counts.get(table).and_then(|row| row.get(key)).copied().unwrap_or(0);
        }
        totals.insert(key.to_string(), Value::Number(Number::from(total)));
    }
    let mut counts_value = serde_json::Map::new();
    for (table, row) in &counts {
        let mut inner = serde_json::Map::new();
        for (key, value) in row {
            inner.insert(key.clone(), Value::Number(Number::from(*value)));
        }
        counts_value.insert(table.clone(), Value::Object(inner));
    }
    let mut entities_value = serde_json::Map::new();
    for (table, value) in store.counts() {
        entities_value.insert(table, Value::Number(Number::from(value)));
    }
    store.close();
    Ok(obj(vec![
        ("dry_run", Value::Bool(dry_run)),
        (
            "area",
            match area {
                Some(value) => Value::String(value.to_string()),
                None => Value::Null,
            },
        ),
        ("source", row_to_value(source_meta)),
        (
            "target",
            obj(vec![
                ("path", Value::String(target.to_string())),
                ("written", Value::Bool(!dry_run)),
            ]),
        ),
        ("counts", Value::Object(counts_value)),
        ("totals", Value::Object(totals)),
        ("entities", Value::Object(entities_value)),
        ("warnings", Value::Array(warnings)),
    ]))
}

pub fn main_cli(argv: &[String]) -> i32 {
    let mut source: Option<String> = None;
    let mut target = std::env::var("XRM_TARGET_DB").unwrap_or_else(|_| "xrm_target.db".to_string());
    let mut apply = false;
    let mut dry_run_flag = false;
    let mut json = false;
    let mut area: Option<String> = None;
    let mut index = 0;
    while index < argv.len() {
        let arg = &argv[index];
        let (flag, inline) = match arg.split_once('=') {
            Some((name, value)) if name.starts_with("--") => (name.to_string(), Some(value.to_string())),
            _ => (arg.clone(), None),
        };
        let take_value = |index: &mut usize| -> Result<String, String> {
            if let Some(value) = inline.clone() {
                return Ok(value);
            }
            *index += 1;
            if *index >= argv.len() {
                return Err(format!("argument {flag}: expected one argument"));
            }
            Ok(argv[*index].clone())
        };
        let parsed = match flag.as_str() {
            "--source" => take_value(&mut index).map(|value| source = Some(value)),
            "--target" => take_value(&mut index).map(|value| target = value),
            "--area" => take_value(&mut index).map(|value| area = Some(value)),
            "--dry-run" => {
                dry_run_flag = true;
                Ok(())
            }
            "--apply" => {
                apply = true;
                Ok(())
            }
            "--json" => {
                json = true;
                Ok(())
            }
            "--help" | "-h" => {
                println!("usage: import_okr --source FILE [--target FILE] [--dry-run | --apply] [--area AREA] [--json]");
                std::process::exit(0);
            }
            other => Err(format!("unrecognized arguments: {other}")),
        };
        if let Err(message) = parsed {
            eprintln!("import_okr: error: {message}");
            return 2;
        }
        index += 1;
    }
    if dry_run_flag && apply {
        eprintln!("import_okr: error: argument --apply: not allowed with argument --dry-run");
        return 2;
    }
    let source = match source {
        Some(source) => source,
        None => {
            eprintln!("import_okr: error: the following arguments are required: --source");
            return 2;
        }
    };
    if let Some(area_value) = &area {
        if !AREAS.iter().any(|entry| entry.0 == area_value.as_str()) {
            eprintln!("import_okr: error: argument --area: invalid choice: {area_value}");
            return 2;
        }
    }
    let result = load_source(&source).and_then(|(rows, meta)| {
        run(&rows, &meta, &target, !apply, area.as_deref())
    });
    let report = match result {
        Ok(report) => report,
        Err(message) => {
            eprintln!("xrm-okr-import: {message}");
            return 2;
        }
    };
    if json {
        println!("{}", json_dumps_indent(&report, 2, false, true));
        return 0;
    }
    let dry_run = matches!(report.get("dry_run"), Some(Value::Bool(true)));
    let mode = if dry_run { "DRY RUN" } else { "APPLY" };
    let source_rows = report.get("source").and_then(|v| v.get("rows")).map(py_str).unwrap_or_default();
    let source_type = report.get("source").and_then(|v| v.get("type")).map(py_str).unwrap_or_default();
    println!("xrm-okr-import {mode}: {source_rows} source rows from {source_type}");
    for table in TABLES {
        let row = report.get("counts").and_then(|v| v.get(table)).cloned().unwrap_or(Value::Null);
        let get = |key: &str| row.get(key).map(py_str).unwrap_or_else(|| "0".to_string());
        let total = report.get("entities").and_then(|v| v.get(table)).map(py_str).unwrap_or_default();
        println!(
            "  {table:<17} insert={:>3} update={:>3} skip={:>3} duplicate={:>3} total={total}",
            get("insert"), get("update"), get("skip"), get("duplicate")
        );
    }
    let totals = report.get("totals").cloned().unwrap_or(Value::Null);
    let get = |key: &str| totals.get(key).map(py_str).unwrap_or_else(|| "0".to_string());
    println!(
        "  totals            insert={:>3} update={:>3} skip={:>3} duplicate={:>3}",
        get("insert"), get("update"), get("skip"), get("duplicate")
    );
    let warning_count = report.get("warnings").and_then(|v| v.as_array()).map(|items| items.len()).unwrap_or(0);
    if warning_count > 0 {
        println!("  warnings  {warning_count}");
    }
    if dry_run {
        println!("  target not written (use --apply to persist)");
    }
    0
}
