//! Offline, deterministic legacy-XRM finance importer (import_finance.py).

use crate::xrm_tools::categories::normalize_name;
use crate::xrm_tools::sqlite::Connection;
use crate::xrm_tools::value::{
    hex_encode, json_dumps, json_dumps_indent, obj, parse_int_strict, path_suffix, pick,
    py_casefold, py_repr, py_str, py_truthy, round2, row_to_value, sha1, str_or_empty,
    value_as_float, value_to_row, Row, Value,
};
use serde_json::Number;
use std::collections::BTreeMap;
use std::path::Path;

const CUSTOMER_COLUMNS: [&str; 6] = ["legacy_id", "name", "invoice_emails", "cc_emails", "mobile", "status"];
const LEDGER_COLUMNS: [&str; 9] = [
    "legacy_id", "account", "entry_date", "description", "amount", "currency", "category", "person", "source",
];
const TABLES: [&str; 2] = ["customers", "finance_ledger"];

const SCHEMA: [&str; 2] = [
    "CREATE TABLE IF NOT EXISTS customers (legacy_id TEXT PRIMARY KEY, name TEXT NOT NULL, invoice_emails TEXT NOT NULL DEFAULT '[]', cc_emails TEXT NOT NULL DEFAULT '[]', mobile TEXT NOT NULL DEFAULT '', status TEXT NOT NULL DEFAULT '')",
    "CREATE TABLE IF NOT EXISTS finance_ledger (legacy_id TEXT PRIMARY KEY, account TEXT NOT NULL DEFAULT '', entry_date TEXT NOT NULL DEFAULT '', description TEXT NOT NULL DEFAULT '', amount REAL NOT NULL DEFAULT 0, currency TEXT NOT NULL DEFAULT '', category TEXT NOT NULL DEFAULT '', person TEXT NOT NULL DEFAULT '', source TEXT NOT NULL DEFAULT '')",
];

fn columns_for(table: &str) -> &'static [&'static str] {
    if table == "customers" { &CUSTOMER_COLUMNS } else { &LEDGER_COLUMNS }
}

fn text_value(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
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

pub fn parse_date_value(value: &Value) -> Result<String, String> {
    let text = str_or_empty(Some(value)).trim().to_string();
    if text.is_empty() {
        return Err("entry_date is empty".to_string());
    }
    let replaced = text.replace('T', " ");
    let candidate = match replaced.split_once(' ') {
        Some((head, _)) => head.to_string(),
        None => replaced.clone(),
    };
    let parsed = parse_date_candidate(&candidate);
    match parsed {
        Some(iso) => Ok(iso),
        None => Err(format!("unrecognised date: {}", crate::xrm_tools::value::py_repr_str(&text))),
    }
}

pub fn parse_date(text: &str) -> Result<String, String> {
    parse_date_value(&Value::String(text.to_string()))
}

fn parse_date_candidate(candidate: &str) -> Option<String> {
    for (sep, order) in [('-', "ymd"), ('/', "ymd"), ('/', "dmy"), ('-', "dmy"), ('.', "dmy")] {
        if let Some(value) = try_date(candidate, sep, order) {
            return Some(value);
        }
    }
    if candidate.len() == 8 && candidate.chars().all(|ch| ch.is_ascii_digit()) {
        let year = candidate[0..4].parse::<i32>().ok()?;
        let month = candidate[4..6].parse::<i32>().ok()?;
        let day = candidate[6..8].parse::<i32>().ok()?;
        if valid_date(year, month, day) {
            return Some(format!("{year:04}-{month:02}-{day:02}"));
        }
    }
    None
}

fn try_date(candidate: &str, sep: char, order: &str) -> Option<String> {
    let parts: Vec<&str> = candidate.split(sep).collect();
    if parts.len() != 3 {
        return None;
    }
    let year_index = if order == "ymd" { 0 } else { 2 };
    let month_index = if order == "ymd" { 1 } else { 1 };
    let day_index = if order == "ymd" { 2 } else { 0 };
    let year_part = parts.get(year_index)?;
    let month_part = parts.get(month_index)?;
    let day_part = parts.get(day_index)?;
    if year_part.len() < 4 && order == "ymd" {
        return None;
    }
    if year_part.len() > 4 {
        return None;
    }
    if !year_part.chars().all(|ch| ch.is_ascii_digit())
        || !month_part.chars().all(|ch| ch.is_ascii_digit())
        || !day_part.chars().all(|ch| ch.is_ascii_digit())
    {
        return None;
    }
    if month_part.is_empty() || month_part.len() > 2 || day_part.is_empty() || day_part.len() > 2 {
        return None;
    }
    let year = parse_int_strict(year_part)? as i32;
    let month = parse_int_strict(month_part)? as i32;
    let day = parse_int_strict(day_part)? as i32;
    if valid_date(year, month, day) {
        Some(format!("{year:04}-{month:02}-{day:02}"))
    } else {
        None
    }
}

fn valid_date(year: i32, month: i32, day: i32) -> bool {
    if !(1..=9999).contains(&year) || !(1..=12).contains(&month) || day < 1 {
        return false;
    }
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let max_day = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => if leap { 29 } else { 28 },
        _ => return false,
    };
    day <= max_day
}

