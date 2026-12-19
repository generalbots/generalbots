//! SQLite target store for the legacy XRM entity importer.

use crate::xrm_tools::categories::{identity_key, normalize_name};
use crate::xrm_tools::sqlite::Connection;
use crate::xrm_tools::value::{
    dedup_preserve, obj, py_casefold, py_str, str_or_empty, text_or_empty, value_to_row, Row, Value,
};
use serde_json::Number;
use std::collections::{BTreeMap, HashSet};
use std::path::Path;

pub const ACCOUNT_COLUMNS: [&str; 16] = [
    "id", "legacy_id", "category", "legacy_kind", "legacy_contact_type", "name",
    "normalized_name", "email", "phone", "website", "domain", "source", "status",
    "tags", "owner", "do_not_contact",
];
pub const CONTACT_COLUMNS: [&str; 19] = [
    "id", "legacy_id", "account_id", "category", "legacy_kind", "legacy_contact_type",
    "first_name", "last_name", "full_name", "normalized_name", "email", "phone",
    "role", "domain", "source", "status", "tags", "owner", "do_not_contact",
];
pub const LEAD_COLUMNS: [&str; 15] = [
    "id", "legacy_id", "category", "legacy_kind", "legacy_contact_type", "title",
    "normalized_name", "email", "phone", "domain", "source", "status", "tags",
    "owner", "do_not_contact",
];

pub fn columns_for(table: &str) -> Option<&'static [&'static str]> {
    match table {
        "accounts" => Some(&ACCOUNT_COLUMNS),
        "contacts" => Some(&CONTACT_COLUMNS),
        "leads" => Some(&LEAD_COLUMNS),
        _ => None,
    }
}

pub fn name_field(table: &str) -> &'static str {
    match table {
        "accounts" => "name",
        "contacts" => "full_name",
        _ => "title",
    }
}

pub const TABLES: [&str; 3] = ["accounts", "contacts", "leads"];

const SCHEMA: [&str; 6] = [
    "CREATE TABLE IF NOT EXISTS accounts (id TEXT PRIMARY KEY, legacy_id TEXT, category TEXT NOT NULL, legacy_kind TEXT NOT NULL DEFAULT '', legacy_contact_type TEXT NOT NULL DEFAULT '', name TEXT NOT NULL, normalized_name TEXT NOT NULL, email TEXT NOT NULL DEFAULT '', phone TEXT NOT NULL DEFAULT '', website TEXT NOT NULL DEFAULT '', domain TEXT NOT NULL DEFAULT '', source TEXT NOT NULL DEFAULT '', status TEXT NOT NULL DEFAULT '', tags TEXT NOT NULL DEFAULT '[]', owner TEXT NOT NULL DEFAULT '', do_not_contact INTEGER NOT NULL DEFAULT 0, UNIQUE(normalized_name, category))",
    "CREATE TABLE IF NOT EXISTS contacts (id TEXT PRIMARY KEY, legacy_id TEXT, account_id TEXT NOT NULL DEFAULT '', category TEXT NOT NULL, legacy_kind TEXT NOT NULL DEFAULT '', legacy_contact_type TEXT NOT NULL DEFAULT '', first_name TEXT NOT NULL DEFAULT '', last_name TEXT NOT NULL DEFAULT '', full_name TEXT NOT NULL, normalized_name TEXT NOT NULL, email TEXT NOT NULL DEFAULT '', phone TEXT NOT NULL DEFAULT '', role TEXT NOT NULL DEFAULT '', domain TEXT NOT NULL DEFAULT '', source TEXT NOT NULL DEFAULT '', status TEXT NOT NULL DEFAULT '', tags TEXT NOT NULL DEFAULT '[]', owner TEXT NOT NULL DEFAULT '', do_not_contact INTEGER NOT NULL DEFAULT 0, UNIQUE(normalized_name, category))",
    "CREATE TABLE IF NOT EXISTS leads (id TEXT PRIMARY KEY, legacy_id TEXT, category TEXT NOT NULL, legacy_kind TEXT NOT NULL DEFAULT '', legacy_contact_type TEXT NOT NULL DEFAULT '', title TEXT NOT NULL, normalized_name TEXT NOT NULL, email TEXT NOT NULL DEFAULT '', phone TEXT NOT NULL DEFAULT '', domain TEXT NOT NULL DEFAULT '', source TEXT NOT NULL DEFAULT '', status TEXT NOT NULL DEFAULT '', tags TEXT NOT NULL DEFAULT '[]', owner TEXT NOT NULL DEFAULT '', do_not_contact INTEGER NOT NULL DEFAULT 0, UNIQUE(normalized_name, category))",
    "CREATE UNIQUE INDEX IF NOT EXISTS idx_accounts_legacy ON accounts(legacy_id) WHERE legacy_id IS NOT NULL",
    "CREATE UNIQUE INDEX IF NOT EXISTS idx_contacts_legacy ON contacts(legacy_id) WHERE legacy_id IS NOT NULL",
    "CREATE UNIQUE INDEX IF NOT EXISTS idx_leads_legacy ON leads(legacy_id) WHERE legacy_id IS NOT NULL",
];

