//! Offline, deterministic legacy-XRM people/jobs importer (import_people.py).

use crate::xrm_tools::categories::normalize_name;
use crate::xrm_tools::sqlite::Connection;
use crate::xrm_tools::value::{
    json_dumps, json_dumps_indent, obj, path_suffix, pick, py_casefold, py_str, py_str_or_empty,
    row_to_value, str_or_empty, value_to_row, Row, Value,
};
use serde_json::Number;
use std::collections::BTreeMap;
use std::path::Path;

const PEOPLE_COLUMNS: [&str; 12] = [
    "legacy_id", "full_name", "display_name", "mobile", "email", "status",
    "location", "employer", "role", "seniority", "linkedin", "source",
];
const PRIVATE_COLUMNS: [&str; 9] = [
    "person_legacy_id", "cpf", "bank", "agency", "account", "account_type",
    "pix", "birth_date", "address",
];
const PRIVATE_FIELDS: [&str; 8] = [
    "cpf", "bank", "agency", "account", "account_type", "pix", "birth_date", "address",
];
const JOB_COLUMNS: [&str; 7] = [
    "legacy_id", "title", "description", "skills", "wage", "company", "status",
];
const TABLES: [&str; 3] = ["people", "people_private", "jobs"];
const DERIVED_PERSON: &str = "derived:person:";
const DERIVED_JOB: &str = "derived:job:";

fn columns_for(table: &str) -> &'static [&'static str] {
    match table {
        "people" => &PEOPLE_COLUMNS,
        "people_private" => &PRIVATE_COLUMNS,
        _ => &JOB_COLUMNS,
    }
}

fn primary_key(table: &str) -> &'static str {
    if table == "people_private" { "person_legacy_id" } else { "legacy_id" }
}