pub fn parse_amount_value(value: &Value) -> Result<f64, String> {
    if let Value::Bool(_) = value {
        return Err("amount must be a number".to_string());
    }
    let mut amount = if let Value::Number(number) = value {
        number.as_f64().unwrap_or(0.0)
    } else {
        let text = str_or_empty(Some(value)).trim().to_string();
        if text.is_empty() {
            return Err("amount is empty".to_string());
        }
        let negative = text.starts_with('(') && text.ends_with(')');
        let inner = if negative && text.len() >= 2 {
            &text[1..text.len() - 1]
        } else {
            &text[..]
        };
        let cleaned_source = inner
            .replace('\u{00a0}', "")
            .replace(' ', "")
            .replace('\u{2212}', "-");
        let filtered: String = cleaned_source
            .chars()
            .filter(|ch| ch.is_ascii_digit() || matches!(ch, '.' | ',' | '-'))
            .collect();
        if filtered.is_empty() || matches!(filtered.as_str(), "-" | "." | "-.") {
            return Err(format!("unrecognised amount: {}", py_repr(value)));
        }
        let mut normalized = filtered;
        if normalized.contains('.') && normalized.contains(',') {
            let last_comma = normalized.rfind(',');
            let last_dot = normalized.rfind('.');
            if last_comma > last_dot {
                normalized = normalized.replace('.', "").replace(',', ".");
            } else {
                normalized = normalized.replace(',', "");
            }
        } else if normalized.contains(',') {
            let (head, tail) = match normalized.rsplit_once(',') {
                Some(pair) => pair,
                None => ("", ""),
            };
            let digits = head.trim_start_matches('-');
            let thousands = tail.len() == 3
                && !head.is_empty()
                && !digits.is_empty()
                && digits.chars().all(|ch| ch.is_ascii_digit());
            normalized = if thousands {
                normalized.replace(',', "")
            } else {
                normalized.replace(',', ".")
            };
        }
        let parsed = normalized
            .parse::<f64>()
            .map_err(|_| format!("unrecognised amount: {}", py_repr(value)))?;
        if negative {
            -parsed.abs()
        } else {
            parsed
        }
    };
    if !amount.is_finite() {
        return Err(format!("non-finite amount: {}", py_repr(value)));
    }
    amount = round2(amount);
    Ok(amount)
}

pub fn normalize_currency_value(value: &Value) -> String {
    let text = str_or_empty(Some(value)).trim().to_string();
    if text.is_empty() {
        return "UNSPECIFIED".to_string();
    }
    let upper = text.to_uppercase().replace(' ', "");
    match upper.as_str() {
        "$" => return "USD".to_string(),
        "€" => return "EUR".to_string(),
        "£" => return "GBP".to_string(),
        "R$" => return "BRL".to_string(),
        _ => {}
    }
    if upper.len() == 3 && upper.chars().all(|ch| ch.is_ascii_uppercase()) {
        return upper;
    }
    let mut out = String::new();
    let mut prev_underscore = false;
    for ch in upper.chars() {
        if ch.is_ascii_uppercase() || ch.is_ascii_digit() {
            out.push(ch);
            prev_underscore = false;
        } else if !prev_underscore {
            out.push('_');
            prev_underscore = true;
        }
    }
    let trimmed = out.trim_matches('_').to_string();
    if trimmed.is_empty() { "UNSPECIFIED".to_string() } else { trimmed }
}