struct RowTable {
    entries: BTreeMap<u64, Row>,
    order: Vec<u64>,
    next_uid: u64,
}

impl RowTable {
    fn new() -> Self {
        Self { entries: BTreeMap::new(), order: Vec::new(), next_uid: 1 }
    }

    fn add(&mut self, row: Row) -> u64 {
        let uid = self.next_uid;
        self.next_uid += 1;
        self.entries.insert(uid, row);
        self.order.push(uid);
        uid
    }

    fn remove(&mut self, uid: u64) -> Option<Row> {
        self.order.retain(|item| *item != uid);
        self.entries.remove(&uid)
    }

    fn remove_by_id(&mut self, id: &Value) {
        let mut remove_uids = Vec::new();
        for (uid, row) in &self.entries {
            if row.get("id").map(|v| v == id).unwrap_or(false) {
                remove_uids.push(*uid);
            }
        }
        for uid in remove_uids {
            self.remove(uid);
        }
    }
}

pub struct Store {
    pub path: String,
    pub dry_run: bool,
    conn: Option<Connection>,
    rows: BTreeMap<String, RowTable>,
    by_legacy: BTreeMap<String, BTreeMap<String, u64>>,
    by_identity: BTreeMap<String, BTreeMap<String, u64>>,
    aliases: BTreeMap<String, HashSet<(String, String)>>,
}

