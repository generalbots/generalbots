//! Validate and repair XRM portfolio migration and pipeline integrity
//! (validate_integrity.py).

use crate::xrm_tools::categories::CANONICAL_CATEGORIES;
use crate::xrm_tools::integrity::{
    plan_row, portfolio_counts, portfolio_summary, unrepaired_contact_links, LEAD_CATEGORY,
};
use crate::xrm_tools::pipeline_integrity::{plan_deals, plan_pipelines, plan_stages, Insert, Update};
use crate::xrm_tools::sqlite::{quote_identifier, Connection};
use crate::xrm_tools::value::{
    json_dumps_indent, obj, py_str, row_to_value, str_or_empty, value_as_int_text, value_to_row,
    Row, Value,
};
use serde_json::Number;
use std::collections::{BTreeMap, HashSet};
use std::path::Path;

const PORTFOLIO_TABLES: [&str; 3] = ["accounts", "contacts", "leads"];
const PIPELINE_TABLES: [&str; 3] = ["pipelines", "pipeline_stages", "deals"];

fn table_aliases(logical: &str) -> &'static [&'static str] {
    match logical {
        "accounts" => &["accounts", "xrm_accounts"],
        "contacts" => &["contacts", "xrm_contacts"],
        "leads" => &["leads", "xrm_leads"],
        "pipelines" => &["pipelines", "xrm_pipelines"],
        "pipeline_stages" => &["pipeline_stages", "xrm_pipeline_stages"],
        _ => &["deals", "xrm_deals"],
    }
}

struct Target {
    dry_run: bool,
    conn: Option<Connection>,
    tables: HashSet<String>,
    columns: BTreeMap<String, HashSet<String>>,
}

impl Target {
    fn new(path: &str, dry_run: bool) -> Result<Self, String> {
        if !Path::new(path).exists() {
            return Err(format!("target not found: {path}"));
        }
        let conn = Connection::open(path, dry_run)?;
        let rows = conn.query("SELECT name FROM sqlite_master WHERE type='table'", &[])?;
        let mut tables = HashSet::new();
        for row in rows {
            tables.insert(str_or_empty(row.get("name")));
        }
        Ok(Self { dry_run, conn: Some(conn), tables, columns: BTreeMap::new() })
    }

    fn resolve(&self, logical: &str) -> Option<String> {
        for name in table_aliases(logical) {
            if self.tables.contains(*name) {
                return Some((*name).to_string());
            }
        }
        None
    }

    fn columns(&mut self, actual: &str) -> Result<HashSet<String>, String> {
        if let Some(columns) = self.columns.get(actual) {
            return Ok(columns.clone());
        }
        let sql = format!("PRAGMA table_info({})", quote_identifier(actual));
        let rows = {
            let conn = match &self.conn {
                Some(conn) => conn,
                None => return Err("database is closed".to_string()),
            };
            conn.query(&sql, &[])?
        };
        let mut columns = HashSet::new();
        for row in rows {
            columns.insert(str_or_empty(row.get("name")));
        }
        self.columns.insert(actual.to_string(), columns.clone());
        Ok(columns)
    }

    fn read(&self, actual: &str) -> Result<Vec<Row>, String> {
        let conn = match &self.conn {
            Some(conn) => conn,
            None => return Err("database is closed".to_string()),
        };
        conn.query(
            &format!("SELECT * FROM {}", quote_identifier(actual)),
            &[],
        )
    }

    fn update(&mut self, actual: &str, row_id: &str, values: &Row) -> Result<(), String> {
        if self.dry_run {
            return Ok(());
        }
        let columns = self.columns(actual)?;
        let allowed: Vec<(&String, &Value)> = values
            .iter()
            .filter(|(key, _)| columns.contains(*key))
            .collect();
        if allowed.is_empty() {
            return Ok(());
        }
        let assignments: Vec<String> = allowed
            .iter()
            .map(|(key, _)| format!("{} = ?", quote_identifier(key)))
            .collect();
        let mut params: Vec<Value> = allowed.iter().map(|(_, value)| (*value).clone()).collect();
        params.push(Value::String(row_id.to_string()));
        let sql = format!(
            "UPDATE {} SET {} WHERE id = ?",
            quote_identifier(actual),
            assignments.join(", ")
        );
        let conn = match &self.conn {
            Some(conn) => conn,
            None => return Err("database is closed".to_string()),
        };
        conn.execute(&sql, &params)
    }