pub fn parse_email_list(value: Option<&Value>) -> Vec<String> {
    let value = match value {
        None | Some(Value::Null) => return Vec::new(),
        Some(value) => value,
    };
    let items: Vec<String> = match value {
        Value::Array(items) => items.iter().map(py_str).collect(),
        _ => {
            let text = py_str(value).trim().to_string();
            if text.is_empty() {
                return Vec::new();
            }
            let parsed_items: Option<Vec<Value>> = if text.starts_with('[') {
                match serde_json::from_str::<Value>(&text) {
                    Ok(Value::Array(items)) => Some(items),
                    _ => None,
                }
            } else {
                None
            };
            match parsed_items {
                Some(items) => items.iter().map(py_str).collect(),
                None => text
                    .split(',')
                    .flat_map(|part| part.split(';'))
                    .map(|part| part.to_string())
                    .collect(),
            }
        }
    };
    let mut addresses: Vec<String> = Vec::new();
    for item in items {
        let address = py_casefold(item.trim());
        if !address.is_empty() && !addresses.contains(&address) {
            addresses.push(address);
        }
    }
    addresses
}

fn json_string_list(items: &[String]) -> String {
    json_dumps(
        &Value::Array(items.iter().map(|item| Value::String(item.clone())).collect()),
        None, false, true, false,
    )
}

fn classify(row: &Row) -> &'static str {
    let record = py_casefold(&pick_text(row, &["record_type", "type"]));
    let starts_any = |prefixes: &[&str]| prefixes.iter().any(|prefix| record.starts_with(prefix));
    if starts_any(&["customer", "client", "billing"]) {
        return "customers";
    }
    if starts_any(&["ledger", "entry", "transaction", "finance"]) {
        return "finance_ledger";
    }
    if ["entry_date", "date", "amount", "value"].iter().any(|key| row.contains_key(*key)) {
        "finance_ledger"
    } else {
        "customers"
    }
}

pub fn adapt_customer(row: &Row) -> Row {
    let name = pick_text(row, &["name", "customer_name", "company", "display_name"]);
    if normalize_name(&name).is_empty() {
        return Row::new();
    }
    let mut legacy_id = pick_text(row, &["legacy_id", "customer_id", "uuid", "id"]);
    if legacy_id.is_empty() {
        legacy_id = format!("name:{}", normalize_name(&name));
    }
    let invoice = parse_email_list(Some(&pick(row, &["invoice_emails", "invoice_email", "billing_emails"], Value::String(String::new()))));
    let cc = parse_email_list(Some(&pick(row, &["cc_emails", "cc_email", "cc"], Value::String(String::new()))));
    let status_input = py_casefold(&pick_text_default(row, &["status"], "active"));
    let mut out = Row::new();
    out.insert("legacy_id".to_string(), Value::String(legacy_id));
    out.insert("name".to_string(), Value::String(name));
    out.insert("invoice_emails".to_string(), Value::String(json_string_list(&invoice)));
    out.insert("cc_emails".to_string(), Value::String(json_string_list(&cc)));
    out.insert("mobile".to_string(), Value::String(pick_text(row, &["mobile", "phone", "telephone"])));
    out.insert("status".to_string(), Value::String(if status_input.is_empty() { "active".to_string() } else { status_input }));
    out
}

