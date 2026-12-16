//! SQLite target store for the XRM OKR/knowledge/product/work-item importer.

use crate::xrm_tools::okr_mapping::{columns_for, TABLES};
use crate::xrm_tools::sqlite::Connection;
use crate::xrm_tools::value::{
    parse_int_strict, py_str, py_truthy, str_or_empty, value_as_float, Row, Value,
};
use std::collections::BTreeMap;
use std::path::Path;

const SCHEMA: [&str; 14] = [
    "CREATE TABLE IF NOT EXISTS objectives (legacy_id TEXT PRIMARY KEY, code TEXT NOT NULL DEFAULT '', title TEXT NOT NULL DEFAULT '', year INTEGER, owner TEXT NOT NULL DEFAULT '', status TEXT NOT NULL DEFAULT '')",
    "CREATE TABLE IF NOT EXISTS key_results (legacy_id TEXT PRIMARY KEY, objective_code TEXT NOT NULL DEFAULT '', code TEXT NOT NULL DEFAULT '', metric TEXT NOT NULL DEFAULT '', baseline REAL, target REAL, owner TEXT NOT NULL DEFAULT '', score REAL)",
    "CREATE TABLE IF NOT EXISTS initiatives (legacy_id TEXT PRIMARY KEY, code TEXT NOT NULL DEFAULT '', title TEXT NOT NULL DEFAULT '', owner TEXT NOT NULL DEFAULT '', status TEXT NOT NULL DEFAULT '')",
    "CREATE TABLE IF NOT EXISTS risks (legacy_id TEXT PRIMARY KEY, code TEXT NOT NULL DEFAULT '', title TEXT NOT NULL DEFAULT '', status TEXT NOT NULL DEFAULT '')",
    "CREATE TABLE IF NOT EXISTS decision_gates (legacy_id TEXT PRIMARY KEY, code TEXT NOT NULL DEFAULT '', title TEXT NOT NULL DEFAULT '', status TEXT NOT NULL DEFAULT '')",
    "CREATE TABLE IF NOT EXISTS business_plans (legacy_id TEXT PRIMARY KEY, version TEXT NOT NULL DEFAULT '', language TEXT NOT NULL DEFAULT '', title TEXT NOT NULL DEFAULT '', body TEXT NOT NULL DEFAULT '', is_current INTEGER NOT NULL DEFAULT 0)",
    "CREATE TABLE IF NOT EXISTS knowledge_pages (legacy_id TEXT PRIMARY KEY, source_path TEXT NOT NULL DEFAULT '', title TEXT NOT NULL DEFAULT '', body TEXT NOT NULL DEFAULT '')",
    "CREATE TABLE IF NOT EXISTS knowledge_entries (legacy_id TEXT PRIMARY KEY, question TEXT NOT NULL DEFAULT '', answer TEXT NOT NULL DEFAULT '', subjects TEXT NOT NULL DEFAULT '[]')",
    "CREATE TABLE IF NOT EXISTS products (legacy_id TEXT PRIMARY KEY, key TEXT NOT NULL DEFAULT '', name TEXT NOT NULL DEFAULT '', status TEXT NOT NULL DEFAULT '')",
    "CREATE TABLE IF NOT EXISTS product_features (legacy_id TEXT PRIMARY KEY, product_key TEXT NOT NULL DEFAULT '', key TEXT NOT NULL DEFAULT '', name TEXT NOT NULL DEFAULT '', status TEXT NOT NULL DEFAULT '')",
    "CREATE TABLE IF NOT EXISTS product_plugins (legacy_id TEXT PRIMARY KEY, product_key TEXT NOT NULL DEFAULT '', key TEXT NOT NULL DEFAULT '', name TEXT NOT NULL DEFAULT '', enabled INTEGER NOT NULL DEFAULT 1)",
    "CREATE TABLE IF NOT EXISTS tasks (legacy_id TEXT PRIMARY KEY, task_key TEXT NOT NULL DEFAULT '', title TEXT NOT NULL DEFAULT '', status TEXT NOT NULL DEFAULT '', owner TEXT NOT NULL DEFAULT '', priority TEXT NOT NULL DEFAULT '', due TEXT NOT NULL DEFAULT '')",
    "CREATE TABLE IF NOT EXISTS items (legacy_id TEXT PRIMARY KEY, item_type TEXT NOT NULL DEFAULT '', title TEXT NOT NULL DEFAULT '', status TEXT NOT NULL DEFAULT '', owner TEXT NOT NULL DEFAULT '', priority TEXT NOT NULL DEFAULT '', due TEXT NOT NULL DEFAULT '')",
    "CREATE UNIQUE INDEX IF NOT EXISTS idx_business_plans_current ON business_plans(is_current) WHERE is_current = 1",
];

#[derive(PartialEq)]
enum Norm {
    Null,
    Text(String),
    Int(i64),
    Float(f64),
}

fn is_integer_column(column: &str) -> bool {
    matches!(column, "year" | "is_current" | "enabled")
}

fn is_real_column(column: &str) -> bool {
    matches!(column, "baseline" | "target" | "score")
}

fn coerce_int(value: &Value) -> i64 {
    match value {
        Value::Bool(flag) => if *flag { 1 } else { 0 },
        Value::Number(number) => {
            if let Some(int_value) = number.as_i64() {
                int_value
            } else if let Some(uint_value) = number.as_u64() {
                uint_value as i64
            } else if let Some(float_value) = number.as_f64() {
                float_value.trunc() as i64
            } else {
                0
            }
        }
        Value::String(text) => parse_int_strict(text).unwrap_or(0),
        _ => 0,
    }
}