    fn insert(&mut self, actual: &str, values: &Row) -> Result<(), String> {
        if self.dry_run {
            return Ok(());
        }
        let columns = self.columns(actual)?;
        let allowed: Vec<(&String, &Value)> = values
            .iter()
            .filter(|(key, _)| columns.contains(*key))
            .collect();
        if allowed.is_empty() {
            return Ok(());
        }
        let names: Vec<String> = allowed
            .iter()
            .map(|(key, _)| quote_identifier(key))
            .collect();
        let placeholders = vec!["?"; allowed.len()].join(", ");
        let params: Vec<Value> = allowed.iter().map(|(_, value)| (*value).clone()).collect();
        let sql = format!(
            "INSERT OR REPLACE INTO {} ({}) VALUES ({placeholders})",
            quote_identifier(actual),
            names.join(", ")
        );
        let conn = match &self.conn {
            Some(conn) => conn,
            None => return Err("database is closed".to_string()),
        };
        conn.execute(&sql, &params)
    }

    fn close(&mut self) {
        if let Some(conn) = self.conn.take() {
            conn.close();
        }
    }
}

fn violation(table: &str, row_id: String, values: &Row, codes: Vec<String>) -> Value {
    obj(vec![
        ("table", Value::String(table.to_string())),
        ("id", Value::String(row_id)),
        (
            "codes",
            Value::Array(codes.into_iter().map(Value::String).collect()),
        ),
        ("values", row_to_value(values)),
    ])
}

fn portfolio_report(target: &mut Target, dry_run: bool) -> Result<Value, String> {
    let mut rows_by_table: BTreeMap<String, Vec<Row>> = BTreeMap::new();
    let mut repairs: Vec<Value> = Vec::new();
    let mut issues: Vec<Value> = Vec::new();
    for table in PORTFOLIO_TABLES {
        let actual = target.resolve(table);
        let actual = match actual {
            Some(actual) => actual,
            None => {
                rows_by_table.insert(table.to_string(), Vec::new());
                continue;
            }
        };
        let rows = target.read(&actual)?;
        for row in &rows {
            let (values, codes) = plan_row(table, row);
            let row_id = str_or_empty(row.get("id"));
            if row_id.is_empty() {
                issues.push(obj(vec![
                    ("code", Value::String("missing_id".to_string())),
                    ("table", Value::String(table.to_string())),
                    ("id", Value::String(String::new())),
                    ("detail", Value::String("row has no id".to_string())),
                ]));
                continue;
            }
            if !values.is_empty() {
                repairs.push(violation(table, row_id, &values, codes));
            }
        }
        rows_by_table.insert(table.to_string(), rows);
    }
    let account_ids: HashSet<String> = rows_by_table
        .get("accounts")
        .map(|rows| rows.iter().map(|row| str_or_empty(row.get("id"))).collect())
        .unwrap_or_default();
    if let Some(contacts) = rows_by_table.get("contacts") {
        issues.extend(unrepaired_contact_links(contacts, &account_ids));
    }
    if !dry_run {
        for repair in &repairs {
            let table = str_or_empty(repair.get("table"));
            let id = str_or_empty(repair.get("id"));
            let values = value_to_row(repair.get("values").unwrap_or(&Value::Null));
            if let Some(actual) = target.resolve(&table) {
                target.update(&actual, &id, &values)?;
            }
        }
    }
    let rows_value = portfolio_summary(&rows_by_table);
    let categories_value = portfolio_counts(&rows_by_table);
    let mut violations: Vec<Value> = repairs.clone();
    violations.extend(issues.iter().cloned());
    Ok(obj(vec![
        ("rows", rows_value),
        ("categories", categories_value),
        ("violations", Value::Array(violations)),
        ("repairs", Value::Array(repairs)),
        ("unrepairable", Value::Array(issues)),
    ]))
}

