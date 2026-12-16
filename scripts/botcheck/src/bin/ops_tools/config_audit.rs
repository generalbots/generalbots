use super::util::{normalize_long_equals, py_dumps_compact, py_repr_value};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashSet};
use std::fs;

const VALID: [&str; 4] = ["complete", "failed", "pending", "unknown"];

fn load_rows(path: &std::path::Path) -> Result<Vec<Value>, String> {
    let text = fs::read_to_string(path).map_err(|e| {
        format!(
            "cannot read {}: {}",
            path.display(),
            e
        )
    })?;
    let value: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let value = match value {
        Value::Object(mut obj) => obj.remove("bots").unwrap_or(Value::Null),
        other => other,
    };
    let rows = match value {
        Value::Array(rows) if !rows.is_empty() => rows,
        _ => {
            return Err("inventory must contain a non-empty JSON array of bots".to_string())
        }
    };
    if rows.iter().any(|row| !row.is_object()) {
        return Err("every inventory row must be an object".to_string());
    }
    Ok(rows)
}

fn audit(rows: &[Value]) -> Value {
    let mut seen: HashSet<String> = HashSet::new();
    let mut counts: BTreeMap<&str, i64> = BTreeMap::new();
    for state in VALID {
        counts.insert(state, 0);
    }
    let mut errors: Vec<String> = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        let number = index + 1;
        let bot_id_value = row.get("bot_id");
        let bot_id = match bot_id_value.and_then(Value::as_str) {
            Some(text) if !text.trim().is_empty() => text.trim().to_string(),
            _ => {
                errors.push(format!("row {}: missing bot_id", number));
                continue;
            }
        };
        if seen.contains(&bot_id) {
            errors.push(format!(
                "row {}: duplicate bot_id {}",
                number, bot_id
            ));
            continue;
        }
        seen.insert(bot_id.clone());
        let raw = match row.get("status") {
            Some(value) => value.clone(),
            None => row
                .get("config_csv_import_status")
                .cloned()
                .unwrap_or(Value::Null),
        };
        let status = match &raw {
            Value::String(text) => text.trim().to_lowercase(),
            _ => "unknown".to_string(),
        };
        if !VALID.contains(&status.as_str()) {
            errors.push(format!(
                "row {} ({}): invalid status {}",
                number,
                bot_id,
                py_repr_value(&raw)
            ));
            if let Some(count) = counts.get_mut("unknown") {
                *count += 1;
            }
        } else if let Some(count) = counts.get_mut(status.as_str()) {
            *count += 1;
        }
    }
    let ready = errors.is_empty()
        && counts.get("complete").copied().unwrap_or(0) == rows.len() as i64;
    let mut counts_map = Map::new();
    for (key, value) in counts {
        counts_map.insert(key.to_string(), Value::from(value));
    }
    let errors_values: Vec<Value> = errors.iter().map(|e| Value::String(e.clone())).collect();
    json!({
        "claim_ready": ready,
        "unverified": !ready,
        "bot_count": rows.len(),
        "counts": Value::Object(counts_map),
        "errors": errors_values,
    })
}

fn self_test() -> i32 {
    let checks = [
        audit(&[json!({"bot_id": "a", "status": "complete"})])
            .get("claim_ready")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        !audit(&[json!({"bot_id": "a", "status": "pending"})])
            .get("claim_ready")
            .and_then(Value::as_bool)
            .unwrap_or(true),
        !audit(&[
            json!({"bot_id": "a", "status": "complete"}),
            json!({"bot_id": "a", "status": "complete"}),
        ])
        .get("claim_ready")
        .and_then(Value::as_bool)
        .unwrap_or(true),
        !audit(&[json!({"bot_id": "a", "status": "bogus"})])
            .get("claim_ready")
            .and_then(Value::as_bool)
            .unwrap_or(true),
    ];
    if checks.iter().any(|ok| !ok) {
        eprintln!("audit_config_csv_migration self-test failed");
        return 1;
    }
    0
}

pub fn audit_config_csv_migration_main(raw_args: Vec<String>) -> i32 {
    if raw_args.len() == 1 && raw_args[0] == "--self-test" {
        let code = self_test();
        if code == 0 {
            println!("RESULT: ok");
        }
        return code;
    }
    let args = normalize_long_equals(raw_args);
    let mut inventory: Option<String> = None;
    let mut json_output = false;
    let mut i = 0usize;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--json" => json_output = true,
            _ if arg.starts_with('-') => {
                eprintln!(
                    "audit_config_csv_migration.py: error: unrecognized arguments: {}",
                    arg
                );
                return 2;
            }
            _ => {
                if inventory.is_some() {
                    eprintln!(
                        "audit_config_csv_migration.py: error: unrecognized arguments: {}",
                        arg
                    );
                    return 2;
                }
                inventory = Some(arg.to_string());
            }
        }
        i += 1;
    }
    let inventory = match inventory {
        Some(path) => path,
        None => {
            eprintln!(
                "audit_config_csv_migration.py: error: the following arguments are required: inventory"
            );
            return 2;
        }
    };
    let report = match load_rows(std::path::Path::new(&inventory)) {
        Ok(rows) => audit(&rows),
        Err(error) => json!({
            "claim_ready": false,
            "unverified": true,
            "errors": [error],
        }),
    };
    let ready = report
        .get("claim_ready")
        .map(|v| v.as_bool().unwrap_or(false))
        .unwrap_or(false);
    if json_output {
        println!("{}", py_dumps_compact(&report));
    } else {
        let verdict = if ready { "READY" } else { "UNVERIFIED" };
        println!("config.csv fleet audit: {}", verdict);
        println!("{}", serde_json::to_string_pretty(&report).unwrap_or_default());
    }
    if ready { 0 } else { 2 }
}
