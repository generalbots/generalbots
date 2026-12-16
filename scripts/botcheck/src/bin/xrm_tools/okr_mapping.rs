//! Legacy XRM field aliases and row mapping for the OKR importer.

use crate::xrm_tools::value::{
    as_text, json_dumps, namespace_bytes, pick, py_casefold, py_str_or_empty, slug_ascii,
    str_or_empty, uuid5, uuid5_namespace_bytes, Row, Value, NAMESPACE_URL,
};
use serde_json::Number;

pub const AREAS: [(&str, &[&str]); 4] = [
    ("okr", &["objectives", "key_results", "initiatives", "risks", "decision_gates", "business_plans"]),
    ("knowledge", &["knowledge_pages", "knowledge_entries"]),
    ("products", &["products", "product_features", "product_plugins"]),
    ("work_items", &["tasks", "items"]),
];

pub const TABLES: [&str; 13] = [
    "objectives", "key_results", "initiatives", "risks", "decision_gates",
    "business_plans", "knowledge_pages", "knowledge_entries", "products",
    "product_features", "product_plugins", "tasks", "items",
];

pub fn columns_for(table: &str) -> &'static [&'static str] {
    match table {
        "objectives" => &["legacy_id", "code", "title", "year", "owner", "status"],
        "key_results" => &["legacy_id", "objective_code", "code", "metric", "baseline", "target", "owner", "score"],
        "initiatives" => &["legacy_id", "code", "title", "owner", "status"],
        "risks" | "decision_gates" => &["legacy_id", "code", "title", "status"],
        "business_plans" => &["legacy_id", "version", "language", "title", "body", "is_current"],
        "knowledge_pages" => &["legacy_id", "source_path", "title", "body"],
        "knowledge_entries" => &["legacy_id", "question", "answer", "subjects"],
        "products" => &["legacy_id", "key", "name", "status"],
        "product_features" => &["legacy_id", "product_key", "key", "name", "status"],
        "product_plugins" => &["legacy_id", "product_key", "key", "name", "enabled"],
        "tasks" => &["legacy_id", "task_key", "title", "status", "owner", "priority", "due"],
        _ => &["legacy_id", "item_type", "title", "status", "owner", "priority", "due"],
    }
}

pub fn table_kind(kind: &str) -> Option<&'static str> {
    let slug = slug_ascii(kind);
    match slug.as_str() {
        "objective" | "objectives" | "okr" => Some("objectives"),
        "key_result" | "key_results" | "kr" => Some("key_results"),
        "initiative" | "initiatives" => Some("initiatives"),
        "risk" | "risks" => Some("risks"),
        "decision_gate" | "decision_gates" | "gate" => Some("decision_gates"),
        "business_plan" | "business_plans" | "plan" => Some("business_plans"),
        "knowledge_page" | "knowledge_pages" | "page" => Some("knowledge_pages"),
        "knowledge_entry" | "knowledge_entries" | "entry" => Some("knowledge_entries"),
        "product" | "products" => Some("products"),
        "product_feature" | "product_features" | "feature" => Some("product_features"),
        "product_plugin" | "product_plugins" | "plugin" => Some("product_plugins"),
        "task" | "tasks" => Some("tasks"),
        "item" | "items" | "issue" | "issues" => Some("items"),
        _ => None,
    }
}

pub fn area_for_table(table: &str) -> &'static str {
    for (area, tables) in AREAS {
        if tables.contains(&table) {
            return area;
        }
    }
    ""
}

fn pick_text(row: &Row, names: &[&str]) -> String {
    as_text(&pick(row, names, Value::String(String::new())))
}

fn pick_text_default(row: &Row, names: &[&str], default: &str) -> String {
    as_text(&pick(row, names, Value::String(default.to_string())))
}

fn as_int_okr(value: &Value) -> Option<i64> {
    let text = as_text(value);
    if text.is_empty() {
        return None;
    }
    let parsed = text.parse::<f64>().ok()?;
    if !parsed.is_finite() {
        return None;
    }
    Some(parsed.trunc() as i64)
}