fn extract_codes(value: &Value) -> Vec<String> {
    match value.as_array() {
        Some(items) => items.iter().map(py_str).collect(),
        None => Vec::new(),
    }
}

fn pipeline_report(target: &mut Target, dry_run: bool) -> Result<Value, String> {
    let actual_pipelines = target.resolve("pipelines");
    let actual_stages = target.resolve("pipeline_stages");
    let actual_deals = target.resolve("deals");
    let present = actual_pipelines.is_some() || actual_stages.is_some() || actual_deals.is_some();
    if !present {
        return Ok(obj(vec![
            ("present", Value::Bool(false)),
            (
                "rows",
                obj(vec![
                    ("pipelines", Value::Number(Number::from(0))),
                    ("pipeline_stages", Value::Number(Number::from(0))),
                    ("deals", Value::Number(Number::from(0))),
                ]),
            ),
            ("categories", Value::Object(serde_json::Map::new())),
            ("violations", Value::Array(Vec::new())),
            ("repairs", Value::Array(Vec::new())),
            ("unrepairable", Value::Array(Vec::new())),
        ]));
    }
    let pipelines = match &actual_pipelines {
        Some(actual) => target.read(actual)?,
        None => Vec::new(),
    };
    let stages = match &actual_stages {
        Some(actual) => target.read(actual)?,
        None => Vec::new(),
    };
    let deals = match &actual_deals {
        Some(actual) => target.read(actual)?,
        None => Vec::new(),
    };
    let rows_report = obj(vec![
        ("pipelines", Value::Number(Number::from(pipelines.len() as i64))),
        ("pipeline_stages", Value::Number(Number::from(stages.len() as i64))),
        ("deals", Value::Number(Number::from(deals.len() as i64))),
    ]);
    let (pipelines_norm, pipeline_updates, pipeline_issues) = plan_pipelines(&pipelines);
    let (stages_norm, stage_updates, stage_inserts) =
        plan_stages(&stages, &pipelines_norm, true);
    let (deal_updates, deal_issues) = plan_deals(&deals, &stages_norm, &pipelines_norm);
    let mut issues: Vec<Value> = Vec::new();
    for mut issue in pipeline_issues.into_iter().chain(deal_issues.into_iter()) {
        if let Value::Object(map) = &mut issue {
            if !map.contains_key("table") {
                map.insert("table".to_string(), Value::String("pipeline_stages".to_string()));
            }
        }
        issues.push(issue);
    }
    let mut repairs: Vec<Value> = Vec::new();
    for update in &pipeline_updates {
        repairs.push(violation(
            "pipelines",
            update.id.clone(),
            &update.values,
            vec!["pipeline_metadata".to_string()],
        ));
    }
    for update in &stage_updates {
        repairs.push(violation(
            "pipeline_stages",
            update.id.clone(),
            &update.values,
            vec!["stage_metadata".to_string()],
        ));
    }
    for insert in &stage_inserts {
        let insert: &Insert = insert;
        repairs.push(violation(
            "pipeline_stages",
            str_or_empty(insert.values.get("id")),
            &insert.values,
            insert.codes.clone(),
        ));
    }
    for update in &deal_updates {
        let id = str_or_empty(update.get("id"));
        let values = value_to_row(update.get("values").unwrap_or(&Value::Null));
        let codes = update
            .get("codes")
            .map(extract_codes)
            .unwrap_or_default();
        repairs.push(violation("deals", id, &values, codes));
    }
    let mut violations = repairs.clone();
    violations.extend(issues.iter().cloned());
    let mut pipeline_category: BTreeMap<String, String> = BTreeMap::new();
    for row in &pipelines_norm {
        pipeline_category.insert(
            str_or_empty(row.get("id")),
            str_or_empty(row.get("category_slug")),
        );
    }
    let mut counts: BTreeMap<String, i64> = BTreeMap::new();
    for stage in &stages_norm {
        let mut category = str_or_empty(stage.get("category_slug"));
        if category.is_empty() {
            let pipeline_id = str_or_empty(stage.get("pipeline_id"));
            category = pipeline_category
                .get(&pipeline_id)
                .cloned()
                .unwrap_or_else(|| "global".to_string());
        }
        let entry = counts.entry(category).or_insert(0);
        *entry += 1;
    }
    let mut categories_map = serde_json::Map::new();
    for (key, value) in counts {
        categories_map.insert(key, Value::Number(Number::from(value)));
    }
    if !dry_run {
        for update in &pipeline_updates {
            if let Some(actual) = &actual_pipelines {
                target.update(actual, &update.id, &update.values)?;
            }
        }
        for update in &stage_updates {
            if let Some(actual) = &actual_stages {
                target.update(actual, &update.id, &update.values)?;
            }
        }
        for insert in &stage_inserts {
            if let Some(actual) = &actual_stages {
                target.insert(actual, &insert.values)?;
            }
        }
        for update in &deal_updates {
            if let Some(actual) = &actual_deals {
                let id = str_or_empty(update.get("id"));
                let values = value_to_row(update.get("values").unwrap_or(&Value::Null));
                target.update(actual, &id, &values)?;
            }
        }
    }
    Ok(obj(vec![
        ("present", Value::Bool(true)),
        ("rows", rows_report),
        ("categories", Value::Object(categories_map)),
        ("violations", Value::Array(violations)),
        ("repairs", Value::Array(repairs)),
        ("unrepairable", Value::Array(issues)),
    ]))
}

