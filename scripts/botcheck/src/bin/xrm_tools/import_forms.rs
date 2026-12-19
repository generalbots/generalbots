//! Offline, deterministic importer for legacy XRM form state (import_forms.py).

use crate::xrm_tools::sqlite::Connection;
use crate::xrm_tools::value::{
    json_dumps, json_dumps_indent, obj, parse_int_strict, path_suffix, pick, py_casefold, py_repr_str,
    py_str, py_str_or_empty, py_truthy, strip_accents_keep_unknown, str_or_empty, value_as_int_text,
    value_to_row, Row, Value,
};
use serde_json::Number;
use std::collections::BTreeMap;
use std::path::Path;

const TABLE_ORDER: [&str; 2] = ["xrm_form_fill_runs", "xrm_prompts"];

fn columns_for(table: &str) -> &'static [&'static str] {
    if table == "xrm_form_fill_runs" {
        &[
            "legacy_id", "url", "status", "vendor", "page_fingerprint", "field_map",
            "missing_facts", "evidence", "browser_session_id", "screenshot_url",
            "submitted", "created_at",
        ]
    } else {
        &["slug", "version", "body", "is_active", "metadata", "created_at"]
    }
}

const SCHEMA: [&str; 2] = [
    "CREATE TABLE IF NOT EXISTS xrm_form_fill_runs (legacy_id TEXT PRIMARY KEY, url TEXT NOT NULL, status TEXT NOT NULL DEFAULT 'blocked', vendor TEXT NOT NULL DEFAULT '', page_fingerprint TEXT NOT NULL DEFAULT '', field_map TEXT NOT NULL DEFAULT '{}', missing_facts TEXT NOT NULL DEFAULT '[]', evidence TEXT NOT NULL DEFAULT '{}', browser_session_id TEXT NOT NULL DEFAULT '', screenshot_url TEXT NOT NULL DEFAULT '', submitted INTEGER NOT NULL DEFAULT 0, created_at TEXT NOT NULL DEFAULT '')",
    "CREATE TABLE IF NOT EXISTS xrm_prompts (slug TEXT NOT NULL, version INTEGER NOT NULL, body TEXT NOT NULL, is_active INTEGER NOT NULL DEFAULT 0, metadata TEXT NOT NULL DEFAULT '{}', created_at TEXT NOT NULL DEFAULT '', PRIMARY KEY (slug, version))",
];

fn text_value(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(text)) => text.trim().to_string(),
        Some(other) => py_str(other).trim().to_string(),
    }
}

fn pick_text(row: &Row, names: &[&str]) -> String {
    let value = pick(row, names, Value::String(String::new()));
    text_value(Some(&value))
}

fn pick_text_default(row: &Row, names: &[&str], default: &str) -> String {
    let value = pick(row, names, Value::String(default.to_string()));
    text_value(Some(&value))
}

fn as_int_value(value: &Value, default: i64) -> i64 {
    parse_int_strict(&py_str(value)).unwrap_or(default)
}

fn as_bool_value(value: &Value) -> bool {
    if let Value::Bool(flag) = value {
        return *flag;
    }
    let text = py_casefold(str_or_empty(Some(value)).trim());
    matches!(text.as_str(), "1" | "true" | "yes" | "y" | "submitted" | "sent")
}

fn slugify(value: &str) -> String {
    let raw = py_casefold(&strip_accents_keep_unknown(value));
    let mut spaced = String::new();
    for ch in raw.chars() {
        if ch.is_alphanumeric() {
            spaced.push(ch);
        } else {
            spaced.push(' ');
        }
    }
    spaced.split_whitespace().collect::<Vec<&str>>().join("_")
}

fn json_text(value: &Value, fallback: &str) -> String {
    if matches!(value, Value::Null) || matches!(value, Value::String(s) if s.is_empty()) {
        return fallback.to_string();
    }
    let mut actual = value.clone();
    let string_text = match &actual {
        Value::String(text) => Some(text.clone()),
        _ => None,
    };
    if let Some(text) = string_text {
        let stripped = text.trim().to_string();
        match serde_json::from_str::<Value>(&stripped) {
            Ok(parsed) => actual = parsed,
            Err(_) => {
                return json_dumps(&Value::String(stripped), None, false, false, true);
            }
        }
    }
    json_dumps(&actual, None, true, false, true)
}

