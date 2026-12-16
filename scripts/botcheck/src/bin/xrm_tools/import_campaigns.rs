//! Offline, deterministic legacy-XRM campaign importer (import_campaigns.py).

use crate::xrm_tools::sqlite::Connection;
use crate::xrm_tools::value::{
    json_dumps_indent, obj, parse_int_strict, path_suffix, pick, py_casefold, py_repr_str, py_str,
    py_str_or_empty, py_truthy, row_to_value, slug, str_or_empty, text_or_empty, value_as_int_text,
    value_to_row, Row, Value,
};
use serde_json::Number;
use std::collections::{BTreeMap, HashSet};
use std::path::Path;

const TABLE_ORDER: [&str; 5] = [
    "campaigns",
    "campaign_templates",
    "campaign_targets",
    "campaign_messages",
    "campaign_suppressions",
];

fn columns_for(table: &str) -> &'static [&'static str] {
    match table {
        "campaigns" => &["legacy_id", "name", "slug", "status", "daily_cap", "template_set"],
        "campaign_templates" => &["campaign_legacy_id", "touch_no", "language", "subject", "body"],
        "campaign_targets" => &["campaign_legacy_id", "contact_legacy_id", "status", "touch_no", "last_sent_at", "next_due_at"],
        "campaign_messages" => &["legacy_id", "message_id", "campaign_legacy_id", "contact_legacy_id", "touch_no", "subject", "body", "status", "sent_at"],
        _ => &["email", "reason", "source"],
    }
}

const SCHEMA: [&str; 5] = [
    "CREATE TABLE IF NOT EXISTS campaigns (legacy_id TEXT PRIMARY KEY, name TEXT NOT NULL, slug TEXT NOT NULL DEFAULT '', status TEXT NOT NULL DEFAULT 'draft', daily_cap INTEGER NOT NULL DEFAULT 0, template_set TEXT NOT NULL DEFAULT '')",
    "CREATE TABLE IF NOT EXISTS campaign_templates (campaign_legacy_id TEXT NOT NULL, touch_no INTEGER NOT NULL, language TEXT NOT NULL, subject TEXT NOT NULL DEFAULT '', body TEXT NOT NULL DEFAULT '', PRIMARY KEY (campaign_legacy_id, touch_no, language))",
    "CREATE TABLE IF NOT EXISTS campaign_targets (campaign_legacy_id TEXT NOT NULL, contact_legacy_id TEXT NOT NULL, status TEXT NOT NULL DEFAULT 'pending', touch_no INTEGER NOT NULL DEFAULT 0, last_sent_at TEXT NOT NULL DEFAULT '', next_due_at TEXT NOT NULL DEFAULT '', PRIMARY KEY (campaign_legacy_id, contact_legacy_id))",
    "CREATE TABLE IF NOT EXISTS campaign_messages (legacy_id TEXT PRIMARY KEY, message_id TEXT NOT NULL DEFAULT '', campaign_legacy_id TEXT NOT NULL, contact_legacy_id TEXT NOT NULL, touch_no INTEGER NOT NULL DEFAULT 0, subject TEXT NOT NULL DEFAULT '', body TEXT NOT NULL DEFAULT '', status TEXT NOT NULL DEFAULT 'draft', sent_at TEXT NOT NULL DEFAULT '')",
    "CREATE TABLE IF NOT EXISTS campaign_suppressions (email TEXT PRIMARY KEY, reason TEXT NOT NULL DEFAULT '', source TEXT NOT NULL DEFAULT '')",
];

fn allowed_campaign_statuses() -> HashSet<&'static str> {
    ["draft", "approved", "scheduled", "sending", "sent", "paused", "cancelled"].into_iter().collect()
}
fn allowed_target_statuses() -> HashSet<&'static str> {
    ["pending", "queued", "sent", "bounced", "failed", "unsubscribed", "skipped", "cancelled"].into_iter().collect()
}
fn allowed_message_statuses() -> HashSet<&'static str> {
    ["draft", "queued", "sent", "failed", "bounced"].into_iter().collect()
}
fn excluded_target_statuses() -> HashSet<&'static str> {
    ["sent", "bounced", "failed", "unsubscribed", "skipped", "cancelled"].into_iter().collect()
}