fn create_statement(table: &str, columns: &[&str], primary: &str, suffix: &str) -> String {
    let fields: Vec<String> = columns
        .iter()
        .map(|column| {
            if *column == primary {
                format!("{column} TEXT PRIMARY KEY{suffix}")
            } else {
                format!("{column} TEXT NOT NULL DEFAULT ''")
            }
        })
        .collect();
    format!("CREATE TABLE IF NOT EXISTS {table} ({})", fields.join(", "))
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

fn parse_skills(value: Option<&Value>) -> Vec<String> {
    let value = match value {
        None | Some(Value::Null) => return Vec::new(),
        Some(value) => value,
    };
    let items: Vec<String> = match value {
        Value::Array(items) => items.iter().map(py_str).collect(),
        _ => {
            let text = py_str(value);
            let trimmed = text.trim();
            if trimmed.is_empty() {
                return Vec::new();
            }
            let parsed: Option<Vec<Value>> = if trimmed.starts_with('[') {
                match serde_json::from_str::<Value>(trimmed) {
                    Ok(Value::Array(items)) => Some(items),
                    _ => None,
                }
            } else {
                None
            };
            match parsed {
                Some(items) => items.iter().map(py_str).collect(),
                None => trimmed.replace(';', ",").split(',').map(|part| part.to_string()).collect(),
            }
        }
    };
    let mut out: Vec<String> = Vec::new();
    for item in items {
        let clean = item.trim().to_string();
        if !clean.is_empty() && !out.contains(&clean) {
            out.push(clean);
        }
    }
    out
}

fn fallback_key(full_name: &str, employer: &str) -> (String, String) {
    (normalize_name(full_name), normalize_name(employer))
}

fn derived_person_id(full_name: &str, employer: &str) -> String {
    let (name, org) = fallback_key(full_name, employer);
    format!("{DERIVED_PERSON}{name}|{org}")
}

fn derived_job_id(title: &str, company: &str) -> String {
    format!("{DERIVED_JOB}{}|{}", normalize_name(title), normalize_name(company))
}

pub fn adapt_person(row: &Row) -> Row {
    let mut full_name = pick_text(row, &["full_name", "name", "person_name"]);
    let display_name = pick_text_default(row, &["display_name", "displayName"], &full_name);
    if full_name.is_empty() {
        full_name = display_name.clone();
    }
    let mut legacy_id = pick_text(row, &["legacy_id", "source_id", "uuid", "id"]);
    let email = py_casefold(&pick_text(row, &["email", "e-mail", "primary_email"]));
    let employer = pick_text(row, &["employer", "company", "org_name", "organization"]);
    if legacy_id.is_empty() {
        legacy_id = derived_person_id(&full_name, &employer);
    }
    let mut out = Row::new();
    out.insert("legacy_id".to_string(), Value::String(legacy_id));
    out.insert("full_name".to_string(), Value::String(full_name));
    out.insert("display_name".to_string(), Value::String(display_name));
    out.insert("mobile".to_string(), Value::String(pick_text(row, &["mobile", "phone", "telephone", "cellphone"])));
    out.insert("email".to_string(), Value::String(email));
    out.insert("status".to_string(), Value::String(pick_text_default(row, &["status", "state"], "active")));
    out.insert("location".to_string(), Value::String(pick_text(row, &["location", "city", "office"])));
    out.insert("employer".to_string(), Value::String(employer));
    out.insert("role".to_string(), Value::String(pick_text(row, &["role", "job_title", "position"])));
    out.insert("seniority".to_string(), Value::String(pick_text(row, &["seniority", "level"])));
    out.insert("linkedin".to_string(), Value::String(pick_text(row, &["linkedin", "linkedin_url"])));
    out.insert("source".to_string(), Value::String(pick_text_default(row, &["source", "source_system"], "legacy-xrm")));
    out
}

pub fn adapt_private(row: &Row) -> Row {
    let fields = [
        ("cpf", vec!["cpf", "tax_id"]),
        ("bank", vec!["bank", "bank_name"]),
        ("agency", vec!["agency", "branch"]),
        ("account", vec!["account", "account_number"]),
        ("account_type", vec!["account_type", "accountType"]),
        ("pix", vec!["pix", "pix_key"]),
        ("birth_date", vec!["birth_date", "birthdate", "dob"]),
        ("address", vec!["address", "full_address"]),
    ];
    let mut out = Row::new();
    for (name, aliases) in fields {
        let value = pick_text(row, &aliases);
        if !value.is_empty() {
            out.insert(name.to_string(), Value::String(value));
        }
    }
    out
}

pub fn adapt_job(row: &Row, default_company: &str) -> Row {
    let mut legacy_id = pick_text(row, &["legacy_id", "job_id", "id"]);
    let title = pick_text(row, &["title", "name", "role"]);
    let company = pick_text_default(row, &["company", "employer", "org_name"], default_company);
    if legacy_id.is_empty() {
        legacy_id = derived_job_id(&title, &company);
    }
    let skills = parse_skills(Some(&pick(row, &["skills", "tags"], Value::String(String::new()))));
    let mut out = Row::new();
    out.insert("legacy_id".to_string(), Value::String(legacy_id));
    out.insert("title".to_string(), Value::String(title));
    out.insert("description".to_string(), Value::String(pick_text(row, &["description", "summary"])));
    out.insert(
        "skills".to_string(),
        Value::String(json_dumps(
            &Value::Array(skills.into_iter().map(Value::String).collect()),
            None, false, true, false,
        )),
    );
    out.insert("wage".to_string(), Value::String(pick_text(row, &["wage", "salary", "compensation"])));
    out.insert("company".to_string(), Value::String(company));
    out.insert("status".to_string(), Value::String(pick_text_default(row, &["status", "state"], "open")));
    out
}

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

    fn remove(&mut self, uid: u64) {
        self.order.retain(|item| *item != uid);
        self.entries.remove(&uid);
    }
}

struct PeopleStore {
    dry_run: bool,
    conn: Option<Connection>,
    rows: BTreeMap<String, RowTable>,
    people_by_key: BTreeMap<String, u64>,
    people_by_fallback: BTreeMap<(String, String), u64>,
    private_by_key: BTreeMap<String, u64>,
    jobs_by_key: BTreeMap<String, u64>,
}

