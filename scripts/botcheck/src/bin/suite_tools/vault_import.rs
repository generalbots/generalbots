//! Import legacy Vault credential metadata (#3321), port of
//! scripts/vault/import_credentials.py. Dry run unless --apply.

use serde_json::{json, Map, Value};
use std::env;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub(crate) const DEFAULT_ENDPOINT: &str = "http://localhost:8080/api/vault/import";
pub(crate) const ALLOWED_STATUSES: [&str; 3] = ["active", "archived", "expired"];
const METADATA_FIELDS: [&str; 12] = [
    "name",
    "category",
    "environment",
    "username",
    "url",
    "notes",
    "status",
    "expires_at",
    "last_rotated_at",
    "tags",
    "metadata",
    "vault_path",
];
const SECRET_FIELDS: [&str; 11] = [
    "secret",
    "password",
    "passwd",
    "api_key",
    "apikey",
    "secret_value",
    "private_key",
    "client_secret",
    "access_key",
    "token",
    "value",
];

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn default_fixture() -> PathBuf {
    repo_root().join("scripts/vault/fixtures/sample_credentials.jsonl")
}

fn py_string(value: &Value) -> String {
    match value {
        Value::Null => "None".to_string(),
        Value::Bool(true) => "True".to_string(),
        Value::Bool(false) => "False".to_string(),
        Value::Number(number) => number.to_string(),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

fn py_truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::Number(number) => number.as_f64().map_or(false, |n| n != 0.0),
        Value::String(text) => !text.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Object(map) => !map.is_empty(),
    }
}

pub(crate) fn normalize_status(value: &Value) -> String {
    let raw = if py_truthy(value) {
        py_string(value)
    } else {
        "active".to_string()
    };
    let text = raw.trim().to_ascii_lowercase();
    if ALLOWED_STATUSES.contains(&text.as_str()) {
        text
    } else {
        "active".to_string()
    }
}

pub(crate) fn sanitize_metadata(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut out = Map::new();
            for (key, item) in map {
                if !SECRET_FIELDS.contains(&key.trim().to_ascii_lowercase().as_str()) {
                    out.insert(key.clone(), sanitize_metadata(item));
                }
            }
            Value::Object(out)
        }
        Value::Array(items) => Value::Array(items.iter().map(sanitize_metadata).collect()),
        other => other.clone(),
    }
}

pub(crate) fn sanitize_item(row: &Value) -> Option<Value> {
    let object = row.as_object()?;
    let raw_name = match object.get("name") {
        Some(value) if py_truthy(value) => py_string(value),
        _ => String::new(),
    };
    let name = raw_name.trim();
    if name.is_empty() {
        return None;
    }
    let mut item = Map::new();
    item.insert(
        "name".into(),
        Value::String(name.chars().take(200).collect()),
    );
    for field in METADATA_FIELDS.iter().skip(1) {
        if !object.contains_key(*field) || SECRET_FIELDS.contains(field) {
            continue;
        }
        let mut value = object.get(*field).cloned().unwrap_or(Value::Null);
        if *field == "status" {
            value = Value::String(normalize_status(&value));
        }
        if matches!(
            *field,
            "category" | "environment" | "username" | "url" | "notes" | "vault_path"
        ) {
            if value.is_null() {
                continue;
            }
            let text = py_string(&value).trim().to_string();
            if text.is_empty() {
                continue;
            }
            value = Value::String(text);
        }
        if *field == "tags" {
            let Some(tags) = value.as_array() else {
                continue;
            };
            let cleaned: Vec<Value> = tags
                .iter()
                .map(|tag| py_string(tag).trim().to_string())
                .filter(|tag| !tag.is_empty())
                .map(Value::String)
                .collect();
            if cleaned.is_empty() {
                continue;
            }
            value = Value::Array(cleaned);
        }
        if *field == "metadata" {
            if !value.is_object() {
                continue;
            }
            value = sanitize_metadata(&value);
        }
        item.insert((*field).to_string(), value);
    }
    Some(Value::Object(item))
}

pub(crate) fn parse_jsonl_text(text: &str) -> Result<Vec<Value>, String> {
    let mut items = Vec::new();
    for (index, raw_line) in text.split('\n').enumerate() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let number = index + 1;
        let row: Value = serde_json::from_str(line)
            .map_err(|error| format!("line {number}: invalid JSON: {error}"))?;
        if let Some(item) = sanitize_item(&row) {
            items.push(item);
        }
    }
    Ok(items)
}