fn text_value(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(other) => py_str(other).trim().to_string(),
    }
}

fn pick_text(row: &Row, names: &[&str]) -> String {
    text_value(Some(&pick(row, names, Value::String(String::new()))))
}

fn pick_text_default(row: &Row, names: &[&str], default: &str) -> String {
    text_value(Some(&pick(row, names, Value::String(default.to_string()))))
}

fn as_int_value(value: &Value) -> i64 {
    parse_int_strict(&py_str(value)).unwrap_or(0)
}

fn as_bool_value(value: &Value) -> bool {
    if let Value::Bool(flag) = value {
        return *flag;
    }
    let text = py_casefold(str_or_empty(Some(value)).trim());
    matches!(text.as_str(), "1" | "true" | "yes" | "y" | "dnc")
}

fn slugify(value: &str) -> String {
    slug(&py_casefold(value))
}

fn normalize_language(value: &str) -> String {
    let base = slugify(value).replace('_', "-");
    if base.is_empty() { "en".to_string() } else { base }
}

fn normalize_email(value: &Value) -> String {
    py_casefold(text_value(Some(value)).trim().as_str())
}

fn normalize_status(value: &str, allowed: &HashSet<&str>, fallback: &str) -> String {
    let status = slugify(value).replace('-', "_");
    if allowed.contains(status.as_str()) { status } else { fallback.to_string() }
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
enum KPart {
    Str(String),
    Int(i64),
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
enum Key {
    Str(String),
    Tuple(Vec<KPart>),
}

impl Key {
    fn usable(&self) -> bool {
        match self {
            Key::Str(value) => !value.is_empty(),
            Key::Tuple(parts) => parts.iter().all(|part| match part {
                KPart::Str(value) => !value.is_empty(),
                KPart::Int(value) => *value != 0,
            }),
        }
    }

    fn repr(&self) -> String {
        match self {
            Key::Str(value) => py_repr_str(value),
            Key::Tuple(parts) => {
                let rendered: Vec<String> = parts
                    .iter()
                    .map(|part| match part {
                        KPart::Str(value) => py_repr_str(value),
                        KPart::Int(value) => value.to_string(),
                    })
                    .collect();
                format!("({})", rendered.join(", "))
            }
        }
    }
}

fn key_for(table: &str, row: &Row) -> Key {
    match table {
        "campaigns" => Key::Str(str_or_empty(row.get("legacy_id"))),
        "campaign_templates" => Key::Tuple(vec![
            KPart::Str(str_or_empty(row.get("campaign_legacy_id"))),
            KPart::Int(row.get("touch_no").and_then(value_as_int_text).unwrap_or(0)),
            KPart::Str(str_or_empty(row.get("language"))),
        ]),
        "campaign_targets" => Key::Tuple(vec![
            KPart::Str(str_or_empty(row.get("campaign_legacy_id"))),
            KPart::Str(str_or_empty(row.get("contact_legacy_id"))),
        ]),
        "campaign_messages" => {
            let legacy = str_or_empty(row.get("legacy_id"));
            if !legacy.is_empty() {
                Key::Str(legacy)
            } else {
                Key::Str(str_or_empty(row.get("message_id")))
            }
        }
        _ => Key::Str(
            row.get("email")
                .map(normalize_email)
                .unwrap_or_default(),
        ),
    }
}

pub fn adapt_campaign(raw: &Row) -> (Option<Row>, Vec<String>) {
    let legacy_id = pick_text(raw, &["legacy_id", "source_id", "uuid", "id"]);
    let name = pick_text(raw, &["name", "campaign_name", "title"]);
    if legacy_id.is_empty() || name.is_empty() {
        return (
            None,
            vec!["campaign without legacy_id/name skipped".to_string()],
        );
    }
    let mut row = Row::new();
    row.insert("legacy_id".to_string(), Value::String(legacy_id));
    row.insert("name".to_string(), Value::String(name.clone()));
    let slug_value = pick_text(raw, &["slug"]);
    row.insert(
        "slug".to_string(),
        Value::String(if slug_value.is_empty() { slugify(&name) } else { slug_value }),
    );
    let status_input = pick_text(raw, &["status", "state"]);
    row.insert(
        "status".to_string(),
        Value::String(normalize_status(&status_input, &allowed_campaign_statuses(), "draft")),
    );
    let cap = as_int_value(&pick(raw, &["daily_cap", "cap", "daily_limit"], Value::String(String::new())));
    row.insert("daily_cap".to_string(), Value::Number(Number::from(cap.max(0))));
    row.insert(
        "template_set".to_string(),
        Value::String(pick_text(raw, &["template_set", "template_group", "templateset"])),
    );
    (Some(row), Vec::new())
}

pub fn adapt_template(raw: &Row, campaign_legacy_id: &str) -> Row {
    let mut row = Row::new();
    row.insert(
        "campaign_legacy_id".to_string(),
        Value::String(pick_text_default(raw, &["campaign_legacy_id"], campaign_legacy_id)),
    );
    let touch = as_int_value(&pick(raw, &["touch_no", "touch", "sequence"], Value::String(String::new())));
    row.insert("touch_no".to_string(), Value::Number(Number::from(touch.max(0))));
    row.insert(
        "language".to_string(),
        Value::String(normalize_language(&pick_text(raw, &["language", "lang", "locale"]))),
    );
    row.insert("subject".to_string(), Value::String(pick_text(raw, &["subject", "title"])));
    row.insert("body".to_string(), Value::String(pick_text(raw, &["body", "content", "text"])));
    row
}

pub fn adapt_target(raw: &Row, campaign_legacy_id: &str) -> Row {
    let mut row = Row::new();
    row.insert(
        "campaign_legacy_id".to_string(),
        Value::String(pick_text_default(raw, &["campaign_legacy_id"], campaign_legacy_id)),
    );
    row.insert(
        "contact_legacy_id".to_string(),
        Value::String(pick_text(raw, &["contact_legacy_id", "contact_id", "legacy_contact_id"])),
    );
    let status_input = pick_text(raw, &["status", "state"]);
    row.insert(
        "status".to_string(),
        Value::String(normalize_status(&status_input, &allowed_target_statuses(), "pending")),
    );
    let touch = as_int_value(&pick(raw, &["touch_no", "touch", "sequence"], Value::String(String::new())));
    row.insert("touch_no".to_string(), Value::Number(Number::from(touch.max(0))));
    row.insert(
        "last_sent_at".to_string(),
        Value::String(pick_text(raw, &["last_sent_at", "sent_at"])),
    );
    row.insert(
        "next_due_at".to_string(),
        Value::String(pick_text(raw, &["next_due_at", "due_at", "scheduled_at"])),
    );
    let email = pick(raw, &["email", "address"], Value::String(String::new()));
    row.insert("_email".to_string(), Value::String(normalize_email(&email)));
    let dnc = pick(raw, &["do_not_contact", "dnc", "opt_out"], Value::String(String::new()));
    row.insert("_do_not_contact".to_string(), Value::Bool(as_bool_value(&dnc)));
    row
}

pub fn adapt_message(raw: &Row, campaign_legacy_id: &str) -> Row {
    let legacy_id = pick_text(raw, &["legacy_id", "message_legacy_id", "source_id"]);
    let message_id = pick_text_default(raw, &["message_id", "legacy_message_id"], &legacy_id);
    let status_input = pick_text(raw, &["status", "state"]);
    let status = normalize_status(&status_input, &allowed_message_statuses(), "draft");
    let sent_at = if status == "sent" {
        pick_text(raw, &["sent_at", "sent_date"])
    } else {
        String::new()
    };
    let mut row = Row::new();
    row.insert(
        "legacy_id".to_string(),
        Value::String(if legacy_id.is_empty() { message_id.clone() } else { legacy_id }),
    );
    row.insert(
        "message_id".to_string(),
        Value::String(if message_id.is_empty() { pick_text(raw, &["legacy_id", "message_legacy_id", "source_id"]) } else { message_id }),
    );
    row.insert(
        "campaign_legacy_id".to_string(),
        Value::String(pick_text_default(raw, &["campaign_legacy_id"], campaign_legacy_id)),
    );
    row.insert(
        "contact_legacy_id".to_string(),
        Value::String(pick_text(raw, &["contact_legacy_id", "contact_id", "legacy_contact_id"])),
    );
    let touch = as_int_value(&pick(raw, &["touch_no", "touch", "sequence"], Value::String(String::new())));
    row.insert("touch_no".to_string(), Value::Number(Number::from(touch.max(0))));
    row.insert("subject".to_string(), Value::String(pick_text(raw, &["subject", "title"])));
    row.insert("body".to_string(), Value::String(pick_text(raw, &["body", "content", "text"])));
    row.insert("status".to_string(), Value::String(status));
    row.insert("sent_at".to_string(), Value::String(sent_at));
    row
}

pub fn adapt_suppression(raw: &Row) -> Option<Row> {
    let email_value = pick(raw, &["email", "address"], Value::String(String::new()));
    let email = normalize_email(&email_value);
    if !email.contains('@') {
        return None;
    }
    let mut row = Row::new();
    row.insert("email".to_string(), Value::String(email));
    row.insert(
        "reason".to_string(),
        Value::String(pick_text_default(raw, &["reason", "suppression_reason"], "manual")),
    );
    row.insert(
        "source".to_string(),
        Value::String(pick_text_default(raw, &["source", "source_system"], "legacy-xrm")),
    );
    Some(row)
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
                for key in ["campaigns", "suppressions"] {
                    let items = map.get(key).cloned().unwrap_or(Value::Array(Vec::new()));
                    if let Value::Array(items) = items {
                        for item in items {
                            if item.is_object() {
                                records.push(value_to_row(&item));
                            }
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
    let mut campaigns = Vec::new();
    let mut suppressions = Vec::new();
    let mut warnings = Vec::new();
    for raw in records {
        let kind = slugify(&pick_text(raw, &["kind", "record_type", "type"]));
        if matches!(kind.as_str(), "suppression" | "suppressions" | "optout" | "do_not_contact") {
            match adapt_suppression(raw) {
                Some(adapted) => suppressions.push(adapted),
                None => warnings.push("suppression without a valid e-mail skipped".to_string()),
            }
            continue;
        }
        if !kind.is_empty() && !matches!(kind.as_str(), "campaign" | "campaigns") {
            warnings.push(format!("unknown record kind {} skipped", py_repr_str(&kind)));
            continue;
        }
        let (campaign, campaign_warnings) = adapt_campaign(raw);
        warnings.extend(campaign_warnings);
        let campaign = match campaign {
            Some(campaign) => campaign,
            None => continue,
        };
        let campaign_id = str_or_empty(campaign.get("legacy_id"));
        campaigns.push(campaign);
        for (marker, key, adapter_kind) in [
            ("__template__", "templates", 0),
            ("__target__", "targets", 1),
            ("__message__", "messages", 2),
        ] {
            let items = match raw.get(key) {
                Some(Value::Array(items)) => items.clone(),
                _ => Vec::new(),
            };
            for item in items {
                if item.is_object() {
                    let row = value_to_row(&item);
                    let adapted = match adapter_kind {
                        0 => adapt_template(&row, &campaign_id),
                        1 => adapt_target(&row, &campaign_id),
                        _ => adapt_message(&row, &campaign_id),
                    };
                    let mut wrapper = Row::new();
                    wrapper.insert(marker.to_string(), row_to_value(&adapted));
                    campaigns.push(wrapper);
                }
            }
        }
        let extra = match raw.get("suppressions") {
            Some(Value::Array(items)) => items.clone(),
            _ => Vec::new(),
        };
        for item in extra {
            if item.is_object() {
                if let Some(adapted) = adapt_suppression(&value_to_row(&item)) {
                    suppressions.push(adapted);
                }
            }
        }
    }
    (campaigns, suppressions, warnings)
}

fn preview_targets(targets: &[Row], suppressed: &HashSet<String>) -> BTreeMap<String, i64> {
    let mut counts = BTreeMap::new();
    for key in [
        "targets", "eligible", "already_sent", "excluded_status", "suppressed",
        "do_not_contact", "missing_email",
    ] {
        counts.insert(key.to_string(), 0i64);
    }
    if let Some(value) = counts.get_mut("targets") {
        *value = targets.len() as i64;
    }
    let excluded = excluded_target_statuses();
    for target in targets {
        let status = str_or_empty(target.get("status"));
        let email = str_or_empty(target.get("_email"));
        let dnc = matches!(target.get("_do_not_contact"), Some(Value::Bool(true)));
        let key = if status == "sent" {
            "already_sent"
        } else if excluded.contains(status.as_str()) {
            "excluded_status"
        } else if email.is_empty() {
            "missing_email"
        } else if suppressed.contains(&email) {
            "suppressed"
        } else if dnc {
            "do_not_contact"
        } else {
            "eligible"
        };
        if let Some(value) = counts.get_mut(key) {
            *value += 1;
        }
    }
    counts
}

struct CampaignStore {
    dry_run: bool,
    conn: Option<Connection>,
    rows: BTreeMap<String, BTreeMap<Key, Row>>,
}

impl CampaignStore {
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
        if str_or_empty(existing.get("status")) == "sent" {
            merged.insert("status".to_string(), Value::String("sent".to_string()));
            let field = match table {
                "campaigns" => Some("sent_at"),
                "campaign_targets" => Some("last_sent_at"),
                "campaign_messages" => Some("sent_at"),
                _ => None,
            };
            if let Some(field) = field {
                if let Some(value) = existing.get(field) {
                    if py_truthy(value) {
                        merged.insert(field.to_string(), value.clone());
                    }
                }
            }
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

fn bump(counts: &mut BTreeMap<String, BTreeMap<String, i64>>, table: &str, status: &str) {
    if let Some(row) = counts.get_mut(table) {
        if let Some(value) = row.get_mut(status) {
            *value += 1;
        }
    }
}

fn store_row(
    table: &str,
    row: &Row,
    store: &mut CampaignStore,
    counts: &mut BTreeMap<String, BTreeMap<String, i64>>,
    seen: &mut BTreeMap<String, HashSet<Key>>,
    warnings: &mut Vec<String>,
) -> Result<(), String> {
    let key = key_for(table, row);
    if !key.usable() {
        warnings.push(format!("{table}: row without a usable key skipped"));
        return Ok(());
    }
    let duplicate = match seen.get_mut(table) {
        Some(set) => !set.insert(key.clone()),
        None => false,
    };
    if duplicate {
        bump(counts, table, "duplicate");
        warnings.push(format!("{table}: duplicate source key {} skipped", key.repr()));
        return Ok(());
    }
    let outcome = store.upsert(table, row)?;
    bump(counts, table, &outcome);
    Ok(())
}

pub fn run(records: &[Row], target: &str, dry_run: bool) -> Result<Value, String> {
    let (campaign_records, suppressions, mut warnings) = split_records(records);
    let mut store = CampaignStore::new(target, dry_run)?;
    let mut counts: BTreeMap<String, BTreeMap<String, i64>> = BTreeMap::new();
    for table in TABLE_ORDER {
        let mut row = BTreeMap::new();
        for key in ["insert", "update", "skip", "duplicate"] {
            row.insert(key.to_string(), 0);
        }
        counts.insert(table.to_string(), row);
    }
    let mut preview: BTreeMap<String, Vec<Row>> = BTreeMap::new();
    let mut seen: BTreeMap<String, HashSet<Key>> = BTreeMap::new();
    for table in TABLE_ORDER {
        seen.insert(table.to_string(), HashSet::new());
    }
    let markers = ["__template__", "__target__", "__message__"];
    let base: Vec<&Row> = campaign_records
        .iter()
        .filter(|item| !markers.iter().any(|marker| item.contains_key(*marker)))
        .collect();
    let mut known: HashSet<String> = HashSet::new();
    for campaign in &base {
        known.insert(str_or_empty(campaign.get("legacy_id")));
    }
    if let Some(map) = store.rows.get("campaigns") {
        for key in map.keys() {
            if let Key::Str(value) = key {
                known.insert(value.clone());
            }
        }
    }
    for campaign in &base {
        store_row("campaigns", campaign, &mut store, &mut counts, &mut seen, &mut warnings)?;
    }
    for item in &campaign_records {
        for (marker, table) in [
            ("__template__", "campaign_templates"),
            ("__target__", "campaign_targets"),
            ("__message__", "campaign_messages"),
        ] {
            if !item.contains_key(marker) {
                continue;
            }
            let row = value_to_row(item.get(marker).unwrap_or(&Value::Null));
            let campaign_id = str_or_empty(row.get("campaign_legacy_id"));
            if !known.contains(&campaign_id) {
                warnings.push(format!(
                    "{table} for unknown campaign {} skipped",
                    py_repr_str(&campaign_id)
                ));
            } else if marker == "__target__" {
                preview.entry(campaign_id.clone()).or_default().push(row.clone());
                let filtered: Row = row
                    .into_iter()
                    .filter(|(key, _)| !key.starts_with('_'))
                    .collect();
                store_row(table, &filtered, &mut store, &mut counts, &mut seen, &mut warnings)?;
            } else {
                store_row(table, &row, &mut store, &mut counts, &mut seen, &mut warnings)?;
            }
        }
    }
    for suppression in &suppressions {
        store_row("campaign_suppressions", suppression, &mut store, &mut counts, &mut seen, &mut warnings)?;
    }
    let mut suppressed: HashSet<String> = HashSet::new();
    for suppression in &suppressions {
        suppressed.insert(str_or_empty(suppression.get("email")));
    }
    if let Some(map) = store.rows.get("campaign_suppressions") {
        for key in map.keys() {
            if let Key::Str(value) = key {
                suppressed.insert(value.clone());
            }
        }
    }
    let mut totals = BTreeMap::new();
    for name in ["insert", "update", "skip", "duplicate"] {
        let mut total = 0i64;
        for table in TABLE_ORDER {
            total += counts.get(table).and_then(|row| row.get(name)).copied().unwrap_or(0);
        }
        totals.insert(name.to_string(), Value::Number(Number::from(total)));
    }
    let mut preview_value = serde_json::Map::new();
    for (campaign_id, targets) in &preview {
        let counts_map = preview_targets(targets, &suppressed);
        let mut inner = serde_json::Map::new();
        for (key, value) in counts_map {
            inner.insert(key, Value::Number(Number::from(value)));
        }
        preview_value.insert(campaign_id.clone(), Value::Object(inner));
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
    for table in TABLE_ORDER {
        let len = store.rows.get(table).map(|map| map.len() as i64).unwrap_or(0);
        entities_value.insert(table.to_string(), Value::Number(Number::from(len)));
    }
    let base_len = base.len() as i64;
    let suppression_len = suppressions.len() as i64;
    let record_len = records.len() as i64;
    store.close();
    Ok(obj(vec![
        ("dry_run", Value::Bool(dry_run)),
        (
            "source",
            obj(vec![
                ("rows", Value::Number(Number::from(record_len))),
                ("campaigns", Value::Number(Number::from(base_len))),
                ("suppressions", Value::Number(Number::from(suppression_len))),
            ]),
        ),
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
        ("recipient_preview", Value::Object(preview_value)),
        ("sends", Value::Number(Number::from(0))),
        ("approval_required", Value::Bool(true)),
        (
            "warnings",
            Value::Array(warnings.into_iter().map(Value::String).collect()),
        ),
    ]))
}

struct Args {
    source: String,
    target: String,
    apply: bool,
    json: bool,
}

fn parse_args(argv: &[String]) -> Result<Args, String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let default_source = root
        .join("scripts/xrm/fixtures/sample_campaigns.jsonl")
        .to_string_lossy()
        .into_owned();
    let mut args = Args { source: default_source, target: "xrm_target.db".to_string(), apply: false, json: false };
    let mut dry_run = false;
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
        match flag.as_str() {
            "--source" => args.source = take_value(&mut index)?,
            "--target" => args.target = take_value(&mut index)?,
            "--dry-run" => dry_run = true,
            "--apply" => args.apply = true,
            "--json" => args.json = true,
            "--help" | "-h" => {
                println!("usage: import_campaigns [--source FILE] [--target FILE] [--dry-run | --apply] [--json]");
                std::process::exit(0);
            }
            other => return Err(format!("unrecognized arguments: {other}")),
        }
        index += 1;
    }
    if dry_run && args.apply {
        return Err("argument --apply: not allowed with argument --dry-run".to_string());
    }
    Ok(args)
}

pub fn main_cli(argv: &[String]) -> i32 {
    let args = match parse_args(argv) {
        Ok(args) => args,
        Err(message) => {
            eprintln!("import_campaigns: error: {message}");
            return 2;
        }
    };
    let result = load_records(&args.source).and_then(|records| run(&records, &args.target, !args.apply));
    let report = match result {
        Ok(report) => report,
        Err(message) => {
            eprintln!("xrm-campaign-import: {message}");
            return 2;
        }
    };
    if args.json {
        println!("{}", json_dumps_indent(&report, 2, true, true));
        return 0;
    }
    let dry_run = matches!(report.get("dry_run"), Some(Value::Bool(true)));
    let mode = if dry_run { "DRY RUN" } else { "APPLY" };
    let source_rows = report.get("source").and_then(|v| v.get("rows")).map(py_str).unwrap_or_default();
    println!("xrm-campaign-import {mode}: {source_rows} source records");
    for table in TABLE_ORDER {
        let row = report.get("counts").and_then(|v| v.get(table)).cloned().unwrap_or(Value::Null);
        let get = |key: &str| row.get(key).map(py_str).unwrap_or_else(|| "0".to_string());
        let total = report.get("entities").and_then(|v| v.get(table)).map(py_str).unwrap_or_default();
        println!(
            "  {table:<21} insert={:>3} update={:>3} skip={:>3} duplicate={:>3} total={total}",
            get("insert"), get("update"), get("skip"), get("duplicate")
        );
    }
    println!("  sends=0 approval_required=yes (the importer never sends)");
    if dry_run {
        println!("  target not written (use --apply to persist)");
    }
    let warning_count = report.get("warnings").and_then(|v| v.as_array()).map(|items| items.len()).unwrap_or(0);
    if warning_count > 0 {
        println!("  warnings={warning_count}");
    }
    0
}

pub fn _unused() {
    let _ = text_or_empty;
    let _ = py_str_or_empty;
}