impl PeopleStore {
    fn new(path: &str, dry_run: bool) -> Result<Self, String> {
        let mut rows = BTreeMap::new();
        for table in TABLES {
            rows.insert(table.to_string(), RowTable::new());
        }
        let mut store = Self {
            dry_run,
            conn: None,
            rows,
            people_by_key: BTreeMap::new(),
            people_by_fallback: BTreeMap::new(),
            private_by_key: BTreeMap::new(),
            jobs_by_key: BTreeMap::new(),
        };
        let path_ref = Path::new(path);
        if !path_ref.exists() && dry_run {
            return Ok(store);
        }
        if !path_ref.exists() {
            if let Some(parent) = path_ref.parent() {
                if !parent.as_os_str().is_empty() {
                    std::fs::create_dir_all(parent).map_err(|e| format!("{e}"))?;
                }
            }
        }
        if dry_run {
            store.conn = Some(Connection::open(path, true)?);
        } else {
            let conn = Connection::open(path, false)?;
            let statements = [
                create_statement("people", &PEOPLE_COLUMNS, "legacy_id", ""),
                create_statement("people_private", &PRIVATE_COLUMNS, "person_legacy_id", " REFERENCES people(legacy_id)"),
                create_statement("jobs", &JOB_COLUMNS, "legacy_id", ""),
            ];
            for statement in statements {
                conn.exec(&statement)?;
            }
            store.conn = Some(conn);
        }
        store.load()?;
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
        for (table, records) in loaded {
            for record in records {
                let mut row = Row::new();
                for column in columns_for(&table) {
                    row.insert(
                        column.to_string(),
                        record.get(*column).cloned().unwrap_or(Value::String(String::new())),
                    );
                }
                let uid = match self.rows.get_mut(&table) {
                    Some(row_table) => row_table.add(row.clone()),
                    None => continue,
                };
                if table == "people" {
                    self.index_person(uid, &row);
                } else if table == "people_private" {
                    self.private_by_key.insert(str_or_empty(row.get("person_legacy_id")), uid);
                } else {
                    self.jobs_by_key.insert(str_or_empty(row.get("legacy_id")), uid);
                }
            }
        }
        Ok(())
    }

    fn index_person(&mut self, uid: u64, row: &Row) {
        self.people_by_key.insert(str_or_empty(row.get("legacy_id")), uid);
        let key = fallback_key(
            &str_or_empty(row.get("full_name")),
            &str_or_empty(row.get("employer")),
        );
        self.people_by_fallback.insert(key, uid);
    }

    fn unindex_person(&mut self, uid: u64, row: &Row) {
        let legacy = str_or_empty(row.get("legacy_id"));
        if self.people_by_key.get(&legacy) == Some(&uid) {
            self.people_by_key.remove(&legacy);
        }
        let key = fallback_key(
            &str_or_empty(row.get("full_name")),
            &str_or_empty(row.get("employer")),
        );
        if self.people_by_fallback.get(&key) == Some(&uid) {
            self.people_by_fallback.remove(&key);
        }
    }

    fn row_by_uid(&self, table: &str, uid: u64) -> Option<Row> {
        self.rows.get(table).and_then(|t| t.entries.get(&uid)).cloned()
    }