pub(crate) fn parse_jsonl(path: &Path) -> Result<Vec<Value>, String> {
    let text = fs::read_to_string(path).map_err(|error| error.to_string())?;
    parse_jsonl_text(&text)
}

pub(crate) fn build_payload(items: &[Value]) -> Value {
    let clean: Vec<Value> = items.iter().filter_map(sanitize_item).collect();
    json!({"items": clean})
}

pub(crate) fn batches(items: &[Value], size: i64) -> Result<Vec<Vec<Value>>, String> {
    if size < 1 {
        return Err("batch size must be at least 1".into());
    }
    Ok(items
        .chunks(size as usize)
        .map(|chunk| chunk.to_vec())
        .collect())
}

fn parse_authority(authority: &str) -> Result<(String, u16), String> {
    match authority.rsplit_once(':') {
        Some((host, port)) => Ok((
            host.to_string(),
            port.parse::<u16>()
                .map_err(|_| format!("invalid port in {authority}"))?,
        )),
        None => Ok((authority.to_string(), 80)),
    }
}

pub(crate) fn post_batch(
    endpoint: &str,
    payload: &Value,
    cookie: &str,
    csrf: &str,
    timeout: f64,
) -> Result<Map<String, Value>, String> {
    let rest = endpoint
        .strip_prefix("http://")
        .ok_or_else(|| "request failed: unsupported URL scheme or malformed URL".to_string())?;
    let (authority, path) = match rest.find('/') {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, "/"),
    };
    let (host, port) = parse_authority(authority)?;
    let mut stream = TcpStream::connect((host.as_str(), port))
        .map_err(|error| format!("request failed: {error}"))?;
    let seconds = if timeout.is_finite() && timeout > 0.0 {
        timeout
    } else {
        30.0
    };
    let duration = Some(Duration::from_secs_f64(seconds));
    stream
        .set_read_timeout(duration)
        .map_err(|error| format!("request failed: {error}"))?;
    stream
        .set_write_timeout(duration)
        .map_err(|error| format!("request failed: {error}"))?;
    let body = serde_json::to_string(payload).map_err(|error| format!("request failed: {error}"))?;
    let mut request = format!(
        "POST {path} HTTP/1.1\r\nHost: {authority}\r\nContent-Type: application/json\r\nAccept: application/json\r\n"
    );
    if !cookie.is_empty() {
        request.push_str(&format!("Cookie: {cookie}\r\n"));
    }
    if !csrf.is_empty() {
        request.push_str(&format!("X-CSRF-Token: {csrf}\r\n"));
    }
    request.push_str(&format!(
        "Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    ));
    stream
        .write_all(request.as_bytes())
        .map_err(|error| format!("request failed: {error}"))?;
    stream
        .flush()
        .map_err(|error| format!("request failed: {error}"))?;
    let mut raw = Vec::new();
    stream
        .read_to_end(&mut raw)
        .map_err(|error| format!("request failed: {error}"))?;
    let text = String::from_utf8_lossy(&raw);
    let Some((head, response_body)) = text.split_once("\r\n\r\n") else {
        return Err("request failed: invalid HTTP response".into());
    };
    let status = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .ok_or_else(|| "request failed: invalid HTTP status".to_string())?;
    if status >= 400 {
        return Err(format!("HTTP {status}: {response_body}"));
    }
    let decoded = if response_body.trim().is_empty() {
        "{}"
    } else {
        response_body
    };
    let parsed: Value =
        serde_json::from_str(decoded).map_err(|error| format!("request failed: {error}"))?;
    Ok(parsed.as_object().cloned().unwrap_or_default())
}

fn py_int(value: Option<&Value>) -> Result<i64, String> {
    match value {
        None | Some(Value::Null) => Ok(0),
        Some(Value::Bool(flag)) => Ok(if *flag { 1 } else { 0 }),
        Some(Value::Number(number)) => number
            .as_i64()
            .or_else(|| number.as_f64().map(|n| n as i64))
            .ok_or_else(|| "invalid integer".to_string()),
        Some(Value::String(text)) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                Ok(0)
            } else {
                trimmed
                    .parse::<i64>()
                    .map_err(|_| format!("invalid literal for int(): '{text}'"))
            }
        }
        Some(other) => Err(format!("invalid integer value: {other}")),
    }
}