pub fn run(target_path: &str, dry_run: bool) -> Result<Value, String> {
    let mut target = Target::new(target_path, dry_run)?;
    let result = (|| -> Result<(Value, Value), String> {
        let portfolio = portfolio_report(&mut target, dry_run)?;
        let pipelines = pipeline_report(&mut target, dry_run)?;
        Ok((portfolio, pipelines))
    })();
    target.close();
    let (portfolio, pipelines) = result?;
    let count_list = |report: &Value, key: &str| -> i64 {
        report
            .get(key)
            .and_then(|value| value.as_array())
            .map(|items| items.len() as i64)
            .unwrap_or(0)
    };
    let violations = count_list(&portfolio, "violations") + count_list(&pipelines, "violations");
    let repairs = count_list(&portfolio, "repairs") + count_list(&pipelines, "repairs");
    let unrepairable =
        count_list(&portfolio, "unrepairable") + count_list(&pipelines, "unrepairable");
    Ok(obj(vec![
        ("dry_run", Value::Bool(dry_run)),
        (
            "target",
            obj(vec![
                ("path", Value::String(target_path.to_string())),
                ("written", Value::Bool(!dry_run)),
            ]),
        ),
        ("portfolio", portfolio),
        ("pipelines", pipelines),
        (
            "totals",
            obj(vec![
                ("violations", Value::Number(Number::from(violations))),
                ("repairs", Value::Number(Number::from(repairs))),
                ("unrepairable", Value::Number(Number::from(unrepairable))),
            ]),
        ),
    ]))
}

fn int_from_value(value: Option<&Value>) -> i64 {
    match value {
        Some(value) => value_as_int_text(value).unwrap_or(0),
        None => 0,
    }
}

