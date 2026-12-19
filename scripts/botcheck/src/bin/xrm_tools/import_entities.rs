//! Offline, deterministic legacy-XRM entity importer (import_entities.py).

use crate::xrm_tools::categories::{identity_key, map_category, normalize_name, CANONICAL_CATEGORIES};
use crate::xrm_tools::entity_store::{
    columns_for, parse_csv, parse_jsonl, Store, TABLES,
};
use crate::xrm_tools::value::{
    as_text, json_dumps, json_dumps_indent, namespace_bytes, obj, path_suffix, pick, py_casefold,
    py_repr_str, py_str, py_str_or_empty, py_truthy, row_to_value, str_or_empty, text_or_empty,
    uuid5_bytes, value_to_row, Row, Value, NAMESPACE_URL,
};
use serde_json::Number;
use std::collections::{BTreeMap, HashSet};

fn namespace_entity() -> [u8; 16] {
    uuid5_bytes(
        namespace_bytes(NAMESPACE_URL),
        "general-bots/xrm/entity-import",
    )
}

fn as_bool(value: &Value) -> bool {
    if let Value::Bool(flag) = value {
        return *flag;
    }
    let text = py_casefold(str_or_empty(Some(value)).trim());
    matches!(text.as_str(), "1" | "true" | "yes" | "y" | "sim" | "dnc")
}

fn parse_tags(value: Option<&Value>) -> Vec<String> {
    let value = match value {
        None => return Vec::new(),
        Some(Value::Null) => return Vec::new(),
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
            if trimmed.starts_with('[') {
                match serde_json::from_str::<Value>(trimmed) {
                    Ok(Value::Array(parsed)) => parsed.iter().map(py_str).collect(),
                    _ => Vec::new(),
                }
            } else {
                trimmed
                    .split(',')
                    .flat_map(|part| part.split(';'))
                    .map(|part| part.to_string())
                    .collect()
            }
        }
    };
    let mut seen: Vec<String> = Vec::new();
    for item in items {
        let clean = item.trim().to_string();
        if !clean.is_empty() && !seen.contains(&clean) {
            seen.push(clean);
        }
    }
    seen
}