fn as_float_okr(value: &Value) -> Option<f64> {
    let text = as_text(value);
    if text.is_empty() {
        return None;
    }
    text.parse::<f64>().ok()
}

fn as_bool_okr(value: &Value, default: bool) -> bool {
    if matches!(value, Value::Null) || matches!(value, Value::String(s) if s.is_empty()) {
        return default;
    }
    if let Value::Bool(flag) = value {
        return *flag;
    }
    let text = py_casefold(&as_text(value));
    matches!(text.as_str(), "1" | "true" | "yes" | "y" | "on" | "current")
}

fn as_subjects(value: &Value) -> String {
    let items: Vec<String> = match value {
        Value::Null => Vec::new(),
        Value::Array(items) => items.iter().map(|item| as_text(item)).collect(),
        _ => {
            let text = as_text(value);
            if text.starts_with('[') {
                match serde_json::from_str::<Value>(&text) {
                    Ok(Value::Array(parsed)) => parsed.iter().map(|item| as_text(item)).collect(),
                    _ => Vec::new(),
                }
            } else if text.is_empty() {
                vec![String::new()]
            } else {
                text.split(|ch| ch == ',' || ch == ';')
                    .map(|part| part.to_string())
                    .collect()
            }
        }
    };
    let mut unique: Vec<String> = items.into_iter().filter(|item| !item.is_empty()).collect();
    unique.sort();
    unique.dedup();
    json_dumps(
        &Value::Array(unique.into_iter().map(Value::String).collect()),
        None, false, true, false,
    )
}

#[derive(PartialEq, Eq, PartialOrd, Ord, Clone, Debug)]
pub enum VersionPart {
    Int(i64),
    Str(String),
}

pub fn version_key(version: &Value) -> Vec<VersionPart> {
    let text = py_casefold(&as_text(version));
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        let ch = chars[index];
        if ch.is_ascii_digit() {
            let start = index;
            while index < chars.len() && chars[index].is_ascii_digit() {
                index += 1;
            }
            let part: String = chars[start..index].iter().collect();
            match part.parse::<i64>() {
                Ok(value) => out.push(VersionPart::Int(value)),
                Err(_) => out.push(VersionPart::Str(part)),
            }
        } else if ch.is_ascii_lowercase() {
            let start = index;
            while index < chars.len() && chars[index].is_ascii_lowercase() {
                index += 1;
            }
            let part: String = chars[start..index].iter().collect();
            out.push(VersionPart::Str(part));
        } else {
            index += 1;
        }
    }
    out
}

fn namespace_okr() -> [u8; 16] {
    let _ = namespace_bytes(NAMESPACE_URL);
    uuid5_namespace_bytes("general-bots/xrm/okr-import")
}

pub fn derive_legacy_id(table: &str, row: &Row, basis: &str) -> String {
    let legacy_id = pick_text(row, &["legacy_id", "source_id", "uuid", "id"]);
    if !legacy_id.is_empty() {
        return legacy_id;
    }
    if basis.is_empty() {
        return String::new();
    }
    uuid5(namespace_okr(), &format!("{table}:{basis}"))
}

fn num_or_null(value: Option<i64>) -> Value {
    match value {
        Some(number) => Value::Number(Number::from(number)),
        None => Value::Null,
    }
}

fn float_or_null(value: Option<f64>) -> Value {
    match value.and_then(Number::from_f64) {
        Some(number) => Value::Number(number),
        None => Value::Null,
    }
}

fn push_str(row: &mut Row, key: &str, value: String) {
    row.insert(key.to_string(), Value::String(value));
}