    fn write(&mut self, table: &str, row: Row, drop_key: Option<String>) -> Result<u64, String> {
        let columns = columns_for(table);
        let key_column = primary_key(table);
        let row_key = str_or_empty(row.get(key_column));
        if !self.dry_run {
            if let Some(conn) = &self.conn {
                if let Some(drop) = &drop_key {
                    if *drop != row_key {
                        let sql = format!("DELETE FROM {table} WHERE {key_column} = ?");
                        conn.execute(&sql, &[Value::String(drop.clone())])?;
                    }
                }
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
        let mut remove_uids = Vec::new();
        if let Some(row_table) = self.rows.get(table) {
            for (uid, item) in &row_table.entries {
                let item_key = str_or_empty(item.get(key_column));
                let matches_row = item_key == row_key;
                let matches_drop = drop_key.as_ref().map(|d| item_key == *d).unwrap_or(false);
                if matches_row || matches_drop {
                    remove_uids.push(*uid);
                }
            }
        }
        if let Some(row_table) = self.rows.get_mut(table) {
            for uid in remove_uids {
                row_table.remove(uid);
            }
            return Ok(row_table.add(row));
        }
        Ok(0)
    }

    fn upsert_person(&mut self, incoming: Row) -> Result<(String, Row), String> {
        let row = incoming;
        let legacy = str_or_empty(row.get("legacy_id"));
        let mut existing_uid = self.people_by_key.get(&legacy).copied();
        let mut matched_by = "legacy_id";
        if existing_uid.is_none() {
            let key = fallback_key(
                &str_or_empty(row.get("full_name")),
                &str_or_empty(row.get("employer")),
            );
            existing_uid = self.people_by_fallback.get(&key).copied();
            matched_by = "name_employer";
        }
        let existing_uid = match existing_uid {
            Some(uid) => uid,
            None => {
                let uid = self.write("people", row.clone(), None)?;
                self.index_person(uid, &row);
                return Ok(("insert".to_string(), row));
            }
        };
        let existing = match self.row_by_uid("people", existing_uid) {
            Some(existing) => existing,
            None => {
                let uid = self.write("people", row.clone(), None)?;
                self.index_person(uid, &row);
                return Ok(("insert".to_string(), row));
            }
        };
        let mut merged = existing.clone();
        for (name, value) in &row {
            merged.insert(name.clone(), value.clone());
        }
        let existing_legacy = str_or_empty(existing.get("legacy_id"));
        merged.insert("legacy_id".to_string(), Value::String(existing_legacy.clone()));
        if matched_by == "name_employer" {
            let incoming_real = !legacy.starts_with(DERIVED_PERSON);
            let existing_is_derived = existing_legacy.starts_with(DERIVED_PERSON);
            if incoming_real && existing_is_derived {
                merged.insert("legacy_id".to_string(), Value::String(legacy.clone()));
            } else if incoming_real && existing_legacy != legacy {
                return Ok(("duplicate".to_string(), existing));
            }
        }
        let same = PEOPLE_COLUMNS.iter().all(|column| {
            let left = merged.get(*column).map(py_str).unwrap_or_default();
            let right = existing.get(*column).map(py_str).unwrap_or_default();
            left == right
        });
        if same {
            return Ok(("skip".to_string(), existing));
        }
        self.unindex_person(existing_uid, &existing);
        let new_uid = self.write("people", merged.clone(), Some(existing_legacy))?;
        self.index_person(new_uid, &merged);
        Ok(("update".to_string(), merged))
    }

    fn upsert_private(&mut self, person_legacy_id: &str, values: &Row) -> Result<(String, Row), String> {
        let mut row = Row::new();
        row.insert("person_legacy_id".to_string(), Value::String(person_legacy_id.to_string()));
        for field in PRIVATE_FIELDS {
            row.insert(
                field.to_string(),
                values.get(field).cloned().unwrap_or(Value::String(String::new())),
            );
        }
        let existing_uid = self.private_by_key.get(person_legacy_id).copied();
        if let Some(uid) = existing_uid {
            if let Some(existing) = self.row_by_uid("people_private", uid) {
                let same = PRIVATE_COLUMNS.iter().all(|column| {
                    let left = row.get(*column).map(py_str).unwrap_or_default();
                    let right = existing.get(*column).map(py_str).unwrap_or_default();
                    left == right
                });
                if same {
                    return Ok(("skip".to_string(), existing));
                }
            }
        }
        let uid = self.write("people_private", row.clone(), None)?;
        self.private_by_key.insert(person_legacy_id.to_string(), uid);
        Ok((
            if existing_uid.is_some() { "update".to_string() } else { "insert".to_string() },
            row,
        ))
    }

    fn upsert_job(&mut self, incoming: Row) -> Result<(String, Row), String> {
        let row = incoming;
        let legacy = str_or_empty(row.get("legacy_id"));
        let existing_uid = self.jobs_by_key.get(&legacy).copied();
        if let Some(uid) = existing_uid {
            if let Some(existing) = self.row_by_uid("jobs", uid) {
                let same = JOB_COLUMNS.iter().all(|column| {
                    let left = row.get(*column).map(py_str).unwrap_or_default();
                    let right = existing.get(*column).map(py_str).unwrap_or_default();
                    left == right
                });
                if same {
                    return Ok(("skip".to_string(), existing));
                }
            }
        }
        let uid = self.write("jobs", row.clone(), None)?;
        self.jobs_by_key.insert(legacy, uid);
        Ok((
            if existing_uid.is_some() { "update".to_string() } else { "insert".to_string() },
            row,
        ))
    }

    fn counts(&self) -> BTreeMap<String, i64> {
        let mut out = BTreeMap::new();
        for table in TABLES {
            let count = self.rows.get(table).map(|t| t.entries.len() as i64).unwrap_or(0);
            out.insert(table.to_string(), count);
        }
        out
    }

    fn close(mut self) {
        if let Some(conn) = self.conn.take() {
            conn.close();
        }
    }
}

pub fn load_source(source: &str) -> Result<Vec<Row>, String> {
    let path = Path::new(source);
    if !path.exists() {
        return Err(format!("source fixture not found: {source}"));
    }
    let suffix = path_suffix(source).to_lowercase();
    if matches!(suffix.as_str(), ".jsonl" | ".ndjson") {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{e}"))?;
        let mut rows = Vec::new();
        for line in text.lines() {
            if line.trim().is_empty() {
                continue;
            }
            let parsed: Value = serde_json::from_str(line).map_err(|e| format!("{e}"))?;
            if !parsed.is_object() {
                return Err(format!("{source}: every JSONL line must be an object"));
            }
            rows.push(value_to_row(&parsed));
        }
        return Ok(rows);
    }
    if suffix == ".json" {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{e}"))?;
        let parsed: Value = serde_json::from_str(&text).map_err(|e| format!("{e}"))?;
        match parsed {
            Value::Array(items) if items.iter().all(|item| item.is_object()) => {
                Ok(items.iter().map(value_to_row).collect())
            }
            _ => Err(format!("{source}: JSON source must be a list of objects")),
        }
    } else {
        Err(format!("unsupported fixture extension: {}", path_suffix(source)))
    }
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

pub fn run(rows: &[Row], source_meta: &Row, target: &str, dry_run: bool) -> Result<Value, String> {
    let mut store = PeopleStore::new(target, dry_run)?;
    let mut counts = empty_counts();
    let mut warnings: Vec<Value> = Vec::new();
    for raw in rows {
        let person = adapt_person(raw);
        let person_id = str_or_empty(person.get("legacy_id"));
        if str_or_empty(person.get("full_name")).is_empty() {
            warnings.push(obj(vec![
                ("code", Value::String("person_missing_name".to_string())),
                ("note", Value::String("row skipped".to_string())),
            ]));
            continue;
        }
        let (status, stored) = store.upsert_person(person.clone())?;
        inc(&mut counts, "people", &status);
        if status == "duplicate" {
            warnings.push(obj(vec![
                ("code", Value::String("identity_conflict".to_string())),
                ("table", Value::String("people".to_string())),
                ("legacy_id", Value::String(person_id.clone())),
                ("existing_legacy_id", stored.get("legacy_id").cloned().unwrap_or(Value::Null)),
                (
                    "note",
                    Value::String("name+employer matched a row with a different legacy_id; skipped".to_string()),
                ),
            ]));
        }
        let private = adapt_private(raw);
        if !private.is_empty() && status != "duplicate" {
            let (private_status, _stored) =
                store.upsert_private(&str_or_empty(stored.get("legacy_id")), &private)?;
            inc(&mut counts, "people_private", &private_status);
        }
        let jobs = match raw.get("jobs") {
            Some(Value::Array(items)) => items.clone(),
            Some(_) => {
                warnings.push(obj(vec![
                    ("code", Value::String("invalid_jobs".to_string())),
                    ("legacy_id", Value::String(person_id.clone())),
                ]));
                Vec::new()
            }
            None => Vec::new(),
        };
        for job_raw in jobs {
            if !job_raw.is_object() {
                warnings.push(obj(vec![
                    ("code", Value::String("invalid_job".to_string())),
                    ("legacy_id", Value::String(person_id.clone())),
                ]));
                continue;
            }
            let job = adapt_job(&value_to_row(&job_raw), &str_or_empty(person.get("employer")));
            let job_id = str_or_empty(job.get("legacy_id"));
            if str_or_empty(job.get("title")).is_empty() {
                inc(&mut counts, "jobs", "skip");
                warnings.push(obj(vec![
                    ("code", Value::String("job_missing_title".to_string())),
                    ("legacy_id", Value::String(job_id)),
                ]));
                continue;
            }
            let (job_status, _stored) = store.upsert_job(job)?;
            inc(&mut counts, "jobs", &job_status);
        }
    }
    let mut totals = BTreeMap::new();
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
        (
            "private",
            obj(vec![
                (
                    "fields",
                    Value::Array(PRIVATE_FIELDS.iter().map(|field| Value::String(field.to_string())).collect()),
                ),
                (
                    "acl",
                    Value::String("target concern: self/manager/hr/admin; not enforced by this SQLite fixture".to_string()),
                ),
            ]),
        ),
        ("warnings", Value::Array(warnings)),
    ]))
}