fn coerce_float(value: &Value) -> f64 {
    match value {
        Value::Bool(flag) => if *flag { 1.0 } else { 0.0 },
        Value::Number(number) => number.as_f64().unwrap_or(0.0),
        Value::String(text) => text.trim().parse::<f64>().unwrap_or(0.0),
        _ => 0.0,
    }
}

fn normalize_value(column: &str, value: Option<&Value>) -> Norm {
    let missing = match value {
        None | Some(Value::Null) => true,
        Some(Value::String(text)) if text.is_empty() => true,
        _ => false,
    };
    if missing {
        return if is_integer_column(column) || is_real_column(column) {
            Norm::Null
        } else {
            Norm::Text(String::new())
        };
    }
    let value = match value {
        Some(value) => value,
        None => return Norm::Null,
    };
    if is_integer_column(column) {
        Norm::Int(coerce_int(value))
    } else if is_real_column(column) {
        Norm::Float(coerce_float(value))
    } else {
        Norm::Text(py_str(value))
    }
}

fn same_row(table: &str, left: &Row, right: &Row) -> bool {
    columns_for(table).iter().all(|column| {
        normalize_value(column, left.get(*column)) == normalize_value(column, right.get(*column))
    })
}

pub struct Store {
    dry_run: bool,
    conn: Option<Connection>,
    rows: BTreeMap<String, BTreeMap<String, Row>>,
}

impl Store {
    pub fn new(path: &str, dry_run: bool) -> Result<Self, String> {
        let mut rows = BTreeMap::new();
        for table in TABLES {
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
                let legacy = str_or_empty(row.get("legacy_id"));
                if let Some(map) = self.rows.get_mut(&table) {
                    map.insert(legacy, row);
                }
            }
        }
        Ok(())
    }

    pub fn match_row(&self, table: &str, legacy_id: &str) -> Option<Row> {
        self.rows.get(table).and_then(|map| map.get(legacy_id)).cloned()
    }

    pub fn upsert(&mut self, table: &str, incoming: &Row) -> Result<(String, Row), String> {
        let mut row = Row::new();
        for column in columns_for(table) {
            row.insert(
                column.to_string(),
                incoming.get(*column).cloned().unwrap_or(Value::Null),
            );
        }
        let legacy = str_or_empty(row.get("legacy_id"));
        let existing = self.match_row(table, &legacy);
        if let Some(existing) = existing {
            if same_row(table, &existing, &row) {
                return Ok(("skip".to_string(), existing));
            }
            self.write(table, row.clone(), true)?;
            return Ok(("update".to_string(), row));
        }
        self.write(table, row.clone(), false)?;
        Ok(("insert".to_string(), row))
    }

    fn write(&mut self, table: &str, row: Row, is_update: bool) -> Result<(), String> {
        let columns = columns_for(table);
        let legacy = str_or_empty(row.get("legacy_id"));
        if !self.dry_run {
            if let Some(conn) = &self.conn {
                let params: Vec<Value> = columns
                    .iter()
                    .map(|column| row.get(*column).cloned().unwrap_or(Value::Null))
                    .collect();
                if is_update {
                    let update_columns: Vec<&str> = columns
                        .iter()
                        .copied()
                        .filter(|column| *column != "legacy_id")
                        .collect();
                    let assignments: Vec<String> = update_columns
                        .iter()
                        .map(|column| format!("{column} = ?"))
                        .collect();
                    let mut update_values: Vec<Value> = Vec::new();
                    for column in &update_columns {
                        update_values.push(row.get(*column).cloned().unwrap_or(Value::Null));
                    }
                    update_values.push(Value::String(legacy.clone()));
                    let sql = format!(
                        "UPDATE {table} SET {} WHERE legacy_id = ?",
                        assignments.join(", ")
                    );
                    conn.execute(&sql, &update_values)?;
                } else {
                    let placeholders = vec!["?"; columns.len()].join(", ");
                    let sql = format!(
                        "INSERT INTO {table} ({}) VALUES ({placeholders})",
                        columns.join(", ")
                    );
                    conn.execute(&sql, &params)?;
                }
            }
        }
        if let Some(map) = self.rows.get_mut(table) {
            map.insert(legacy, row);
        }
        Ok(())
    }

    pub fn ensure_single_current(&mut self, legacy_id: &str) -> Result<(), String> {
        if legacy_id.is_empty() {
            return Ok(());
        }
        let mut to_clear: Vec<String> = Vec::new();
        if let Some(map) = self.rows.get("business_plans") {
            for (other_id, row) in map {
                if other_id == legacy_id {
                    continue;
                }
                if let Some(value) = row.get("is_current") {
                    if py_truthy(value) {
                        to_clear.push(other_id.clone());
                    }
                }
            }
        }
        for other_id in to_clear {
            if let Some(map) = self.rows.get_mut("business_plans") {
                if let Some(row) = map.get_mut(&other_id) {
                    row.insert("is_current".to_string(), Value::from(0i64));
                }
            }
            if !self.dry_run {
                if let Some(conn) = &self.conn {
                    conn.execute(
                        "UPDATE business_plans SET is_current = 0 WHERE legacy_id = ?",
                        &[Value::String(other_id)],
                    )?;
                }
            }
        }
        Ok(())
    }

    pub fn counts(&self) -> BTreeMap<String, i64> {
        let mut out = BTreeMap::new();
        for table in TABLES {
            let count = self.rows.get(table).map(|map| map.len() as i64).unwrap_or(0);
            out.insert(table.to_string(), count);
        }
        out
    }

    pub fn close(mut self) {
        if let Some(conn) = self.conn.take() {
            conn.close();
        }
    }
}