fn print_report(report: &Value) {
    let dry_run = matches!(report.get("dry_run"), Some(Value::Bool(true)));
    let mode = if dry_run { "DRY RUN" } else { "APPLY" };
    let path = report
        .get("target")
        .and_then(|value| value.get("path"))
        .map(py_str)
        .unwrap_or_default();
    println!("xrm-integrity {mode}: {path}");
    let portfolio = report.get("portfolio").cloned().unwrap_or(Value::Null);
    let rows = portfolio.get("rows").cloned().unwrap_or(Value::Null);
    println!(
        "  portfolio  accounts={} contacts={} leads={} portfolios={}",
        rows.get("accounts").map(py_str).unwrap_or_default(),
        rows.get("contacts").map(py_str).unwrap_or_default(),
        rows.get("leads").map(py_str).unwrap_or_default(),
        rows.get("portfolio_rows").map(py_str).unwrap_or_default()
    );
    let categories = portfolio.get("categories").cloned().unwrap_or(Value::Null);
    let mut used_parts: Vec<String> = Vec::new();
    for slug in CANONICAL_CATEGORIES {
        if let Some(counts) = categories.get(slug) {
            let mut total = 0i64;
            if let Some(map) = counts.as_object() {
                for value in map.values() {
                    total += int_from_value(Some(value));
                }
            }
            if total > 0 {
                used_parts.push(format!("{slug}={total}"));
            }
        }
    }
    if !used_parts.is_empty() {
        println!("             {}", used_parts.join(", "));
    }
    let pipelines = report.get("pipelines").cloned().unwrap_or(Value::Null);
    if matches!(pipelines.get("present"), Some(Value::Bool(true))) {
        let count = pipelines.get("rows").cloned().unwrap_or(Value::Null);
        println!(
            "  pipelines  pipelines={} stages={} deals={}",
            count.get("pipelines").map(py_str).unwrap_or_default(),
            count.get("pipeline_stages").map(py_str).unwrap_or_default(),
            count.get("deals").map(py_str).unwrap_or_default()
        );
    } else {
        println!("  pipelines  not present in this target (stage checks skipped)");
    }
    let totals = report.get("totals").cloned().unwrap_or(Value::Null);
    println!(
        "  totals     violations={} repairs={} unrepairable={}",
        totals.get("violations").map(py_str).unwrap_or_default(),
        totals.get("repairs").map(py_str).unwrap_or_default(),
        totals.get("unrepairable").map(py_str).unwrap_or_default()
    );
    let mut manual: Vec<Value> = Vec::new();
    if let Some(Value::Array(items)) = portfolio.get("unrepairable") {
        manual.extend(items.iter().cloned());
    }
    if let Some(Value::Array(items)) = pipelines.get("unrepairable") {
        manual.extend(items.iter().cloned());
    }
    for issue in manual {
        let code = issue.get("code").map(py_str).unwrap_or_default();
        let table = issue.get("table").map(py_str).unwrap_or_default();
        let id = issue.get("id").map(py_str).unwrap_or_default();
        let detail = match issue.get("detail") {
            Some(value) => py_str(value),
            None => String::new(),
        };
        println!("    manual   {code}: {table} {id} {detail}");
    }
    let repairs_total = int_from_value(totals.get("repairs"));
    if dry_run && repairs_total > 0 {
        println!("  target not written (use --apply to persist the repair plan)");
    }
}

pub fn main_cli(argv: &[String]) -> i32 {
    let mut target = std::env::var("XRM_TARGET_DB").unwrap_or_else(|_| "xrm_target.db".to_string());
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
                println!("usage: validate_integrity [--target FILE] [--dry-run | --apply] [--json]");
                std::process::exit(0);
            }
            other => Err(format!("unrecognized arguments: {other}")),
        };
        if let Err(message) = parsed {
            eprintln!("validate_integrity: error: {message}");
            return 2;
        }
        index += 1;
    }
    if dry_run_flag && apply {
        eprintln!("validate_integrity: error: argument --apply: not allowed with argument --dry-run");
        return 2;
    }
    let report = match run(&target, !apply) {
        Ok(report) => report,
        Err(message) => {
            eprintln!("xrm-integrity: {message}");
            return 2;
        }
    };
    if json {
        println!("{}", json_dumps_indent(&report, 2, true, true));
    } else {
        print_report(&report);
    }
    let unrepairable = report
        .get("totals")
        .and_then(|value| value.get("unrepairable"))
        .map(|value| int_from_value(Some(value)))
        .unwrap_or(0);
    if unrepairable > 0 { 1 } else { 0 }
}

pub fn _unused() {
    let _ = LEAD_CATEGORY;
    let _ = Insert { values: Row::new(), codes: Vec::new() };
    let _ = Update { id: String::new(), values: Row::new() };
}