pub fn adapt_row(row: &Row) -> Option<(String, Row)> {
    let kind_value = pick(row, &["kind", "type", "entity", "table"], Value::String(String::new()));
    let kind_input = str_or_empty(Some(&kind_value));
    let table = match table_kind(&kind_input) {
        Some(table) => table,
        None => return None,
    };
    let mut entity = Row::new();
    match table {
        "objectives" => {
            let code_basis = pick_text(row, &["code", "objective_code"]);
            push_str(&mut entity, "legacy_id", derive_legacy_id(table, row, &code_basis));
            push_str(&mut entity, "code", pick_text(row, &["code", "objective_code", "obj_code"]));
            push_str(&mut entity, "title", pick_text(row, &["title", "name", "objective"]));
            entity.insert(
                "year".to_string(),
                num_or_null(as_int_okr(&pick(row, &["year", "fy", "fiscal_year"], Value::String(String::new())))),
            );
            push_str(&mut entity, "owner", pick_text(row, &["owner", "owner_id", "responsible"]));
            push_str(&mut entity, "status", pick_text_default(row, &["status", "state"], "active"));
        }
        "key_results" => {
            let objective_basis = pick_text(row, &["objective_code", "objective"]);
            let code_basis = pick_text(row, &["code"]);
            push_str(
                &mut entity,
                "legacy_id",
                derive_legacy_id(table, row, &format!("{objective_basis}:{code_basis}")),
            );
            push_str(&mut entity, "objective_code", pick_text(row, &["objective_code", "objective", "objective_id"]));
            push_str(&mut entity, "code", pick_text(row, &["code", "kr_code", "key_result_code"]));
            push_str(&mut entity, "metric", pick_text(row, &["metric", "measure", "name"]));
            entity.insert(
                "baseline".to_string(),
                float_or_null(as_float_okr(&pick(row, &["baseline", "start"], Value::String(String::new())))),
            );
            entity.insert(
                "target".to_string(),
                float_or_null(as_float_okr(&pick(row, &["target", "goal"], Value::String(String::new())))),
            );
            push_str(&mut entity, "owner", pick_text(row, &["owner", "owner_id", "responsible"]));
            entity.insert(
                "score".to_string(),
                float_or_null(as_float_okr(&pick(row, &["score", "current", "value"], Value::String(String::new())))),
            );
        }
        "initiatives" => {
            let basis = pick_text(row, &["code"]);
            push_str(&mut entity, "legacy_id", derive_legacy_id(table, row, &basis));
            push_str(&mut entity, "code", pick_text(row, &["code", "initiative_code"]));
            push_str(&mut entity, "title", pick_text(row, &["title", "name", "initiative"]));
            push_str(&mut entity, "owner", pick_text(row, &["owner", "owner_id", "responsible"]));
            push_str(&mut entity, "status", pick_text_default(row, &["status", "state"], "planned"));
        }
        "risks" | "decision_gates" => {
            let basis = pick_text(row, &["code"]);
            push_str(&mut entity, "legacy_id", derive_legacy_id(table, row, &basis));
            push_str(&mut entity, "code", pick_text(row, &["code", "risk_code", "gate_code"]));
            push_str(&mut entity, "title", pick_text(row, &["title", "name", "risk", "gate"]));
            push_str(&mut entity, "status", pick_text_default(row, &["status", "state"], "open"));
        }
        "business_plans" => {
            let version_basis = pick_text(row, &["version"]);
            let language_basis = pick_text_default(row, &["language", "lang"], "en");
            push_str(
                &mut entity,
                "legacy_id",
                derive_legacy_id(table, row, &format!("{version_basis}:{language_basis}")),
            );
            push_str(&mut entity, "version", pick_text(row, &["version", "plan_version"]));
            push_str(&mut entity, "language", pick_text_default(row, &["language", "lang"], "en"));
            push_str(&mut entity, "title", pick_text(row, &["title", "name"]));
            push_str(&mut entity, "body", pick_text(row, &["body", "content", "text", "plan"]));
            entity.insert("is_current".to_string(), Value::Number(Number::from(0)));
            let current = as_bool_okr(
                &pick(row, &["current", "is_current", "active"], Value::String(String::new())),
                false,
            );
            entity.insert("_current".to_string(), Value::Bool(current));
        }
        "knowledge_pages" => {
            let source_path = pick_text(row, &["source_path", "path", "source", "url"]);
            push_str(&mut entity, "legacy_id", derive_legacy_id(table, row, &source_path));
            push_str(&mut entity, "source_path", source_path);
            push_str(&mut entity, "title", pick_text(row, &["title", "name"]));
            push_str(&mut entity, "body", pick_text(row, &["body", "content", "text", "markdown"]));
        }
        "knowledge_entries" => {
            let basis = pick_text(row, &["question", "q", "prompt"]);
            push_str(&mut entity, "legacy_id", derive_legacy_id(table, row, &basis));
            push_str(&mut entity, "question", pick_text(row, &["question", "q", "prompt"]));
            push_str(&mut entity, "answer", pick_text(row, &["answer", "a", "response"]));
            push_str(
                &mut entity,
                "subjects",
                as_subjects(&pick(row, &["subjects", "topics", "tags"], Value::String(String::new()))),
            );
        }
        "products" => {
            let basis = pick_text(row, &["key", "product_key", "sku"]);
            push_str(&mut entity, "legacy_id", derive_legacy_id(table, row, &basis));
            push_str(&mut entity, "key", pick_text(row, &["key", "product_key", "sku"]));
            push_str(&mut entity, "name", pick_text(row, &["name", "title", "product"]));
            push_str(&mut entity, "status", pick_text_default(row, &["status", "state"], "active"));
        }
        "product_features" => {
            let product_key = pick_text(row, &["product_key", "product", "product_id"]);
            let key = pick_text(row, &["key", "feature_key", "code"]);
            push_str(
                &mut entity,
                "legacy_id",
                derive_legacy_id(table, row, &format!("{product_key}:{key}")),
            );
            push_str(&mut entity, "product_key", product_key);
            push_str(&mut entity, "key", key);
            push_str(&mut entity, "name", pick_text(row, &["name", "title", "feature"]));
            push_str(&mut entity, "status", pick_text_default(row, &["status", "state"], "active"));
        }
        "product_plugins" => {
            let product_key = pick_text(row, &["product_key", "product", "product_id"]);
            let key = pick_text(row, &["key", "plugin_key", "code"]);
            push_str(
                &mut entity,
                "legacy_id",
                derive_legacy_id(table, row, &format!("{product_key}:{key}")),
            );
            push_str(&mut entity, "product_key", product_key);
            push_str(&mut entity, "key", key);
            push_str(&mut entity, "name", pick_text(row, &["name", "title", "plugin"]));
            let enabled = as_bool_okr(
                &pick(row, &["enabled", "active"], Value::String(String::new())),
                true,
            );
            entity.insert(
                "enabled".to_string(),
                Value::Number(Number::from(if enabled { 1 } else { 0 })),
            );
        }
        "tasks" => {
            let basis = pick_text(row, &["task_key", "key", "code"]);
            push_str(&mut entity, "legacy_id", derive_legacy_id(table, row, &basis));
            push_str(&mut entity, "task_key", pick_text(row, &["task_key", "key", "code"]));
            push_str(&mut entity, "title", pick_text(row, &["title", "name", "task"]));
            push_str(&mut entity, "status", pick_text_default(row, &["status", "state"], "open"));
            push_str(&mut entity, "owner", pick_text(row, &["owner", "owner_id", "assignee"]));
            push_str(&mut entity, "priority", pick_text_default(row, &["priority", "prio"], "normal"));
            push_str(&mut entity, "due", pick_text(row, &["due", "due_date", "deadline"]));
        }
        _ => {
            let basis = pick_text(row, &["item_key", "title", "name"]);
            push_str(&mut entity, "legacy_id", derive_legacy_id(table, row, &basis));
            push_str(&mut entity, "item_type", pick_text_default(row, &["item_type", "issue_type", "type"], "issue"));
            push_str(&mut entity, "title", pick_text(row, &["title", "name", "item"]));
            push_str(&mut entity, "status", pick_text_default(row, &["status", "state"], "open"));
            push_str(&mut entity, "owner", pick_text(row, &["owner", "owner_id", "assignee"]));
            push_str(&mut entity, "priority", pick_text_default(row, &["priority", "prio"], "normal"));
            push_str(&mut entity, "due", pick_text(row, &["due", "due_date", "deadline"]));
        }
    }
    let legacy_id = str_or_empty(entity.get("legacy_id"));
    if legacy_id.is_empty() {
        return None;
    }
    Some((table.to_string(), entity))
}

pub fn _unused() {
    let _ = py_str_or_empty;
}