pub(crate) fn run_with(
    items: &[Value],
    endpoint: &str,
    cookie: &str,
    csrf: &str,
    batch_size: i64,
    apply: bool,
    timeout: f64,
    post: &mut dyn FnMut(&str, &Value, &str, &str, f64) -> Result<Map<String, Value>, String>,
) -> Result<Map<String, Value>, String> {
    let payload = build_payload(items);
    let payload_items: Vec<Value> = payload
        .get("items")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if !apply {
        let mut result = Map::new();
        result.insert("inserted".into(), json!(0));
        result.insert("updated".into(), json!(0));
        result.insert("skipped".into(), json!(0));
        result.insert("planned".into(), json!(payload_items.len()));
        result.insert("applied".into(), json!(false));
        return Ok(result);
    }
    let mut totals = Map::new();
    totals.insert("inserted".into(), json!(0i64));
    totals.insert("updated".into(), json!(0i64));
    totals.insert("skipped".into(), json!(0i64));
    totals.insert("planned".into(), json!(payload_items.len()));
    totals.insert("applied".into(), json!(true));
    let batch_list = batches(&payload_items, batch_size)?;
    for batch in batch_list {
        let batch_payload = json!({"items": batch});
        let result = post(endpoint, &batch_payload, cookie, csrf, timeout)?;
        for key in ["inserted", "updated", "skipped"] {
            let delta = py_int(result.get(key))?;
            let current = py_int(totals.get(key))?;
            totals.insert(key.to_string(), json!(current + delta));
        }
    }
    Ok(totals)
}

pub(crate) fn run(
    items: &[Value],
    endpoint: &str,
    cookie: &str,
    csrf: &str,
    batch_size: i64,
    apply: bool,
    timeout: f64,
) -> Result<Map<String, Value>, String> {
    run_with(
        items,
        endpoint,
        cookie,
        csrf,
        batch_size,
        apply,
        timeout,
        &mut |url, payload, cookie, csrf, timeout| {
            post_batch(url, payload, cookie, csrf, timeout)
        },
    )
}

struct Args {
    file: PathBuf,
    endpoint: String,
    cookie: String,
    csrf: String,
    batch_size: i64,
    timeout: f64,
    apply: bool,
}

fn parse_args(raw: &[String]) -> Result<Result<Args, i32>, String> {
    let mut args = Args {
        file: default_fixture(),
        endpoint: DEFAULT_ENDPOINT.into(),
        cookie: String::new(),
        csrf: String::new(),
        batch_size: 100,
        timeout: 30.0,
        apply: false,
    };
    let mut index = 0usize;
    while index < raw.len() {
        let arg = raw[index].as_str();
        let (name, inline) = match arg.split_once('=') {
            Some((name, value)) => (name, Some(value.to_string())),
            None => (arg, None),
        };
        let need_value = |index: &mut usize| -> Result<String, String> {
            match inline.clone() {
                Some(value) => Ok(value),
                None => {
                    *index += 1;
                    raw.get(*index)
                        .cloned()
                        .ok_or_else(|| format!("argument {name}: expected one argument"))
                }
            }
        };
        match name {
            "-h" | "--help" => return Ok(Err(0)),
            "--file" => args.file = PathBuf::from(need_value(&mut index)?),
            "--endpoint" => args.endpoint = need_value(&mut index)?,
            "--cookie" => args.cookie = need_value(&mut index)?,
            "--csrf" => args.csrf = need_value(&mut index)?,
            "--batch-size" => {
                let value = need_value(&mut index)?;
                args.batch_size = value
                    .parse::<i64>()
                    .map_err(|_| format!("argument --batch-size: invalid int value: {value}"))?;
            }
            "--timeout" => {
                let value = need_value(&mut index)?;
                args.timeout = value
                    .parse::<f64>()
                    .map_err(|_| format!("argument --timeout: invalid float value: {value}"))?;
            }
            "--apply" => {
                if inline.is_some() {
                    return Err("argument --apply: ignored explicit argument".into());
                }
                args.apply = true;
            }
            other => return Err(format!("unrecognized arguments: {other}")),
        }
        index += 1;
    }
    Ok(Ok(args))
}