pub fn adapt(row: &Row) -> Row {
    let first_name = text_or_empty(Some(&pick(row, &["first_name", "firstname", "given_name"], Value::String(String::new()))));
    let last_name = text_or_empty(Some(&pick(row, &["last_name", "lastname", "surname", "family_name"], Value::String(String::new()))));
    let mut person_name = text_or_empty(Some(&pick(row, &["person_name", "contact_name"], Value::String(String::new()))));
    if person_name.is_empty() && (!first_name.is_empty() || !last_name.is_empty()) {
        let parts: Vec<&str> = [first_name.as_str(), last_name.as_str()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect();
        person_name = parts.join(" ");
    }
    let website = text_or_empty(Some(&pick(row, &["website", "url", "homepage"], Value::String(String::new()))));
    let email = py_casefold(&text_or_empty(Some(&pick(row, &["email", "primary_email", "contact_email"], Value::String(String::new())))));
    let mut domain = py_casefold(&text_or_empty(Some(&pick(row, &["domain"], Value::String(String::new())))));
    if domain.is_empty() && email.contains('@') {
        if let Some((_, rest)) = email.rsplit_once('@') {
            domain = rest.to_string();
        }
    }
    let tags = parse_tags(Some(&pick(row, &["tags", "labels"], Value::String(String::new()))));
    let dnc = as_bool(&pick(row, &["do_not_contact", "dnc", "opt_out"], Value::String(String::new())));
    let mut out = Row::new();
    out.insert("legacy_id".to_string(), Value::String(text_or_empty(Some(&pick(row, &["legacy_id", "source_id", "uuid", "id"], Value::String(String::new()))))));
    out.insert("kind".to_string(), Value::String(text_or_empty(Some(&pick(row, &["kind", "entity_kind"], Value::String(String::new()))))));
    out.insert("contact_type".to_string(), Value::String(text_or_empty(Some(&pick(row, &["contact_type", "contactType", "subtype", "category"], Value::String(String::new()))))));
    out.insert("name".to_string(), Value::String(text_or_empty(Some(&pick(row, &["name", "display_name", "full_name"], Value::String(String::new()))))));
    out.insert("org_name".to_string(), Value::String(text_or_empty(Some(&pick(row, &["org_name", "organization", "organisation", "company"], Value::String(String::new()))))));
    out.insert("person_name".to_string(), Value::String(person_name.clone()));
    out.insert("first_name".to_string(), Value::String(first_name));
    out.insert("last_name".to_string(), Value::String(last_name));
    out.insert("role".to_string(), Value::String(text_or_empty(Some(&pick(row, &["role", "job_title", "position"], Value::String(String::new()))))));
    out.insert("title".to_string(), Value::String(text_or_empty(Some(&pick(row, &["title"], Value::String(String::new()))))));
    out.insert("email".to_string(), Value::String(email));
    out.insert("phone".to_string(), Value::String(text_or_empty(Some(&pick(row, &["phone", "telephone", "mobile"], Value::String(String::new()))))));
    out.insert("website".to_string(), Value::String(website));
    out.insert("domain".to_string(), Value::String(domain));
    out.insert("source".to_string(), Value::String(text_or_empty(Some(&pick(row, &["source", "source_system"], Value::String("legacy-xrm".to_string()))))));
    out.insert("status".to_string(), Value::String(text_or_empty(Some(&pick(row, &["status", "stage"], Value::String("active".to_string()))))));
    out.insert("tags".to_string(), Value::Array(tags.into_iter().map(Value::String).collect()));
    out.insert("owner".to_string(), Value::String(text_or_empty(Some(&pick(row, &["owner", "owner_id", "responsible"], Value::String(String::new()))))));
    out.insert("do_not_contact".to_string(), Value::Bool(dnc));
    out
}

fn str_field(row: &Row, key: &str) -> String {
    row.get(key).map(py_str_or_empty).unwrap_or_default()
}

pub fn target_id(table: &str, legacy_id: &str, name: &str, category: &str) -> String {
    let basis = if !legacy_id.is_empty() {
        legacy_id.to_string()
    } else {
        identity_key(name, category)
    };
    crate::xrm_tools::value::uuid5(namespace_entity(), &format!("{table}:{basis}"))
}

pub fn derive(row: &Row) -> Vec<Row> {
    let kind = str_field(row, "kind");
    let contact_type = str_field(row, "contact_type");
    let category = map_category(&kind, &contact_type);
    let legacy_id = str_field(row, "legacy_id");
    let tags_value = row.get("tags").cloned().unwrap_or(Value::Array(Vec::new()));
    let mut common = Row::new();
    common.insert(
        "legacy_id".to_string(),
        if legacy_id.is_empty() {
            Value::Null
        } else {
            Value::String(legacy_id.clone())
        },
    );
    common.insert("category".to_string(), Value::String(category.clone()));
    common.insert("legacy_kind".to_string(), Value::String(kind));
    common.insert("legacy_contact_type".to_string(), Value::String(contact_type));
    common.insert("domain".to_string(), Value::String(str_field(row, "domain")));
    common.insert("source".to_string(), Value::String(str_field(row, "source")));
    common.insert("status".to_string(), Value::String(str_field(row, "status")));
    common.insert(
        "tags".to_string(),
        Value::String(json_dumps(&tags_value, None, false, true, false)),
    );
    common.insert("owner".to_string(), Value::String(str_field(row, "owner")));
    let dnc = matches!(row.get("do_not_contact"), Some(Value::Bool(true))) as i64;
    common.insert("do_not_contact".to_string(), Value::Number(Number::from(dnc)));

    let empty = |key: &str| text_or_empty(row.get(key));
    if category == "lead" {
        let title = [empty("title"), empty("person_name"), empty("name"), empty("org_name")]
            .into_iter()
            .find(|item| !item.is_empty())
            .unwrap_or_default();
        if title.is_empty() {
            return Vec::new();
        }
        let mut entity = common;
        entity.insert("table".to_string(), Value::String("leads".to_string()));
        entity.insert("title".to_string(), Value::String(title.clone()));
        entity.insert("normalized_name".to_string(), Value::String(normalize_name(&title)));
        entity.insert("email".to_string(), Value::String(empty("email")));
        entity.insert("phone".to_string(), Value::String(empty("phone")));
        let id = target_id("leads", &legacy_id, &title, &category);
        entity.insert("id".to_string(), Value::String(id));
        return vec![entity];
    }

    let account_name = [empty("org_name"), empty("name"), empty("person_name")]
        .into_iter()
        .find(|item| !item.is_empty())
        .unwrap_or_default();
    if account_name.is_empty() {
        return Vec::new();
    }
    let person_name = empty("person_name");
    let mut entities = Vec::new();
    let mut account = common.clone();
    account.insert("table".to_string(), Value::String("accounts".to_string()));
    account.insert("name".to_string(), Value::String(account_name.clone()));
    account.insert("normalized_name".to_string(), Value::String(normalize_name(&account_name)));
    account.insert(
        "email".to_string(),
        Value::String(if person_name.is_empty() { empty("email") } else { String::new() }),
    );
    account.insert("phone".to_string(), Value::String(empty("phone")));
    account.insert("website".to_string(), Value::String(empty("website")));
    let account_id = target_id("accounts", &legacy_id, &account_name, &category);
    account.insert("id".to_string(), Value::String(account_id.clone()));
    entities.push(account);

    if !person_name.is_empty() {
        let mut contact = common;
        contact.insert("table".to_string(), Value::String("contacts".to_string()));
        contact.insert("account_id".to_string(), Value::String(account_id));
        contact.insert("first_name".to_string(), Value::String(empty("first_name")));
        contact.insert("last_name".to_string(), Value::String(empty("last_name")));
        contact.insert("full_name".to_string(), Value::String(person_name.clone()));
        contact.insert("normalized_name".to_string(), Value::String(normalize_name(&person_name)));
        contact.insert("email".to_string(), Value::String(empty("email")));
        contact.insert("phone".to_string(), Value::String(empty("phone")));
        contact.insert("role".to_string(), Value::String(empty("role")));
        let id = target_id("contacts", &legacy_id, &person_name, &category);
        contact.insert("id".to_string(), Value::String(id));
        entities.push(contact);
    }
    entities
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

fn counts_to_value(counts: &BTreeMap<String, BTreeMap<String, i64>>) -> Value {
    let mut map = serde_json::Map::new();
    for (table, row) in counts {
        let mut inner = serde_json::Map::new();
        for (key, value) in row {
            inner.insert(key.clone(), Value::Number(Number::from(*value)));
        }
        map.insert(table.clone(), Value::Object(inner));
    }
    Value::Object(map)
}

pub fn run(rows: &[Row], source_meta: &Row, target: &str, dry_run: bool) -> Result<Value, String> {
    let mut store = Store::new(target, dry_run)?;
    let mut counts = empty_counts();
    let mut warnings: Vec<Value> = Vec::new();
    for raw in rows {
        let legacy = adapt(raw);
        let mut current_account: Option<Row> = None;
        for mut entity in derive(&legacy) {
            let table = str_or_empty(entity.get("table"));
            if table == "contacts" {
                if let Some(account) = &current_account {
                    entity.insert(
                        "account_id".to_string(),
                        account.get("id").cloned().unwrap_or(Value::Null),
                    );
                }
            }
            let (status, stored, matched_by) = store.upsert(&table, &entity)?;
            inc(&mut counts, &table, &status);
            if status == "duplicate" {
                warnings.push(obj(vec![
                    ("code", Value::String("identity_conflict".to_string())),
                    ("table", Value::String(table.clone())),
                    ("legacy_id", entity.get("legacy_id").cloned().unwrap_or(Value::Null)),
                    ("existing_legacy_id", stored.get("legacy_id").cloned().unwrap_or(Value::Null)),
                    ("matched_by", Value::String(matched_by.clone())),
                    ("note", Value::String("name+category matched a row with a different legacy_id; skipped".to_string())),
                ]));
            }
            let email_value = stored.get("email").cloned().unwrap_or(Value::String(String::new()));
            let stored_id = str_or_empty(stored.get("id"));
            if let Some(alias_warning) = store.add_alias(Some(&email_value), &table, &stored_id) {
                warnings.push(alias_warning);
            }
            if table == "accounts" {
                current_account = Some(stored);
            }
        }
    }
    let mut totals = serde_json::Map::new();
    for key in ["insert", "update", "skip", "duplicate"] {
        let mut total = 0i64;
        for table in TABLES {
            if let Some(value) = counts.get(table).and_then(|row| row.get(key)) {
                total += *value;
            }
        }
        totals.insert(key.to_string(), Value::Number(Number::from(total)));
    }
    let entities = store.counts();
    let mut entities_value = serde_json::Map::new();
    for (key, value) in entities {
        entities_value.insert(key, Value::Number(Number::from(value)));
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
        ("counts", counts_to_value(&counts)),
        ("totals", Value::Object(totals)),
        ("entities", Value::Object(entities_value)),
        (
            "categories",
            Value::Array(CANONICAL_CATEGORIES.iter().map(|item| Value::String(item.to_string())).collect()),
        ),
        ("warnings", Value::Array(warnings)),
    ]))
}