pub fn main_cli(argv: &[String]) -> i32 {
    let mut source: Option<String> = None;
    let mut target = std::env::var("XRM_PEOPLE_DB").unwrap_or_else(|_| "xrm_people.db".to_string());
    let mut apply = false;
    let mut dry_run_flag = false;
    let mut json = false;
    let mut index = 0;
    while index < argv.len() {
        let arg = &argv[index];
        let (flag, inline) = match arg.split_once('=') {
            Some((name, value)) if name.starts_with("--") => (name.to_string(), Some(value.to_string())),
            _ => (arg.clone(), None),
        };
        let mut take_value = |index: &mut usize| -> Result<String, String> {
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
                println!("usage: import_people --source FILE [--target FILE] [--dry-run | --apply] [--json]");
                std::process::exit(0);
            }
            other => Err(format!("unrecognized arguments: {other}")),
        };
        if let Err(message) = parsed {
            eprintln!("import_people: error: {message}");
            return 2;
        }
        index += 1;
    }
    if dry_run_flag && apply {
        eprintln!("import_people: error: argument --apply: not allowed with argument --dry-run");
        return 2;
    }
    let source = match source {
        Some(source) => source,
        None => {
            eprintln!("import_people: error: the following arguments are required: --source");
            return 2;
        }
    };
    let result = (|| -> Result<Value, String> {
        let rows = load_source(&source)?;
        let suffix = path_suffix(&source);
        let stripped = suffix.trim_start_matches('.').to_lowercase();
        let kind = if stripped.is_empty() { "jsonl".to_string() } else { stripped };
        let mut meta = Row::new();
        meta.insert("type".to_string(), Value::String(kind));
        meta.insert("path".to_string(), Value::String(source.clone()));
        meta.insert("rows".to_string(), Value::Number(Number::from(rows.len() as i64)));
        run(&rows, &meta, &target, !apply)
    })();
    let report = match result {
        Ok(report) => report,
        Err(message) => {
            eprintln!("xrm-people-import: {message}");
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
    println!("xrm-people-import {mode}: {source_rows} source rows from {source_type}");
    for table in TABLES {
        let row = report.get("counts").and_then(|v| v.get(table)).cloned().unwrap_or(Value::Null);
        let get = |key: &str| row.get(key).map(py_str).unwrap_or_else(|| "0".to_string());
        let total = report.get("entities").and_then(|v| v.get(table)).map(py_str).unwrap_or_default();
        println!(
            "  {table:<13} insert={:>3} update={:>3} skip={:>3} duplicate={:>3} total={total}",
            get("insert"), get("update"), get("skip"), get("duplicate")
        );
    }
    let totals = report.get("totals").cloned().unwrap_or(Value::Null);
    let get = |key: &str| totals.get(key).map(py_str).unwrap_or_else(|| "0".to_string());
    println!(
        "  totals        insert={:>3} update={:>3} skip={:>3} duplicate={:>3}",
        get("insert"), get("update"), get("skip"), get("duplicate")
    );
    println!("  private       stored fields: {} (values never printed)", PRIVATE_FIELDS.join(", "));
    let warning_count = report.get("warnings").and_then(|v| v.as_array()).map(|items| items.len()).unwrap_or(0);
    if warning_count > 0 {
        println!("  warnings      {warning_count}");
    }
    if dry_run {
        println!("  target not written (use --apply to persist)");
    }
    0
}