pub fn adapt_ledger(row: &Row) -> Result<Row, String> {
    let entry_date = parse_date_value(&pick(row, &["entry_date", "date", "posted_at", "entry_at"], Value::String(String::new())))?;
    let amount = parse_amount_value(&pick(row, &["amount", "value", "total", "debit_credit"], Value::String(String::new())))?;
    let currency = normalize_currency_value(&pick(row, &["currency", "currency_code", "ccy"], Value::String(String::new())));
    let account_input = pick_text_default(row, &["account", "account_name", "ledger_account"], "general");
    let account = if account_input.is_empty() { "general".to_string() } else { account_input };
    let description = pick_text(row, &["description", "memo", "details", "narrative"]);
    let category_input = py_casefold(&pick_text_default(row, &["category", "bucket"], "uncategorized"));
    let category = if category_input.is_empty() { "uncategorized".to_string() } else { category_input };
    let person = pick_text(row, &["person", "person_name", "contact", "counterparty"]);
    let source_input = pick_text_default(row, &["source", "source_system"], "legacy-xrm");
    let source = if source_input.is_empty() { "legacy-xrm".to_string() } else { source_input };
    let mut legacy_id = pick_text(row, &["legacy_id", "entry_id", "transaction_id", "id"]);
    if legacy_id.is_empty() {
        let basis = format!("{account}|{entry_date}|{description}|{amount:.2}|{currency}|{person}");
        let digest = hex_encode(&sha1(basis.as_bytes()));
        let short: String = digest.chars().take(16).collect();
        legacy_id = format!("ledger:{short}");
    }
    let mut out = Row::new();
    out.insert("legacy_id".to_string(), Value::String(legacy_id));
    out.insert("account".to_string(), Value::String(account));
    out.insert("entry_date".to_string(), Value::String(entry_date));
    out.insert("description".to_string(), Value::String(description));
    out.insert("amount".to_string(), Value::Number(Number::from_f64(amount).unwrap_or(Number::from(0))));
    out.insert("currency".to_string(), Value::String(currency));
    out.insert("category".to_string(), Value::String(category));
    out.insert("person".to_string(), Value::String(person));
    out.insert("source".to_string(), Value::String(source));
    Ok(out)
}

pub fn load_jsonl(path: &str) -> Result<Vec<Row>, String> {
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
    if !matches!(suffix.as_str(), ".jsonl" | ".ndjson" | ".json") {
        return Err(format!("unsupported fixture extension: {}", path_suffix(source)));
    }
    let rows = load_jsonl(source)?;
    let mut meta = Row::new();
    meta.insert("type".to_string(), Value::String("jsonl".to_string()));
    meta.insert("path".to_string(), Value::String(source.to_string()));
    meta.insert("rows".to_string(), Value::Number(Number::from(rows.len() as i64)));
    Ok((rows, meta))
}

struct FinanceStore {
    dry_run: bool,
    conn: Option<Connection>,
    customers: BTreeMap<String, Row>,
    ledger: BTreeMap<String, Row>,
    by_customer_name: BTreeMap<String, Row>,
}

