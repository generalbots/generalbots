//! Pure rules for the XRM portfolio mirror (integrity.py).

use crate::xrm_tools::categories::{is_canonical, map_category, normalize_name, CANONICAL_CATEGORIES};
use crate::xrm_tools::value::{
    json_dumps, obj, py_casefold, py_str, py_str_or_empty, row_to_value, str_or_empty, Row, Value,
};
use serde_json::Number;
use std::collections::{BTreeMap, HashSet};

pub const PORTFOLIO_CATEGORIES: [&str; 4] =
    ["investor_fund", "investor_angel", "partner", "customer"];
pub const LEAD_CATEGORY: &str = "lead";
pub const TABLE_ORDER: [&str; 3] = ["accounts", "contacts", "leads"];

pub fn name_field(table: &str) -> &'static str {
    match table {
        "accounts" => "name",
        "contacts" => "full_name",
        _ => "title",
    }
}

pub fn as_flag(value: Option<&Value>) -> i64 {
    match value {
        None | Some(Value::Null) => 0,
        Some(Value::Bool(flag)) => if *flag { 1 } else { 0 },
        Some(Value::Number(number)) => number
            .as_f64()
            .map(|value| if value != 0.0 { 1 } else { 0 })
            .unwrap_or(0),
        Some(other) => {
            let text = py_casefold(&py_str_or_empty(other).trim());
            if matches!(text.as_str(), "1" | "true" | "yes" | "y" | "sim" | "dnc") { 1 } else { 0 }
        }
    }
}

fn item_text(item: &Value) -> String {
    py_str(item).trim().to_string()
}

pub fn normalize_tags(value: Option<&Value>) -> String {
    let mut items: Vec<String> = Vec::new();
    let mut parsed_list = false;
    match value {
        Some(Value::Array(items_value)) => {
            for item in items_value {
                items.push(item_text(item));
            }
            parsed_list = true;
        }
        _ => {
            let text = match value {
                Some(value) => py_str_or_empty(value).trim().to_string(),
                None => String::new(),
            };
            if text.starts_with('[') {
                if let Ok(Value::Array(parsed)) = serde_json::from_str::<Value>(&text) {
                    for item in &parsed {
                        items.push(item_text(item));
                    }
                    parsed_list = true;
                }
            }
            if !parsed_list {
                for part in text.replace(';', ",").split(',').map(|part| part.trim().to_string()) {
                    items.push(part);
                }
            }
        }
    }
    let mut seen: Vec<String> = Vec::new();
    for item in items {
        if !item.is_empty() && !seen.contains(&item) {
            seen.push(item);
        }
    }
    json_dumps(
        &Value::Array(seen.into_iter().map(Value::String).collect()),
        None, false, true, false,
    )
}

pub fn expected_category(table: &str, row: &Row) -> String {
    if table == "leads" {
        return LEAD_CATEGORY.to_string();
    }
    let legacy_kind = str_or_empty(row.get("legacy_kind")).trim().to_string();
    let legacy_type = str_or_empty(row.get("legacy_contact_type")).trim().to_string();
    if !legacy_kind.is_empty() || !legacy_type.is_empty() {
        let mapped = map_category(&legacy_kind, &legacy_type);
        return if mapped == LEAD_CATEGORY { "other".to_string() } else { mapped };
    }
    let stored = str_or_empty(row.get("category")).trim().to_string();
    if is_canonical(&stored) && stored != LEAD_CATEGORY {
        stored
    } else {
        "other".to_string()
    }
}

pub fn plan_row(table: &str, row: &Row) -> (Row, Vec<String>) {
    let mut values = Row::new();
    let mut codes: Vec<String> = Vec::new();
    let category = str_or_empty(row.get("category")).trim().to_string();
    let wanted = expected_category(table, row);
    if category != wanted {
        values.insert("category".to_string(), Value::String(wanted));
        codes.push("category_mismatch".to_string());
    }
    let field = name_field(table);
    let name = str_or_empty(row.get(field)).trim().to_string();
    if !name.is_empty() {
        let normalized = normalize_name(&name);
        let stored = str_or_empty(row.get("normalized_name"));
        if stored != normalized {
            values.insert("normalized_name".to_string(), Value::String(normalized));
            codes.push("normalized_name".to_string());
        }
    }
    let dnc = as_flag(row.get("do_not_contact"));
    let stored_dnc = row.get("do_not_contact").cloned().unwrap_or(Value::Null);
    if py_str(&stored_dnc) != dnc.to_string() {
        values.insert("do_not_contact".to_string(), Value::Number(Number::from(dnc)));
        codes.push("do_not_contact".to_string());
    }
    if row.contains_key("tags") {
        let tags = normalize_tags(row.get("tags"));
        let stored_tags = str_or_empty(row.get("tags"));
        if stored_tags != tags {
            values.insert("tags".to_string(), Value::String(tags));
            codes.push("tags".to_string());
        }
    }
    (values, codes)
}

pub fn portfolio_counts(rows_by_table: &BTreeMap<String, Vec<Row>>) -> Value {
    let mut counts: BTreeMap<String, BTreeMap<String, i64>> = BTreeMap::new();
    for slug in CANONICAL_CATEGORIES {
        let mut inner = BTreeMap::new();
        for table in TABLE_ORDER {
            inner.insert(table.to_string(), 0i64);
        }
        counts.insert(slug.to_string(), inner);
    }
    for (table, rows) in rows_by_table {
        for row in rows {
            let category = str_or_empty(row.get("category"));
            if let Some(inner) = counts.get_mut(&category) {
                let entry = inner.entry(table.clone()).or_insert(0);
                *entry += 1;
            }
        }
    }
    let mut map = serde_json::Map::new();
    for (slug, inner) in counts {
        let mut values = serde_json::Map::new();
        for (table, count) in inner {
            values.insert(table, Value::Number(Number::from(count)));
        }
        map.insert(slug, Value::Object(values));
    }
    Value::Object(map)
}

pub fn portfolio_summary(rows_by_table: &BTreeMap<String, Vec<Row>>) -> Value {
    let mut summary = serde_json::Map::new();
    for (table, rows) in rows_by_table {
        summary.insert(table.clone(), Value::Number(Number::from(rows.len() as i64)));
    }
    let mut portfolio_rows = 0i64;
    let mut used: HashSet<String> = HashSet::new();
    for rows in rows_by_table.values() {
        for row in rows {
            let category = str_or_empty(row.get("category"));
            if PORTFOLIO_CATEGORIES.contains(&category.as_str()) {
                portfolio_rows += 1;
            }
            if !category.is_empty() {
                used.insert(category);
            }
        }
    }
    summary.insert("portfolio_rows".to_string(), Value::Number(Number::from(portfolio_rows)));
    summary.insert("categories_used".to_string(), Value::Number(Number::from(used.len() as i64)));
    Value::Object(summary)
}

pub fn unrepaired_contact_links(contacts: &[Row], account_ids: &HashSet<String>) -> Vec<Value> {
    let mut issues = Vec::new();
    for contact in contacts {
        let account_id = str_or_empty(contact.get("account_id"));
        if !account_id.is_empty() && !account_ids.contains(&account_id) {
            issues.push(obj(vec![
                ("code", Value::String("contact_without_account".to_string())),
                ("table", Value::String("contacts".to_string())),
                ("id", Value::String(str_or_empty(contact.get("id")))),
                (
                    "detail",
                    Value::String(format!("account_id {account_id} is not in accounts")),
                ),
            ]));
        }
    }
    issues
}

pub fn row_json(row: &Row) -> Value {
    row_to_value(row)
}