impl Store {
    pub fn new(path: &str, dry_run: bool) -> Result<Self, String> {
        let mut rows = BTreeMap::new();
        let mut by_legacy = BTreeMap::new();
        let mut by_identity = BTreeMap::new();
        for table in TABLES {
            rows.insert(table.to_string(), RowTable::new());
            by_legacy.insert(table.to_string(), BTreeMap::new());
            by_identity.insert(table.to_string(), BTreeMap::new());
        }
        let mut store = Self {
            path: path.to_string(),
            dry_run,
            conn: None,
            rows,
            by_legacy,
            by_identity,
            aliases: BTreeMap::new(),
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
                let uid = self.add_row(&table, row.clone());
                self.index(&table, uid, &row);
                if let Some(email) = row.get("email") {
                    if crate::xrm_tools::value::py_truthy(email) {
                        let table_id = (table.clone(), str_or_empty(row.get("id")));
                        self.aliases
                            .entry(py_str(email))
                            .or_default()
                            .insert(table_id);
                    }
                }
            }
        }
        Ok(())
    }

    fn add_row(&mut self, table: &str, row: Row) -> u64 {
        match self.rows.get_mut(table) {
            Some(row_table) => row_table.add(row),
            None => 0,
        }
    }

    fn index(&mut self, table: &str, uid: u64, row: &Row) {
        let legacy = str_or_empty(row.get("legacy_id"));
        if !legacy.is_empty() {
            if let Some(map) = self.by_legacy.get_mut(table) {
                map.insert(legacy, uid);
            }
        }
        let key = format!(
            "{}|{}",
            str_or_empty(row.get("normalized_name")),
            str_or_empty(row.get("category"))
        );
        if let Some(map) = self.by_identity.get_mut(table) {
            map.insert(key, uid);
        }
    }

    fn unindex(&mut self, table: &str, uid: u64, row: &Row) {
        let legacy = str_or_empty(row.get("legacy_id"));
        if !legacy.is_empty() {
            if let Some(map) = self.by_legacy.get_mut(table) {
                if map.get(&legacy) == Some(&uid) {
                    map.remove(&legacy);
                }
            }
        }
        let key = format!(
            "{}|{}",
            str_or_empty(row.get("normalized_name")),
            str_or_empty(row.get("category"))
        );
        if let Some(map) = self.by_identity.get_mut(table) {
            if map.get(&key) == Some(&uid) {
                map.remove(&key);
            }
        }
        if let Some(email) = row.get("email") {
            if crate::xrm_tools::value::py_truthy(email) {
                let owner = (table.to_string(), str_or_empty(row.get("id")));
                if let Some(set) = self.aliases.get_mut(&py_str(email)) {
                    set.remove(&owner);
                }
            }
        }
    }

    fn row_by_uid(&self, table: &str, uid: u64) -> Option<Row> {
        self.rows.get(table).and_then(|t| t.entries.get(&uid)).cloned()
    }

    pub fn match_row(
        &self,
        table: &str,
        legacy_id: &str,
        name: &str,
        category: &str,
    ) -> (Option<(u64, Row)>, &'static str) {
        if !legacy_id.is_empty() {
            if let Some(uid) = self.by_legacy.get(table).and_then(|m| m.get(legacy_id)) {
                if let Some(row) = self.row_by_uid(table, *uid) {
                    return (Some((*uid, row)), "legacy_id");
                }
            }
        }
        let key = identity_key(name, category);
        if let Some(uid) = self.by_identity.get(table).and_then(|m| m.get(&key)) {
            if let Some(row) = self.row_by_uid(table, *uid) {
                return (Some((*uid, row)), "name_category");
            }
        }
        (None, "")
    }

    pub fn upsert(&mut self, table: &str, incoming: &Row) -> Result<(String, Row, String), String> {
        let mut row = incoming.clone();
        let name_value = row.get(name_field(table)).cloned().unwrap_or(Value::Null);
        let name_text = {
            let raw = crate::xrm_tools::value::py_str_or_empty(&name_value);
            raw
        };
        row.insert(
            "normalized_name".to_string(),
            Value::String(normalize_name(&name_text)),
        );
        let legacy_in = str_or_empty(row.get("legacy_id"));
        let category_in = str_or_empty(row.get("category"));
        let (existing_opt, matched_by) = self.match_row(table, &legacy_in, &name_text, &category_in);
        if existing_opt.is_none() {
            self.write_row(table, row.clone())?;
            return Ok(("insert".to_string(), row, String::new()));
        }
        let (existing_uid, existing) = match existing_opt {
            Some(pair) => pair,
            None => return Ok(("insert".to_string(), row, String::new())),
        };
        let mut merged = existing.clone();
        for (key, value) in &row {
            merged.insert(key.clone(), value.clone());
        }
        let existing_id = existing.get("id").cloned().unwrap_or(Value::Null);
        merged.insert("id".to_string(), existing_id);
        let existing_legacy = str_or_empty(existing.get("legacy_id"));
        if matched_by == "name_category" && !existing_legacy.is_empty() && !legacy_in.is_empty() {
            if existing_legacy != legacy_in {
                return Ok(("duplicate".to_string(), existing, matched_by.to_string()));
            }
        }
        if matched_by == "name_category" && existing_legacy.is_empty() {
            merged.insert(
                "legacy_id".to_string(),
                row.get("legacy_id").cloned().unwrap_or(Value::Null),
            );
        }
        if same_row(table, &merged, &existing) {
            return Ok(("skip".to_string(), existing, matched_by.to_string()));
        }
        self.unindex(table, existing_uid, &existing);
        self.write_row(table, merged.clone())?;
        Ok(("update".to_string(), merged, matched_by.to_string()))
    }

    fn write_row(&mut self, table: &str, row: Row) -> Result<(), String> {
        let columns = match columns_for(table) {
            Some(columns) => columns,
            None => return Err(format!("unknown table: {table}")),
        };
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
        let id = row.get("id").cloned().unwrap_or(Value::Null);
        let uid = if let Some(row_table) = self.rows.get_mut(table) {
            row_table.remove_by_id(&id);
            Some(row_table.add(row.clone()))
        } else {
            None
        };
        if let Some(uid) = uid {
            self.index(table, uid, &row);
        }
        Ok(())
    }

    pub fn add_alias(&mut self, email_value: Option<&Value>, table: &str, entity_id: &str) -> Option<Value> {
        let raw = match email_value {
            Some(value) => crate::xrm_tools::value::py_str_or_empty(value),
            None => String::new(),
        };
        let email = py_casefold(raw.trim());
        if email.is_empty() {
            return None;
        }
        let owners = self.aliases.entry(email.clone()).or_default();
        let owner = (table.to_string(), entity_id.to_string());
        let collision = !owners.is_empty() && !owners.contains(&owner);
        owners.insert(owner);
        if collision {
            Some(obj(vec![
                ("code", Value::String("email_alias_collision".to_string())),
                ("email", Value::String(email)),
                ("entity", Value::String(format!("{table}:{entity_id}"))),
                (
                    "note",
                    Value::String(
                        "e-mail is an alias only; entities were not merged or skipped".to_string(),
                    ),
                ),
            ]))
        } else {
            None
        }
    }

    pub fn counts(&self) -> BTreeMap<String, i64> {
        let mut out = BTreeMap::new();
        for table in TABLES {
            let count = self.rows.get(table).map(|t| t.entries.len() as i64).unwrap_or(0);
            out.insert(table.to_string(), count);
        }
        out
    }

    pub fn close(&mut self) {
        if let Some(conn) = self.conn.take() {
            conn.close();
        }
    }
}