impl FinanceStore {
    fn new(path: &str, dry_run: bool) -> Result<Self, String> {
        let mut store = Self {
            dry_run,
            conn: None,
            customers: BTreeMap::new(),
            ledger: BTreeMap::new(),
            by_customer_name: BTreeMap::new(),
        };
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
            for table in TABLES {
                let rows = match conn.query(&format!("SELECT * FROM {table}"), &[]) {
                    Ok(rows) => rows,
                    Err(_) => continue,
                };
                loaded.push((table.to_string(), rows));
            }
        }
        for (table, rows) in loaded {
            for row in rows {
                let key = str_or_empty(row.get("legacy_id"));
                if table == "customers" {
                    let name = normalize_name(&str_or_empty(row.get("name")));
                    self.by_customer_name.insert(name, row.clone());
                    self.customers.insert(key, row);
                } else {
                    self.ledger.insert(key, row);
                }
            }
        }
        Ok(())
    }

    fn write(&mut self, table: &str, row: Row) -> Result<(), String> {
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
        let key = str_or_empty(row.get("legacy_id"));
        if table == "customers" {
            let name = normalize_name(&str_or_empty(row.get("name")));
            self.by_customer_name.insert(name, row.clone());
            self.customers.insert(key, row);
        } else {
            self.ledger.insert(key, row);
        }
        Ok(())
    }

    fn same(&self, table: &str, existing: &Row, incoming: &Row) -> bool {
        for column in columns_for(table) {
            if *column == "amount" {
                let left = float_or_zero(existing.get(*column));
                let right = float_or_zero(incoming.get(*column));
                if round2(left) != round2(right) {
                    return false;
                }
            } else {
                let left = existing.get(*column).map(py_str).unwrap_or_default();
                let right = incoming.get(*column).map(py_str).unwrap_or_default();
                if left != right {
                    return false;
                }
            }
        }
        true
    }

    fn upsert_customer(&mut self, incoming: Row) -> Result<(String, Row, String), String> {
        let legacy = str_or_empty(incoming.get("legacy_id"));
        let mut existing = self.customers.get(&legacy).cloned();
        let mut matched_by = if existing.is_some() { "legacy_id" } else { "" };
        let mut matched_by_owned = matched_by.to_string();
        if existing.is_none() {
            let name_key = normalize_name(&str_or_empty(incoming.get("name")));
            existing = self.by_customer_name.get(&name_key).cloned();
            matched_by = if existing.is_some() { "name" } else { "" };
            matched_by_owned = matched_by.to_string();
        }
        let existing = match existing {
            Some(existing) => existing,
            None => {
                self.write("customers", incoming.clone())?;
                return Ok(("insert".to_string(), incoming, String::new()));
            }
        };
        let mut target_id = str_or_empty(existing.get("legacy_id"));
        if matched_by == "name" {
            let incoming_real = !legacy.starts_with("name:");
            let existing_real = !target_id.starts_with("name:");
            if incoming_real && existing_real && legacy != target_id {
                return Ok(("duplicate".to_string(), existing, matched_by_owned));
            }
            if existing_real {
                target_id = str_or_empty(existing.get("legacy_id"));
            } else if incoming_real {
                target_id = legacy.clone();
            }
        }
        let mut merged = existing.clone();
        for (name, value) in &incoming {
            merged.insert(name.clone(), value.clone());
        }
        merged.insert("legacy_id".to_string(), Value::String(target_id));
        if self.same("customers", &existing, &merged) {
            return Ok(("skip".to_string(), existing, matched_by_owned));
        }
        let existing_key = str_or_empty(existing.get("legacy_id"));
        let existing_name = normalize_name(&str_or_empty(existing.get("name")));
        self.customers.remove(&existing_key);
        self.by_customer_name.remove(&existing_name);
        self.write("customers", merged.clone())?;
        Ok(("update".to_string(), merged, matched_by_owned))
    }

    fn upsert_ledger(&mut self, incoming: Row) -> Result<(String, Row), String> {
        let legacy = str_or_empty(incoming.get("legacy_id"));
        let existing = self.ledger.get(&legacy).cloned();
        let existing = match existing {
            Some(existing) => existing,
            None => {
                self.write("finance_ledger", incoming.clone())?;
                return Ok(("insert".to_string(), incoming));
            }
        };
        if self.same("finance_ledger", &existing, &incoming) {
            return Ok(("skip".to_string(), existing));
        }
        self.write("finance_ledger", incoming.clone())?;
        Ok(("update".to_string(), incoming))
    }

    fn close(mut self) {
        if let Some(conn) = self.conn.take() {
            conn.close();
        }
    }
}

fn float_or_zero(value: Option<&Value>) -> f64 {
    match value {
        None => 0.0,
        Some(value) if !py_truthy(value) => 0.0,
        Some(value) => value_as_float(value).unwrap_or(0.0),
    }
}

#[derive(Default, Clone)]
pub struct Filters {
    pub from_date: String,
    pub to_date: String,
    pub account: String,
    pub category: String,
    pub person: String,
    pub currency: String,
}

impl Filters {
    pub fn non_empty_row(&self) -> Row {
        let mut row = Row::new();
        for (key, value) in [
            ("from_date", &self.from_date),
            ("to_date", &self.to_date),
            ("account", &self.account),
            ("category", &self.category),
            ("person", &self.person),
            ("currency", &self.currency),
        ] {
            if !value.is_empty() {
                row.insert(key.to_string(), Value::String(value.clone()));
            }
        }
        row
    }
}