fn string_list(value: &Value) -> Vec<String> {
    if let Value::Array(items) = value {
        let mut out = Vec::new();
        for item in items {
            let text = text_value(Some(item));
            if !text.is_empty() {
                out.push(text);
            }
        }
        return out;
    }
    let text = text_value(Some(value));
    text.split(',')
        .map(|part| part.trim().to_string())
        .filter(|part| !part.is_empty())
        .collect()
}

fn normalize_status(value: &str) -> String {
    let status = slugify(value).replace(' ', "_");
    if matches!(status.as_str(), "blocked" | "ready" | "handoff" | "submitted" | "failed") {
        status
    } else {
        "blocked".to_string()
    }
}

pub fn adapt_run(raw: &Row) -> (Option<Row>, Vec<String>) {
    let legacy_id = pick_text(raw, &["legacy_id", "source_id", "uuid", "id"]);
    let url = pick_text(raw, &["url", "form_url", "page_url"]);
    if legacy_id.is_empty() || url.is_empty() {
        return (None, vec!["form run without legacy_id/url skipped".to_string()]);
    }
    let mut status = normalize_status(&pick_text(raw, &["status", "state"]));
    let submitted = as_bool_value(&pick(raw, &["submitted", "is_submitted", "sent"], Value::String(String::new())));
    if submitted {
        status = "submitted".to_string();
    } else if status == "submitted" {
        status = "handoff".to_string();
    }
    let mut field_map = pick(raw, &["field_map", "fields"], Value::String(String::new()));
    let field_items = match &field_map {
        Value::Array(items) => Some(items.clone()),
        _ => None,
    };
    if let Some(items) = field_items {
        let mut map = Row::new();
        map.insert("fields".to_string(), Value::Array(items));
        field_map = crate::xrm_tools::value::row_to_value(&map);
    }
    let missing = pick(raw, &["missing_facts", "blockers"], Value::String(String::new()));
    let missing_list = Value::Array(string_list(&missing).into_iter().map(Value::String).collect());
    let evidence = pick(raw, &["evidence", "outcome"], Value::String(String::new()));
    let mut row = Row::new();
    row.insert("legacy_id".to_string(), Value::String(legacy_id));
    row.insert("url".to_string(), Value::String(url));
    row.insert("status".to_string(), Value::String(status.clone()));
    let vendor = pick_text(raw, &["vendor", "form_vendor"]);
    row.insert(
        "vendor".to_string(),
        Value::String(if vendor.is_empty() { "native".to_string() } else { vendor }),
    );
    row.insert(
        "page_fingerprint".to_string(),
        Value::String(pick_text(raw, &["page_fingerprint", "fingerprint"])),
    );
    row.insert("field_map".to_string(), Value::String(json_text(&field_map, "{}")));
    row.insert("missing_facts".to_string(), Value::String(json_text(&missing_list, "[]")));
    row.insert("evidence".to_string(), Value::String(json_text(&evidence, "{}")));
    row.insert(
        "browser_session_id".to_string(),
        Value::String(pick_text(raw, &["browser_session_id", "session_id"])),
    );
    row.insert(
        "screenshot_url".to_string(),
        Value::String(pick_text(raw, &["screenshot_url", "screenshot"])),
    );
    row.insert(
        "submitted".to_string(),
        Value::Number(Number::from(if status == "submitted" { 1 } else { 0 })),
    );
    row.insert(
        "created_at".to_string(),
        Value::String(pick_text(raw, &["created_at", "created", "submitted_at"])),
    );
    (Some(row), Vec::new())
}

pub fn adapt_prompt(raw: &Row) -> (Option<Row>, Vec<String>) {
    let slug = slugify(&pick_text(raw, &["slug", "name", "prompt_slug"]));
    let body = pick_text(raw, &["body", "content", "prompt", "text"]);
    if slug.is_empty() || body.is_empty() {
        return (None, vec!["prompt without slug/body skipped".to_string()]);
    }
    let version_input = pick(raw, &["version", "prompt_version"], Value::Number(Number::from(1)));
    let version = as_int_value(&version_input, 1).max(0);
    let active = as_bool_value(&pick(raw, &["is_active", "active", "enabled"], Value::String(String::new())));
    let metadata = pick(raw, &["metadata", "meta"], Value::String(String::new()));
    let mut row = Row::new();
    row.insert("slug".to_string(), Value::String(slug));
    row.insert("version".to_string(), Value::Number(Number::from(version)));
    row.insert("body".to_string(), Value::String(body));
    row.insert(
        "is_active".to_string(),
        Value::Number(Number::from(if active { 1 } else { 0 })),
    );
    row.insert("metadata".to_string(), Value::String(json_text(&metadata, "{}")));
    row.insert(
        "created_at".to_string(),
        Value::String(pick_text(raw, &["created_at", "created"])),
    );
    (Some(row), Vec::new())
}