pub(crate) fn run_cli(raw: &[String]) -> i32 {
    if raw.iter().any(|arg| arg == "-h" || arg == "--help") {
        println!("usage: import_credentials [--file FILE] [--endpoint ENDPOINT] [--cookie COOKIE] [--csrf CSRF] [--batch-size N] [--timeout SECONDS] [--apply]");
        return 0;
    }
    let args = match parse_args(raw) {
        Ok(Ok(args)) => args,
        Ok(Err(code)) => return code,
        Err(message) => {
            eprintln!("import_credentials.py: error: {message}");
            return 2;
        }
    };
    let outcome = (|| -> Result<(Map<String, Value>, bool), String> {
        let items = parse_jsonl(&args.file)?;
        let totals = run(
            &items,
            &args.endpoint,
            &args.cookie,
            &args.csrf,
            args.batch_size,
            args.apply,
            args.timeout,
        )?;
        Ok((totals, args.apply))
    })();
    let (totals, apply) = match outcome {
        Ok(values) => values,
        Err(error) => {
            eprintln!("vault import failed: {error}");
            return 1;
        }
    };
    if apply {
        let inserted = totals.get("inserted").map(py_string).unwrap_or_else(|| "0".into());
        let updated = totals.get("updated").map(py_string).unwrap_or_else(|| "0".into());
        let skipped = totals.get("skipped").map(py_string).unwrap_or_else(|| "0".into());
        println!("inserted={inserted} updated={updated} skipped={skipped}");
    } else {
        let planned = totals.get("planned").map(py_string).unwrap_or_else(|| "0".into());
        println!("dry-run: {planned} metadata items ready; pass --apply to send");
    }
    0
}

pub(crate) fn run_command(args: &[String]) -> i32 {
    run_cli(args)
}

pub(crate) fn fixture_path() -> PathBuf {
    default_fixture()
}

pub(crate) fn run_test_mode() -> i32 {
    let items = match parse_jsonl(&fixture_path()) {
        Ok(items) => items,
        Err(error) => {
            eprintln!("test_vault_import_credentials: FAIL ({error})");
            return 1;
        }
    };
    if items.len() != 20 {
        eprintln!(
            "test_vault_import_credentials: FAIL (fixture count {})",
            items.len()
        );
        return 1;
    }
    let payload = build_payload(&items);
    let serialized = serde_json::to_string(&payload).unwrap_or_default();
    for forbidden in ["password", "api_key", "secret", "secret_value"] {
        if serialized.contains(&format!("\"{forbidden}\"")) {
            eprintln!("test_vault_import_credentials: FAIL (secret key {forbidden})");
            return 1;
        }
    }
    if normalize_status(&json!("deleted")) != "active"
        || parse_jsonl_text("not-json").is_ok()
        || batches(&items, 0).is_ok()
    {
        eprintln!("test_vault_import_credentials: FAIL");
        return 1;
    }
    println!("test_vault_import_credentials: PASS (10 tests)");
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_mapping_preserves_known_states() {
        assert_eq!(normalize_status(&json!("Active")), "active");
        assert_eq!(normalize_status(&json!(" archived ")), "archived");
        assert_eq!(normalize_status(&json!("expired")), "expired");
        assert_eq!(normalize_status(&json!("deleted")), "active");
        assert_eq!(normalize_status(&Value::Null), "active");
    }

    #[test]
    fn sanitize_strips_secret_fields_and_blank_names() {
        let row = json!({
            "name": "Example", "category": "llm", "status": "ARCHIVED",
            "password": "synthetic", "api_key": "synthetic",
            "secret": {"password": "synthetic"},
            "metadata": {"provider": "example"}
        });
        let clean = sanitize_item(&row).unwrap_or(Value::Null);
        assert_eq!(clean["status"], json!("archived"));
        assert!(clean.get("password").is_none());
        assert!(clean.get("api_key").is_none());
        assert!(clean.get("secret").is_none());
        assert_eq!(clean["metadata"], json!({"provider": "example"}));
        assert!(sanitize_item(&json!({"name": "  "})).is_none());
    }

    #[test]
    fn nested_metadata_secrets_are_stripped() {
        let row = json!({
            "name": "Example",
            "metadata": {"provider": "example", "auth": {"password": "synthetic", "token": "synthetic"}}
        });
        let clean = sanitize_item(&row).unwrap_or(Value::Null);
        assert_eq!(
            clean["metadata"],
            json!({"provider": "example", "auth": {}})
        );
    }

    #[test]
    fn batches_reject_invalid_size() {
        let items = vec![json!({"name": "Example"})];
        assert!(batches(&items, 0).is_err());
    }

    #[test]
    fn invalid_json_line_is_reported() {
        assert!(parse_jsonl_text("{\"name\": \"Example\"}\nnot-json\n").is_err());
    }
}