fn matches_filter(row: &Row, filters: &Filters) -> bool {
    let entry_date = str_or_empty(row.get("entry_date"));
    if !filters.from_date.is_empty() && entry_date < filters.from_date {
        return false;
    }
    if !filters.to_date.is_empty() && entry_date > filters.to_date {
        return false;
    }
    for (field, wanted) in [
        ("account", &filters.account),
        ("category", &filters.category),
        ("person", &filters.person),
    ] {
        let want = py_casefold(wanted.trim());
        if !want.is_empty() && py_casefold(&str_or_empty(row.get(field))) != want {
            return false;
        }
    }
    let currency = filters.currency.trim().to_uppercase();
    if !currency.is_empty() && str_or_empty(row.get("currency")) != currency {
        return false;
    }
    true
}

fn add_total(groups: &mut BTreeMap<String, (i64, f64)>, key: &str, amount: f64) {
    let entry = groups.entry(key.to_string()).or_insert((0, 0.0));
    entry.0 += 1;
    entry.1 += amount;
}

fn finalize(groups: &BTreeMap<String, (i64, f64)>) -> Value {
    let mut map = serde_json::Map::new();
    for (key, (count, amount)) in groups {
        map.insert(
            key.clone(),
            obj(vec![
                ("count", Value::Number(Number::from(*count))),
                ("amount", Value::Number(Number::from_f64(round2(*amount)).unwrap_or(Number::from(0)))),
            ]),
        );
    }
    Value::Object(map)
}