pub fn load_records(path: &str) -> Result<Vec<Row>, String> {
    let path_ref = Path::new(path);
    if !path_ref.exists() {
        return Err(format!("source fixture not found: {path}"));
    }
    let suffix = path_suffix(path).to_lowercase();
    let mut records = Vec::new();
    if matches!(suffix.as_str(), ".jsonl" | ".ndjson") {
        let text = std::fs::read_to_string(path_ref).map_err(|e| format!("{e}"))?;
        for line in text.lines() {
            if line.trim().is_empty() {
                continue;
            }
            let parsed: Value = serde_json::from_str(line).map_err(|e| format!("{e}"))?;
            if !parsed.is_object() {
                return Err(format!("{path}: every JSONL line must be an object"));
            }
            records.push(value_to_row(&parsed));
        }
    } else if suffix == ".json" {
        let text = std::fs::read_to_string(path_ref).map_err(|e| format!("{e}"))?;
        let parsed: Value = serde_json::from_str(&text).map_err(|e| format!("{e}"))?;
        match parsed {
            Value::Array(items) => {
                for item in items {
                    if item.is_object() {
                        records.push(value_to_row(&item));
                    }
                }
            }
            Value::Object(map) => {
                for key in ["form_runs", "runs", "prompts"] {
                    let items = match map.get(key) {
                        Some(Value::Array(items)) => items.clone(),
                        _ => Vec::new(),
                    };
                    for item in items {
                        if item.is_object() {
                            let mut row = Row::new();
                            row.insert("kind".to_string(), Value::String(key.to_string()));
                            for (name, value) in value_to_row(&item) {
                                row.insert(name, value);
                            }
                            records.push(row);
                        }
                    }
                }
            }
            _ => return Err(format!("{path}: JSON must be a list or an object")),
        }
    } else {
        return Err(format!("unsupported fixture extension: {}", path_suffix(path)));
    }
    Ok(records)
}