fn table_regex_valid(table: &str) -> bool {
    let mut chars = table.chars();
    let first = match chars.next() {
        Some(ch) => ch,
        None => return false,
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

fn find_in_path(binary: &str) -> Option<std::path::PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(binary);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn load_postgres(dsn: &str, table: &str) -> Result<Vec<Row>, String> {
    if !table_regex_valid(table) {
        return Err(format!("invalid source table name: {}", py_repr_str(table)));
    }
    let psql = match find_in_path("psql") {
        Some(path) => path,
        None => return Err("psql client not found; install it or use a fixture".to_string()),
    };
    let query = format!("SELECT row_to_json(t)::text FROM (SELECT * FROM \"{table}\") t");
    let output = std::process::Command::new(psql)
        .args(["-X", "-q", "-A", "-t", "-c", &query])
        .env("PGDATABASE", dsn)
        .env("PGCLIENTENCODING", "UTF8")
        .output()
        .map_err(|e| format!("{e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let trimmed = stderr.trim();
        let detail = if trimmed.is_empty() {
            "no detail".to_string()
        } else {
            trimmed.lines().last().unwrap_or("no detail").to_string()
        };
        let code = output.status.code().unwrap_or(-1);
        let short: String = detail.chars().take(240).collect();
        return Err(format!("psql exited {code}: {short}"));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut rows = Vec::new();
    for line in stdout.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let parsed: Value = serde_json::from_str(line).map_err(|e| format!("{e}"))?;
        if parsed.is_object() {
            rows.push(value_to_row(&parsed));
        }
    }
    Ok(rows)
}

fn load_source(
    source: Option<&str>,
    dsn: Option<&str>,
    table: &str,
) -> Result<(Vec<Row>, Row), String> {
    if let Some(source) = source {
        let path = std::path::Path::new(source);
        if !path.exists() {
            return Err(format!("source fixture not found: {source}"));
        }
        let suffix = path_suffix(source).to_lowercase();
        let (rows, kind) = if matches!(suffix.as_str(), ".jsonl" | ".ndjson" | ".json") {
            let text = std::fs::read_to_string(path).map_err(|e| format!("{e}"))?;
            (parse_jsonl(&text, source)?, "jsonl")
        } else if suffix == ".csv" {
            let text = std::fs::read_to_string(path).map_err(|e| format!("{e}"))?;
            (parse_csv(&text), "csv")
        } else {
            return Err(format!(
                "unsupported fixture extension: {}",
                if suffix.is_empty() { String::new() } else { path_suffix(source) }
            ));
        };
        let mut meta = Row::new();
        meta.insert("type".to_string(), Value::String(kind.to_string()));
        meta.insert("path".to_string(), Value::String(source.to_string()));
        meta.insert("rows".to_string(), Value::Number(Number::from(rows.len() as i64)));
        return Ok((rows, meta));
    }
    if let Some(dsn) = dsn {
        if !dsn.is_empty() {
            let rows = load_postgres(dsn, table)?;
            let mut meta = Row::new();
            meta.insert("type".to_string(), Value::String("postgres".to_string()));
            meta.insert("table".to_string(), Value::String(table.to_string()));
            meta.insert("rows".to_string(), Value::Number(Number::from(rows.len() as i64)));
            return Ok((rows, meta));
        }
    }
    Err("provide --source FILE or XRM_SOURCE_DSN".to_string())
}

struct Args {
    source: Option<String>,
    source_dsn: Option<String>,
    source_table: String,
    target: String,
    apply: bool,
    json: bool,
}

fn parse_args(argv: &[String]) -> Result<Args, String> {
    let mut args = Args {
        source: None,
        source_dsn: None,
        source_table: std::env::var("XRM_SOURCE_TABLE").unwrap_or_else(|_| "contacts".to_string()),
        target: std::env::var("XRM_TARGET_DB").unwrap_or_else(|_| "xrm_target.db".to_string()),
        apply: false,
        json: false,
    };
    let mut dry_run = false;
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
        match flag.as_str() {
            "--source" => args.source = Some(take_value(&mut index)?),
            "--source-dsn" => args.source_dsn = Some(take_value(&mut index)?),
            "--source-table" => args.source_table = take_value(&mut index)?,
            "--target" => args.target = take_value(&mut index)?,
            "--dry-run" => dry_run = true,
            "--apply" => args.apply = true,
            "--json" => args.json = true,
            "--help" | "-h" => {
                println!("usage: import_entities [--source FILE] [--source-dsn DSN] [--source-table TABLE] [--target FILE] [--dry-run | --apply] [--json]");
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
            eprintln!("import_entities: error: {message}");
            return 2;
        }
    };
    let dsn_owned = args
        .source_dsn
        .clone()
        .filter(|value| !value.is_empty())
        .or_else(|| std::env::var("XRM_SOURCE_DSN").ok().filter(|value| !value.is_empty()));
    let result = load_source(args.source.as_deref(), dsn_owned.as_deref(), &args.source_table)
        .and_then(|(rows, meta)| run(&rows, &meta, &args.target, !args.apply));
    let report = match result {
        Ok(report) => report,
        Err(message) => {
            eprintln!("xrm-import: {message}");
            return 2;
        }
    };
    if args.json {
        println!("{}", json_dumps_indent(&report, 2, false, true));
        return 0;
    }
    let dry_run = matches!(report.get("dry_run"), Some(Value::Bool(true)));
    let mode = if dry_run { "DRY RUN" } else { "APPLY" };
    let source_rows = report
        .get("source")
        .and_then(|v| v.get("rows"))
        .map(|v| py_str(v))
        .unwrap_or_default();
    let source_type = report
        .get("source")
        .and_then(|v| v.get("type"))
        .map(|v| py_str(v))
        .unwrap_or_default();
    println!("xrm-import {mode}: {source_rows} source rows from {source_type}");
    for table in TABLES {
        let row = report
            .get("counts")
            .and_then(|v| v.get(table))
            .cloned()
            .unwrap_or(Value::Null);
        let get = |key: &str| row.get(key).map(py_str).unwrap_or_else(|| "0".to_string());
        let total = report
            .get("entities")
            .and_then(|v| v.get(table))
            .map(py_str)
            .unwrap_or_default();
        println!(
            "  {table:<9} insert={:>3} update={:>3} skip={:>3} duplicate={:>3} total={total}",
            get("insert"),
            get("update"),
            get("skip"),
            get("duplicate")
        );
    }
    let totals = report.get("totals").cloned().unwrap_or(Value::Null);
    let get = |key: &str| totals.get(key).map(py_str).unwrap_or_else(|| "0".to_string());
    println!(
        "  totals    insert={:>3} update={:>3} skip={:>3} duplicate={:>3}",
        get("insert"),
        get("update"),
        get("skip"),
        get("duplicate")
    );
    let warning_count = report
        .get("warnings")
        .and_then(|v| v.as_array())
        .map(|items| items.len())
        .unwrap_or(0);
    if warning_count > 0 {
        println!("  warnings  {warning_count}");
    }
    if dry_run {
        println!("  target not written (use --apply to persist)");
    }
    0
}

pub fn json_dumps_report(report: &Value) -> String {
    json_dumps(report, Some(2), false, true, false)
}

pub fn _unused_imports() {
    let _ = HashSet::<String>::new();
    let _ = text_or_empty;
    let _ = as_text;
    let _ = py_truthy;
    let _ = columns_for;
    let _ = str_field;
}