fn summarize(rows: &[Row]) -> Value {
    let mut by_currency: BTreeMap<String, (i64, f64)> = BTreeMap::new();
    let mut by_period: BTreeMap<String, BTreeMap<String, (i64, f64)>> = BTreeMap::new();
    for row in rows {
        let currency = str_or_empty(row.get("currency"));
        let amount = row.get("amount").and_then(value_as_float).unwrap_or(0.0);
        add_total(&mut by_currency, &currency, amount);
        let entry_date = str_or_empty(row.get("entry_date"));
        let period: String = entry_date.chars().take(7).collect();
        let bucket = by_period.entry(period).or_default();
        add_total(bucket, &currency, amount);
    }
    let mut periods = serde_json::Map::new();
    for (period, groups) in &by_period {
        periods.insert(period.clone(), finalize(groups));
    }
    obj(vec![
        ("rows", Value::Number(Number::from(rows.len() as i64))),
        ("by_currency", finalize(&by_currency)),
        ("by_period", Value::Object(periods)),
    ])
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

pub fn run(
    rows: &[Row],
    source_meta: &Row,
    target: &str,
    dry_run: bool,
    filters: &Filters,
) -> Result<Value, String> {
    let mut store = FinanceStore::new(target, dry_run)?;
    let mut counts = empty_counts();
    let mut warnings: Vec<Value> = Vec::new();
    let mut ledger_rows: Vec<Row> = Vec::new();
    let mut skipped_by_filter = 0i64;
    for raw in rows {
        let table = classify(raw);
        let row = if table == "customers" {
            adapt_customer(raw)
        } else {
            adapt_ledger(raw)?
        };
        if row.is_empty() {
            inc(&mut counts, table, "skip");
            warnings.push(obj(vec![
                ("code", Value::String("empty_row".to_string())),
                ("table", Value::String(table.to_string())),
            ]));
            continue;
        }
        if table == "finance_ledger" {
            if !matches_filter(&row, filters) {
                skipped_by_filter += 1;
                continue;
            }
            ledger_rows.push(row.clone());
            let (status, _stored) = store.upsert_ledger(row.clone())?;
            inc(&mut counts, table, &status);
            let legacy_id = str_or_empty(row.get("legacy_id"));
            if legacy_id.starts_with("ledger:") {
                warnings.push(obj(vec![
                    ("code", Value::String("derived_legacy_id".to_string())),
                    ("table", Value::String(table.to_string())),
                    ("legacy_id", Value::String(legacy_id)),
                    (
                        "note",
                        Value::String("no ledger id in source; derived from entry fields".to_string()),
                    ),
                ]));
            }
            continue;
        }
        let legacy_id = str_or_empty(row.get("legacy_id"));
        let (status, stored, matched_by) = store.upsert_customer(row)?;
        inc(&mut counts, table, &status);
        if status == "duplicate" {
            warnings.push(obj(vec![
                ("code", Value::String("customer_identity_conflict".to_string())),
                ("table", Value::String(table.to_string())),
                ("legacy_id", Value::String(legacy_id.clone())),
                (
                    "existing_legacy_id",
                    stored.get("legacy_id").cloned().unwrap_or(Value::Null),
                ),
                ("matched_by", Value::String(matched_by)),
                (
                    "note",
                    Value::String(
                        "normalised name matched a customer with a different legacy id; skipped"
                            .to_string(),
                    ),
                ),
            ]));
        }
        if legacy_id.starts_with("name:") {
            warnings.push(obj(vec![
                ("code", Value::String("derived_legacy_id".to_string())),
                ("table", Value::String(table.to_string())),
                ("legacy_id", Value::String(legacy_id)),
                (
                    "note",
                    Value::String("no customer id in source; derived from normalised name".to_string()),
                ),
            ]));
        }
    }
    let mut totals = serde_json::Map::new();
    for key in ["insert", "update", "skip", "duplicate"] {
        let mut total = 0i64;
        for table in TABLES {
            total += counts.get(table).and_then(|row| row.get(key)).copied().unwrap_or(0);
        }
        totals.insert(key.to_string(), Value::Number(Number::from(total)));
    }
    let ledger_totals = summarize(&ledger_rows);
    let mut counts_value = serde_json::Map::new();
    for (table, row) in &counts {
        let mut inner = serde_json::Map::new();
        for (key, value) in row {
            inner.insert(key.clone(), Value::Number(Number::from(*value)));
        }
        counts_value.insert(table.clone(), Value::Object(inner));
    }
    store.close();
    Ok(obj(vec![
        ("dry_run", Value::Bool(dry_run)),
        ("source", row_to_value(source_meta)),
        (
            "target",
            obj(vec![
                ("path", Value::String(target.to_string())),
                ("written", Value::Bool(!dry_run)),
            ]),
        ),
        ("filters", row_to_value(&filters.non_empty_row())),
        ("skipped_by_filter", Value::Number(Number::from(skipped_by_filter))),
        ("counts", Value::Object(counts_value)),
        ("totals", Value::Object(totals)),
        ("ledger_totals", ledger_totals),
        ("warnings", Value::Array(warnings)),
    ]))
}

pub struct CliFilters {
    pub from_date: Option<String>,
    pub to_date: Option<String>,
    pub account: Option<String>,
    pub category: Option<String>,
    pub person: Option<String>,
    pub currency: Option<String>,
}

pub fn parse_filters_cli(raw: &CliFilters) -> Result<Filters, String> {
    let from_date = match &raw.from_date {
        Some(value) if !value.is_empty() => parse_date_value(&Value::String(value.clone()))?,
        _ => String::new(),
    };
    let to_date = match &raw.to_date {
        Some(value) if !value.is_empty() => parse_date_value(&Value::String(value.clone()))?,
        _ => String::new(),
    };
    let account = py_casefold(raw.account.clone().unwrap_or_default().trim());
    let category = py_casefold(raw.category.clone().unwrap_or_default().trim());
    let person = py_casefold(raw.person.clone().unwrap_or_default().trim());
    let currency = match &raw.currency {
        Some(value) if !value.is_empty() => normalize_currency_value(&Value::String(value.clone())),
        _ => String::new(),
    };
    if !from_date.is_empty() && !to_date.is_empty() && from_date > to_date {
        return Err("--from-date must not be after --to-date".to_string());
    }
    Ok(Filters { from_date, to_date, account, category, person, currency })
}

pub fn main_cli(argv: &[String]) -> i32 {
    let mut source: Option<String> = std::env::var("XRM_FINANCE_SOURCE").ok().filter(|value| !value.is_empty());
    let mut target = std::env::var("XRM_FINANCE_TARGET_DB").unwrap_or_else(|_| "xrm_finance_target.db".to_string());
    let mut apply = false;
    let mut dry_run_flag = false;
    let mut json = false;
    let mut raw_filters = CliFilters { from_date: None, to_date: None, account: None, category: None, person: None, currency: None };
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
        let outcome: Result<(), String> = match flag.as_str() {
            "--source" => take_value(&mut index).map(|value| source = Some(value)),
            "--target" => take_value(&mut index).map(|value| target = value),
            "--from-date" => take_value(&mut index).map(|value| raw_filters.from_date = Some(value)),
            "--to-date" => take_value(&mut index).map(|value| raw_filters.to_date = Some(value)),
            "--account" => take_value(&mut index).map(|value| raw_filters.account = Some(value)),
            "--category" => take_value(&mut index).map(|value| raw_filters.category = Some(value)),
            "--person" => take_value(&mut index).map(|value| raw_filters.person = Some(value)),
            "--currency" => take_value(&mut index).map(|value| raw_filters.currency = Some(value)),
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
                println!("usage: import_finance --source FILE [--target FILE] [--dry-run | --apply] [filters] [--json]");
                std::process::exit(0);
            }
            other => Err(format!("unrecognized arguments: {other}")),
        };
        if let Err(message) = outcome {
            eprintln!("import_finance: error: {message}");
            return 2;
        }
        index += 1;
    }
    if dry_run_flag && apply {
        eprintln!("import_finance: error: argument --apply: not allowed with argument --dry-run");
        return 2;
    }
    let result = (|| -> Result<Value, String> {
        let source = match source {
            Some(source) => source,
            None => return Err("provide --source FILE".to_string()),
        };
        let (rows, meta) = load_source(&source)?;
        let filters = parse_filters_cli(&raw_filters)?;
        run(&rows, &meta, &target, !apply, &filters)
    })();
    let report = match result {
        Ok(report) => report,
        Err(message) => {
            eprintln!("xrm-finance-import: {message}");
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
    println!("xrm-finance-import {mode}: {source_rows} source rows from {source_type}");
    for table in TABLES {
        let row = report.get("counts").and_then(|v| v.get(table)).cloned().unwrap_or(Value::Null);
        let get = |key: &str| row.get(key).map(py_str).unwrap_or_else(|| "0".to_string());
        println!(
            "  {table:<14} insert={:>3} update={:>3} skip={:>3} duplicate={:>3}",
            get("insert"), get("update"), get("skip"), get("duplicate")
        );
    }
    let totals = report.get("totals").cloned().unwrap_or(Value::Null);
    let get = |key: &str| totals.get(key).map(py_str).unwrap_or_else(|| "0".to_string());
    println!(
        "  totals         insert={:>3} update={:>3} skip={:>3} duplicate={:>3}",
        get("insert"), get("update"), get("skip"), get("duplicate")
    );
    if let Some(by_currency) = report.get("ledger_totals").and_then(|v| v.get("by_currency")).and_then(|v| v.as_object()) {
        for (currency, bucket) in by_currency {
            let count = bucket.get("count").map(py_str).unwrap_or_default();
            let amount = bucket.get("amount").and_then(value_as_float).unwrap_or(0.0);
            println!("  {currency:<14} count={count:>3} amount={amount:.2}");
        }
    }
    let skipped = report.get("skipped_by_filter").map(py_str).unwrap_or_default();
    if skipped != "0" && !skipped.is_empty() {
        println!("  filtered out   {skipped} ledger rows");
    }
    let warning_count = report.get("warnings").and_then(|v| v.as_array()).map(|items| items.len()).unwrap_or(0);
    if warning_count > 0 {
        println!("  warnings       {warning_count}");
    }
    if dry_run {
        println!("  target not written (use --apply to persist)");
    }
    0
}