pub fn split_records(records: &[Row]) -> (Vec<Row>, Vec<Row>, Vec<String>) {
    let mut runs = Vec::new();
    let mut prompts = Vec::new();
    let mut warnings = Vec::new();
    for raw in records {
        let kind = slugify(&pick_text(raw, &["kind", "record_type", "type"]));
        let mut run_like = matches!(
            kind.as_str(),
            "run" | "runs" | "form_run" | "form_runs" | "form_fill_run" | "form_fill_runs"
        );
        let mut prompt_like = matches!(
            kind.as_str(),
            "prompt" | "prompts" | "system_prompt" | "system_prompts"
        );
        if kind.is_empty() {
            run_like = py_truthy(&pick(raw, &["url", "form_url"], Value::String(String::new())));
            prompt_like = py_truthy(&pick(raw, &["slug", "prompt_slug"], Value::String(String::new())));
        }
        if prompt_like {
            let (adapted, adapted_warnings) = adapt_prompt(raw);
            warnings.extend(adapted_warnings);
            if let Some(row) = adapted {
                prompts.push(row);
            }
            continue;
        }
        if !run_like {
            warnings.push(format!("unknown record kind {} skipped", py_repr_str(&kind)));
            continue;
        }
        let (adapted, adapted_warnings) = adapt_run(raw);
        warnings.extend(adapted_warnings);
        if let Some(row) = adapted {
            runs.push(row);
        }
        let items = match raw.get("prompts") {
            Some(Value::Array(items)) => items.clone(),
            _ => Vec::new(),
        };
        for item in items {
            if item.is_object() {
                let (prompt, prompt_warnings) = adapt_prompt(&value_to_row(&item));
                warnings.extend(prompt_warnings);
                if let Some(row) = prompt {
                    prompts.push(row);
                }
            }
        }
    }
    (runs, prompts, warnings)
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Key {
    Str(String),
    Tuple(String, i64),
}

fn key_for(table: &str, row: &Row) -> Key {
    if table == "xrm_form_fill_runs" {
        Key::Str(str_or_empty(row.get("legacy_id")))
    } else {
        Key::Tuple(
            str_or_empty(row.get("slug")),
            row.get("version").and_then(value_as_int_text).unwrap_or(0),
        )
    }
}

struct FormStateStore {
    dry_run: bool,
    conn: Option<Connection>,
    rows: BTreeMap<String, BTreeMap<Key, Row>>,
}

impl FormStateStore {
    fn new(path: &str, dry_run: bool) -> Result<Self, String> {
        let mut rows = BTreeMap::new();
        for table in TABLE_ORDER {
            rows.insert(table.to_string(), BTreeMap::new());
        }
        let mut store = Self { dry_run, conn: None, rows };
        let path_ref = Path::new(path);
        if path_ref.exists() {
            if dry_run {
                store.conn = Some(Connection::open(path, true)?);
            } else {
                let conn = Connection::open(path, false)?;
                for statement in SCHEMA {
                    conn.exec(statement)?;
                }
                store.conn = Some(conn);
            }
            store.load()?;
        } else if !dry_run {
            if let Some(parent) = path_ref.parent() {
                if !parent.as_os_str().is_empty() {
                    std::fs::create_dir_all(parent).map_err(|e| format!("{e}"))?;
                }
            }
            let conn = Connection::open(path, false)?;
            for statement in SCHEMA {
                conn.exec(statement)?;
            }
            store.conn = Some(conn);
        }
        Ok(store)
    }

    fn load(&mut self) -> Result<(), String> {
        let mut loaded: Vec<(String, Vec<Row>)> = Vec::new();
        {
            let conn = match &self.conn {
                Some(conn) => conn,
                None => return Ok(()),
            };
            for table in TABLE_ORDER {
                let rows = match conn.query(&format!("SELECT * FROM {table}"), &[]) {
                    Ok(rows) => rows,
                    Err(_) => continue,
                };
                loaded.push((table.to_string(), rows));
            }
        }
        for (table, rows) in loaded {
            for row in rows {
                let key = key_for(&table, &row);
                if let Some(map) = self.rows.get_mut(&table) {
                    map.insert(key, row);
                }
            }
        }
        Ok(())
    }

    fn upsert(&mut self, table: &str, row: &Row) -> Result<String, String> {
        let key = key_for(table, row);
        let existing = self.rows.get(table).and_then(|map| map.get(&key)).cloned();
        let existing = match existing {
            Some(existing) => existing,
            None => {
                self.write(table, key, row.clone())?;
                return Ok("insert".to_string());
            }
        };
        let mut merged = existing.clone();
        for (name, value) in row {
            merged.insert(name.clone(), value.clone());
        }
        if str_or_empty(existing.get("status")) == "submitted" {
            merged.insert("status".to_string(), Value::String("submitted".to_string()));
            merged.insert("submitted".to_string(), Value::Number(Number::from(1)));
        }
        let columns = columns_for(table);
        let same = columns.iter().all(|column| {
            let left = merged.get(*column).map(py_str).unwrap_or_default();
            let right = existing.get(*column).map(py_str).unwrap_or_default();
            left == right
        });
        if same {
            return Ok("skip".to_string());
        }
        self.write(table, key, merged)?;
        Ok("update".to_string())
    }

    fn write(&mut self, table: &str, key: Key, row: Row) -> Result<(), String> {
        let columns = columns_for(table);
        if !self.dry_run {
            if let Some(conn) = &self.conn {
                let placeholders = vec!["?"; columns.len()].join(", ");
                let sql = format!(
                    "INSERT OR REPLACE INTO {table} ({}) VALUES ({placeholders})",
                    columns.join(", ")
                );
                let params: Vec<Value> = columns
                    .iter()
                    .map(|column| row.get(*column).cloned().unwrap_or(Value::Null))
                    .collect();
                conn.execute(&sql, &params)?;
            }
        }
        if let Some(map) = self.rows.get_mut(table) {
            map.insert(key, row);
        }
        Ok(())
    }

    fn close(mut self) {
        if let Some(conn) = self.conn.take() {
            conn.close();
        }
    }
}

pub fn run(records: &[Row], target: &str, dry_run: bool) -> Result<Value, String> {
    let (runs, prompts, warnings) = split_records(records);
    let mut store = FormStateStore::new(target, dry_run)?;
    let mut counts: BTreeMap<String, BTreeMap<String, i64>> = BTreeMap::new();
    for table in TABLE_ORDER {
        let mut row = BTreeMap::new();
        for key in ["insert", "update", "skip", "duplicate"] {
            row.insert(key.to_string(), 0);
        }
        counts.insert(table.to_string(), row);
    }
    for (table, rows) in [("xrm_form_fill_runs", &runs), ("xrm_prompts", &prompts)] {
        for row in rows {
            let outcome = store.upsert(table, row)?;
            if let Some(count_row) = counts.get_mut(table) {
                if let Some(value) = count_row.get_mut(&outcome) {
                    *value += 1;
                }
            }
        }
    }
    let form_run_count = runs.len() as i64;
    let prompt_count = prompts.len() as i64;
    store.close();
    let mut totals = serde_json::Map::new();
    for key in ["insert", "update", "skip", "duplicate"] {
        let mut total = 0i64;
        for table in TABLE_ORDER {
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
    Ok(obj(vec![
        ("dry_run", Value::Bool(dry_run)),
        (
            "source",
            obj(vec![
                ("type", Value::String("fixture".to_string())),
                ("rows", Value::Number(Number::from(records.len() as i64))),
            ]),
        ),
        ("counts", Value::Object(counts_value)),
        ("totals", Value::Object(totals)),
        (
            "entities",
            obj(vec![
                ("form_runs", Value::Number(Number::from(form_run_count))),
                ("prompts", Value::Number(Number::from(prompt_count))),
            ]),
        ),
        (
            "warnings",
            Value::Array(warnings.into_iter().map(Value::String).collect()),
        ),
    ]))
}

pub fn report_text(report: &Value) -> String {
    let dry_run = matches!(report.get("dry_run"), Some(Value::Bool(true)));
    let mode = if dry_run { "DRY RUN" } else { "APPLIED" };
    let source_rows = report
        .get("source")
        .and_then(|v| v.get("rows"))
        .map(py_str)
        .unwrap_or_default();
    let runs = report
        .get("entities")
        .and_then(|v| v.get("form_runs"))
        .map(py_str)
        .unwrap_or_default();
    let prompts = report
        .get("entities")
        .and_then(|v| v.get("prompts"))
        .map(py_str)
        .unwrap_or_default();
    let mut lines = vec![
        format!("XRM form-state import ({mode})"),
        format!("source rows: {source_rows}"),
        format!("form runs: {runs}"),
        format!("prompts: {prompts}"),
    ];
    for table in TABLE_ORDER {
        if let Some(counts) = report.get("counts").and_then(|v| v.get(table)) {
            let get = |key: &str| counts.get(key).map(py_str).unwrap_or_else(|| "0".to_string());
            lines.push(format!(
                "{table}: +{} ~{} ={} !{}",
                get("insert"),
                get("update"),
                get("skip"),
                get("duplicate")
            ));
        }
    }
    if let Some(Value::Array(warnings)) = report.get("warnings") {
        for warning in warnings {
            lines.push(format!("warning: {}", py_str(warning)));
        }
    }
    lines.join("\n")
}

pub fn main_cli(argv: &[String]) -> i32 {
    let mut source: Option<String> = None;
    let mut target = "xrm_forms_target.db".to_string();
    let mut apply = false;
    let mut json = false;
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
            "--apply" => {
                apply = true;
                Ok(())
            }
            "--json" => {
                json = true;
                Ok(())
            }
            "--help" | "-h" => {
                println!("usage: import_forms --source FILE [--target FILE] [--apply] [--json]");
                std::process::exit(0);
            }
            other => Err(format!("unrecognized arguments: {other}")),
        };
        if let Err(message) = parsed {
            eprintln!("import_forms: error: {message}");
            return 2;
        }
        index += 1;
    }
    let source = match source {
        Some(source) => source,
        None => {
            eprintln!("import_forms: error: the following arguments are required: --source");
            return 2;
        }
    };
    let records = match load_records(&source) {
        Ok(records) => records,
        Err(message) => {
            eprintln!("{message}");
            return 1;
        }
    };
    let report = match run(&records, &target, !apply) {
        Ok(report) => report,
        Err(message) => {
            eprintln!("{message}");
            return 1;
        }
    };
    if json {
        println!("{}", json_dumps_indent(&report, 1, false, true));
    } else {
        println!("{}", report_text(&report));
    }
    0
}

pub fn _unused() {
    let _ = py_str_or_empty;
    let _ = pick_text_default;
}