fn same_row(table: &str, left: &Row, right: &Row) -> bool {
    let columns = match columns_for(table) {
        Some(columns) => columns,
        None => return true,
    };
    columns.iter().all(|column| {
        let left_str = left.get(*column).map(py_str).unwrap_or_default();
        let right_str = right.get(*column).map(py_str).unwrap_or_default();
        left_str == right_str
    })
}

// ---------------------------------------------------------------------------
// CSV / JSONL source helpers
// ---------------------------------------------------------------------------

pub fn parse_csv(text: &str) -> Vec<BTreeMap<String, Value>> {
    let mut records: Vec<Vec<String>> = Vec::new();
    let mut record: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut field_started = false;
    let mut chars = text.chars().peekable();
    let mut any_field = false;
    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(ch);
            }
            continue;
        }
        match ch {
            '"' if !field_started => {
                in_quotes = true;
                field_started = true;
                any_field = true;
            }
            ',' => {
                record.push(std::mem::take(&mut field));
                field_started = false;
                any_field = true;
            }
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                record.push(std::mem::take(&mut field));
                if any_field || !record.iter().all(|item| item.is_empty()) {
                    records.push(std::mem::take(&mut record));
                } else {
                    record.clear();
                }
                field_started = false;
                any_field = false;
            }
            '\n' => {
                record.push(std::mem::take(&mut field));
                if any_field || !record.iter().all(|item| item.is_empty()) {
                    records.push(std::mem::take(&mut record));
                } else {
                    record.clear();
                }
                field_started = false;
                any_field = false;
            }
            other => {
                field.push(other);
                field_started = true;
                any_field = true;
            }
        }
    }
    if field_started || any_field || !field.is_empty() || !record.is_empty() {
        record.push(field);
        if !(record.len() == 1 && record[0].is_empty() && records.is_empty()) {
            records.push(record);
        }
    }
    if records.is_empty() {
        return Vec::new();
    }
    let header = records.remove(0);
    let mut out = Vec::new();
    for row in records {
        let mut map = BTreeMap::new();
        for (index, name) in header.iter().enumerate() {
            let value = match row.get(index) {
                Some(item) => Value::String(item.clone()),
                None => Value::Null,
            };
            map.insert(name.clone(), value);
        }
        out.push(map);
    }
    out
}

pub fn parse_jsonl(text: &str, path: &str) -> Result<Vec<BTreeMap<String, Value>>, String> {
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

pub fn ensure_used_unused() {
    let _ = dedup_preserve(Vec::new());
    let _ = text_or_empty(None);
    let _ = Number::from(0);
}
