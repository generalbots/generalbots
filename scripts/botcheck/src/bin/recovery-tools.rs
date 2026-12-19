//! Rust port of the recovery, restore-drill and rollback-ledger tools.
//!
//! Subcommands mirror the Python script stems:
//!   recovery-common, recovery-contract, recovery-exercise, recovery-exercise-eval,
//!   recovery-exercise-report, recovery-exercise-schema,
//!   recovery-exercise-timeline-selftest, recovery-fixture, recovery-objectives,
//!   restore-drill-checks, restore-drill-credentials, publish-rollback-ledgers.
//! Underscore spellings are accepted as aliases.

use regex::Regex;
use serde_json::{json, Map, Value};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::env;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn default_objectives_path() -> PathBuf {
    repo_root().join("ops/recovery-objectives.yaml")
}

// ---------------------------------------------------------------------------
// Minimal ISO-8601 instant handling (UTC microseconds since the Unix epoch).
// ---------------------------------------------------------------------------
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Moment {
    micros: i64,
}

impl Moment {
    fn seconds_since(&self, earlier: &Moment) -> f64 {
        (self.micros - earlier.micros) as f64 / 1_000_000.0
    }
}

fn is_leap(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap(year) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y / 400 } else { (y - 399) / 400 };
    let yoe = y - era * 400;
    let mp = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z2 = z + 719468;
    let era = if z2 >= 0 { z2 / 146097 } else { (z2 - 146096) / 146097 };
    let doe = z2 - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn parse_digits(text: &str) -> Option<i64> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse::<i64>().ok()
}

fn parse_iso_ts(input: &str, require_tz: bool) -> Result<Moment, String> {
    if !input.is_ascii() {
        return Err("invalid isoformat string".to_string());
    }
    let bytes = input.as_bytes();
    if bytes.len() < 10 {
        return Err("invalid isoformat string".to_string());
    }
    let year = parse_digits(&input[0..4]).ok_or_else(|| "invalid isoformat string".to_string())?;
    if bytes.get(4) != Some(&b'-') || bytes.get(7) != Some(&b'-') {
        return Err("invalid isoformat string".to_string());
    }
    let month = parse_digits(&input[5..7]).ok_or_else(|| "invalid isoformat string".to_string())?;
    let day = parse_digits(&input[8..10]).ok_or_else(|| "invalid isoformat string".to_string())?;
    if month < 1 || month > 12 || day < 1 || day > days_in_month(year, month) {
        return Err("invalid isoformat string".to_string());
    }
    let mut pos = 10usize;
    let mut hour = 0i64;
    let mut minute = 0i64;
    let mut second = 0i64;
    let mut micros = 0i64;
    let mut tz_offset: Option<i64> = None;
    if pos < bytes.len() {
        let sep = bytes[pos];
        if sep != b'T' && sep != b't' && sep != b' ' {
            return Err("invalid isoformat string".to_string());
        }
        pos += 1;
        if pos + 5 > bytes.len() || bytes.get(pos + 2) != Some(&b':') {
            return Err("invalid isoformat string".to_string());
        }
        hour = parse_digits(&input[pos..pos + 2]).ok_or_else(|| "invalid isoformat string".to_string())?;
        minute = parse_digits(&input[pos + 3..pos + 5]).ok_or_else(|| "invalid isoformat string".to_string())?;
        pos += 5;
        if pos < bytes.len() && bytes[pos] == b':' {
            if pos + 3 > bytes.len() {
                return Err("invalid isoformat string".to_string());
            }
            second = parse_digits(&input[pos + 1..pos + 3]).ok_or_else(|| "invalid isoformat string".to_string())?;
            pos += 3;
            if pos < bytes.len() && (bytes[pos] == b'.' || bytes[pos] == b',') {
                pos += 1;
                let start = pos;
                while pos < bytes.len() && bytes[pos].is_ascii_digit() {
                    pos += 1;
                }
                let frac = &input[start..pos];
                if frac.is_empty() {
                    return Err("invalid isoformat string".to_string());
                }
                let mut padded = frac.chars().take(6).collect::<String>();
                while padded.len() < 6 {
                    padded.push('0');
                }
                micros = parse_digits(&padded).ok_or_else(|| "invalid isoformat string".to_string())?;
            }
        }
        if hour > 23 || minute > 59 || second > 59 {
            return Err("invalid isoformat string".to_string());
        }
        if pos < bytes.len() {
            match bytes[pos] {
                b'Z' | b'z' => {
                    tz_offset = Some(0);
                    pos += 1;
                }
                b'+' | b'-' => {
                    let sign = if bytes[pos] == b'-' { -1 } else { 1 };
                    pos += 1;
                    let rest = &input[pos..];
                    let tz = if rest.len() >= 5 && rest.as_bytes().get(2) == Some(&b':') {
                        let h = parse_digits(&rest[0..2]).ok_or_else(|| "invalid timezone".to_string())?;
                        let m = parse_digits(&rest[3..5]).ok_or_else(|| "invalid timezone".to_string())?;
                        pos += 5;
                        h * 3600 + m * 60
                    } else if rest.len() >= 4 && rest.as_bytes().get(2) != Some(&b':') {
                        let h = parse_digits(&rest[0..2]).ok_or_else(|| "invalid timezone".to_string())?;
                        let m = parse_digits(&rest[2..4]).ok_or_else(|| "invalid timezone".to_string())?;
                        pos += 4;
                        h * 3600 + m * 60
                    } else if rest.len() >= 2 {
                        let h = parse_digits(&rest[0..2]).ok_or_else(|| "invalid timezone".to_string())?;
                        pos += 2;
                        h * 3600
                    } else {
                        return Err("invalid timezone".to_string());
                    };
                    let hours = tz / 3600;
                    let mins = (tz % 3600) / 60;
                    if hours >= 24 || mins >= 60 {
                        return Err("invalid timezone".to_string());
                    }
                    tz_offset = Some(sign * tz);
                }
                _ => return Err("invalid isoformat string".to_string()),
            }
        }
        if pos != bytes.len() {
            return Err("invalid isoformat string".to_string());
        }
    }
    if require_tz && tz_offset.is_none() {
        return Err("timezone required".to_string());
    }
    let offset = tz_offset.unwrap_or(0);
    let days = days_from_civil(year, month, day);
    let secs = days * 86400 + hour * 3600 + minute * 60 + second - offset;
    Ok(Moment { micros: secs * 1_000_000 + micros })
}

fn format_iso_utc(moment: Moment, use_z: bool) -> String {
    let total_secs = moment.micros.div_euclid(1_000_000);
    let micros = moment.micros.rem_euclid(1_000_000);
    let days = total_secs.div_euclid(86400);
    let sod = total_secs.rem_euclid(86400);
    let (year, month, day) = civil_from_days(days);
    let hour = sod / 3600;
    let minute = (sod % 3600) / 60;
    let second = sod % 60;
    let mut out = format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}", year, month, day, hour, minute, second);
    if micros != 0 {
        out.push_str(&format!(".{:06}", micros));
    }
    if use_z {
        out.push('Z');
    } else {
        out.push_str("+00:00");
    }
    out
}

fn now_utc() -> Moment {
    let dur = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    Moment { micros: dur.as_micros().min(i64::MAX as u128) as i64 }
}

// ---------------------------------------------------------------------------
// Python-like JSON helpers.
// ---------------------------------------------------------------------------
fn py_truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map_or(false, |f| f != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

fn py_repr_string(text: &str) -> String {
    let mut out = String::from("'");
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\'' => out.push_str("\\'"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('\'');
    out
}

fn py_display(value: &Value) -> String {
    match value {
        Value::Null => "None".to_string(),
        Value::Bool(b) => if *b { "True" } else { "False" }.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => s.clone(),
        Value::Array(items) => {
            let parts: Vec<String> = items.iter().map(py_repr_json).collect();
            format!("[{}]", parts.join(", "))
        }
        Value::Object(map) => {
            let parts: Vec<String> = map
                .iter()
                .map(|(k, v)| format!("{}: {}", py_repr_string(k), py_repr_json(v)))
                .collect();
            format!("{{{}}}", parts.join(", "))
        }
    }
}

fn py_repr_json(value: &Value) -> String {
    match value {
        Value::String(s) => py_repr_string(s),
        other => py_display(other),
    }
}

fn py_eq(a: &Value, b: &Value) -> bool {
    if let (Some(x), Some(y)) = (a.as_f64(), b.as_f64()) {
        if a.is_number() && b.is_number() {
            return x == y;
        }
    }
    if a.is_boolean() || b.is_boolean() {
        let num = |v: &Value| -> Option<f64> {
            if let Some(b) = v.as_bool() {
                Some(if b { 1.0 } else { 0.0 })
            } else {
                v.as_f64()
            }
        };
        if let (Some(x), Some(y)) = (num(a), num(b)) {
            return x == y;
        }
    }
    a == b
}

fn get_field<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    value.as_object().and_then(|map| map.get(key))
}

fn get_str(value: &Value, key: &str) -> Option<String> {
    get_field(value, key).and_then(Value::as_str).map(str::to_string)
}

fn get_or_null(value: &Value, key: &str) -> Value {
    get_field(value, key).cloned().unwrap_or(Value::Null)
}

fn set_key(value: &mut Value, key: &str, val: Value) {
    if let Some(map) = value.as_object_mut() {
        map.insert(key.to_string(), val);
    }
}

fn remove_key(value: &mut Value, key: &str) {
    if let Some(map) = value.as_object_mut() {
        map.remove(key);
    }
}

fn json_truthy_field(value: &Value, key: &str) -> bool {
    get_field(value, key).map(py_truthy).unwrap_or(false)
}

// ---------------------------------------------------------------------------
// Shared recovery model (scripts/recovery_common.py).
// ---------------------------------------------------------------------------
const REQUIRED_FIELDS: [&str; 6] = ["service", "endpoint", "probe", "healthy", "rto_minutes", "runbook"];
const OBJECTIVE_PREFIX: &str = "objective.";
const HEALTHY: &str = "healthy";
const DEGRADED: &str = "degraded";
const FAILED: &str = "failed";
const COMMON_DEPENDENCIES: [&str; 5] = ["postgres", "cache", "drive", "llm", "vault"];
const OPS_SERVICES: [&str; 4] = ["api", "database", "cache", "drive"];

#[derive(Clone, Debug)]
struct Objective {
    id: String,
    service: String,
    endpoint: String,
    probe: String,
    healthy: Vec<String>,
    degraded: Vec<String>,
    rto_minutes: i64,
    rpo_minutes: i64,
    rpo_policy: String,
    runbook: String,
    rehearsal: String,
    tier: i64,
}

impl Objective {
    fn rto_ms(&self) -> i64 {
        self.rto_minutes * 60_000
    }
    fn needs_authentication(&self) -> bool {
        self.endpoint.starts_with("/api/") && self.endpoint != "/api/health"
    }
}

#[derive(Clone, Debug)]
struct Observation {
    path: String,
    status: i64,
    body: String,
    elapsed_ms: f64,
    error: String,
    json: Value,
}

#[derive(Clone, Debug)]
struct Verdict {
    state: String,
    value: String,
    detail: String,
}

#[derive(Clone, Debug)]
struct ChecklistError(String);

impl std::fmt::Display for ChecklistError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

fn strip_yaml_comment(line: &str) -> String {
    let mut out = String::new();
    let mut quoted = false;
    let bytes = line.as_bytes();
    for (index, ch) in line.chars().enumerate() {
        if ch == '"' {
            quoted = !quoted;
        }
        if ch == '#' && !quoted && (index == 0 || bytes.get(index - 1).map_or(false, |b| *b == b' ' || *b == b'\t')) {
            break;
        }
        out.push(ch);
    }
    out.trim_end().to_string()
}

fn yaml_scalar(token: &str) -> Value {
    let token = token.trim();
    if token.len() >= 2 {
        let first = token.chars().next().unwrap_or(' ');
        let last = token.chars().last().unwrap_or(' ');
        if first == last && (first == '"' || first == '\'') {
            let inner: String = token.chars().skip(1).take(token.chars().count().saturating_sub(2)).collect();
            return Value::String(inner);
        }
    }
    let lowered = token.to_ascii_lowercase();
    if lowered == "true" {
        return Value::Bool(true);
    }
    if lowered == "false" {
        return Value::Bool(false);
    }
    if lowered == "null" || lowered == "~" || lowered.is_empty() {
        return Value::Null;
    }
    if token.starts_with('[') && token.ends_with(']') {
        let inner = token[1..token.len().saturating_sub(1)].trim();
        if inner.is_empty() {
            return Value::Array(Vec::new());
        }
        return Value::Array(inner.split(',').map(yaml_scalar).collect());
    }
    if let Ok(i) = token.parse::<i64>() {
        return Value::Number(i.into());
    }
    if let Ok(f) = token.parse::<f64>() {
        if let Some(n) = serde_json::Number::from_f64(f) {
            return Value::Number(n);
        }
    }
    Value::String(token.to_string())
}

fn parse_simple_yaml(text: &str) -> Result<Value, String> {
    let mut map = Map::new();
    for raw in text.lines() {
        if raw.trim().is_empty() || raw.trim_start().starts_with('#') {
            continue;
        }
        let stripped = strip_yaml_comment(raw);
        if stripped.trim().is_empty() {
            continue;
        }
        let content = stripped.trim();
        let (key, rest) = match content.split_once(':') {
            Some(pair) => pair,
            None => return Err(format!("expected 'key: value', got {:?}", content)),
        };
        let key = key.trim();
        let value = rest.trim();
        if value.is_empty() {
            map.insert(key.to_string(), Value::Null);
        } else {
            map.insert(key.to_string(), yaml_scalar(value));
        }
    }
    Ok(Value::Object(map))
}

fn csv_values(value: Option<&Value>) -> Vec<String> {
    match value {
        None | Some(Value::Null) => Vec::new(),
        Some(other) => {
            let text = py_display(other);
            text.split(',').map(|part| part.trim().to_string()).filter(|part| !part.is_empty()).collect()
        }
    }
}

fn int_from_value(value: &Value) -> Option<i64> {
    match value {
        Value::Number(n) => n.as_i64().or_else(|| {
            n.as_u64().and_then(|u| if u <= i64::MAX as u64 { Some(u as i64) } else { None })
        }).or_else(|| n.as_f64().and_then(|f| if f.is_finite() { Some(f.trunc() as i64) } else { None })),
        Value::Bool(b) => Some(if *b { 1 } else { 0 }),
        Value::String(s) => s.trim().parse::<i64>().ok(),
        _ => None,
    }
}

fn load_objectives(path: &Path) -> Result<Vec<Objective>, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("cannot read {}: {}", path.display(), e))?;
    let raw = parse_simple_yaml(&text)?;
    let raw_map = raw.as_object().ok_or_else(|| format!("{} must be a mapping at the top level", path.display()))?;
    let mut grouped: Vec<(String, Map<String, Value>)> = Vec::new();
    let mut index_by_id: HashMap<String, usize> = HashMap::new();
    for (key, value) in raw_map.iter() {
        if !key.starts_with(OBJECTIVE_PREFIX) {
            continue;
        }
        let parts: Vec<&str> = key.split('.').collect();
        if parts.len() != 3 {
            continue;
        }
        let identifier = parts[1].to_string();
        let field_name = parts[2].to_string();
        let idx = match index_by_id.get(&identifier) {
            Some(i) => *i,
            None => {
                let i = grouped.len();
                grouped.push((identifier.clone(), Map::new()));
                index_by_id.insert(identifier, i);
                i
            }
        };
        if let Some((_, fields)) = grouped.get_mut(idx) {
            fields.insert(field_name, value.clone());
        }
    }
    let mut objectives = Vec::new();
    for (identifier, fields) in grouped {
        let mut missing = Vec::new();
        for name in REQUIRED_FIELDS {
            if matches!(fields.get(name), None | Some(Value::Null)) || matches!(fields.get(name), Some(Value::String(s)) if s.is_empty()) {
                missing.push(name);
            }
        }
        if !missing.is_empty() {
            return Err(format!("objective {} is missing: {}", identifier, missing.join(", ")));
        }
        let parse_int_field = |name: &str, default: Option<i64>| -> Result<i64, String> {
            match fields.get(name) {
                Some(Value::Null) | None => match default {
                    Some(d) => Ok(d),
                    None => Err("missing".to_string()),
                },
                Some(Value::String(s)) if s.is_empty() => match default {
                    Some(d) => Ok(d),
                    None => Err("missing".to_string()),
                },
                Some(v) => int_from_value(v).ok_or_else(|| format!("invalid literal for int() with base 10: {}", py_repr_json(v))),
            }
        };
        let rto = parse_int_field("rto_minutes", None)
            .map_err(|e| format!("objective {} has a non-numeric deadline: {}", identifier, e))?;
        let rpo = parse_int_field("rpo_minutes", Some(0))
            .map_err(|e| format!("objective {} has a non-numeric deadline: {}", identifier, e))?;
        let tier = parse_int_field("tier", Some(2))
            .map_err(|e| format!("objective {} has a non-numeric deadline: {}", identifier, e))?;
        if rto <= 0 {
            return Err(format!("objective {} must declare a positive RTO", identifier));
        }
        if rpo < 0 {
            return Err(format!("objective {} must not declare a negative RPO", identifier));
        }
        let rpo_policy = match fields.get("rpo_policy") {
            Some(Value::Null) | None => {
                if rpo > 0 { "backup".to_string() } else { "not_applicable".to_string() }
            }
            Some(value) => {
                let text = match value {
                    Value::String(s) => s.trim().to_string(),
                    other => py_display(other).trim().to_string(),
                };
                if text.is_empty() {
                    if rpo > 0 { "backup".to_string() } else { "not_applicable".to_string() }
                } else {
                    text
                }
            }
        };
        match rpo_policy.as_str() {
            "not_applicable" | "zero_loss" => {
                if rpo != 0 {
                    return Err(format!(
                        "objective {} with rpo_policy {} must declare rpo_minutes: 0",
                        identifier, rpo_policy
                    ));
                }
            }
            "backup" => {
                if rpo <= 0 {
                    return Err(format!(
                        "objective {} with rpo_policy backup must declare a positive rpo_minutes",
                        identifier
                    ));
                }
            }
            other => {
                return Err(format!(
                    "objective {} has unknown rpo_policy {:?}",
                    identifier, other
                ));
            }
        }
        let field_str = |name: &str| -> String {
            fields.get(name).map(py_display).unwrap_or_else(|| "None".to_string())
        };
        let rehearsal = match fields.get("rehearsal") {
            Some(v) if py_truthy(v) => py_display(v),
            _ => String::new(),
        };
        let degraded = match fields.get("degraded") {
            Some(v) if py_truthy(v) => csv_values(Some(v)),
            _ => Vec::new(),
        };
        objectives.push(Objective {
            id: identifier,
            service: field_str("service"),
            endpoint: field_str("endpoint"),
            probe: field_str("probe"),
            healthy: csv_values(fields.get("healthy")),
            degraded,
            rto_minutes: rto,
            rpo_minutes: rpo,
            rpo_policy,
            runbook: field_str("runbook"),
            rehearsal,
            tier,
        });
    }
    if objectives.is_empty() {
        return Err(format!("{} declares no objective.<id>.* entries", path.display()));
    }
    Ok(objectives)
}

fn liveness_body(status: &str, reason: Option<&str>) -> Value {
    let mut body = json!({
        "status": status,
        "service": "botserver",
        "version": "0.0.0-fixture",
        "tls": {"enabled": false},
    });
    if let Some(r) = reason {
        if !r.is_empty() {
            set_key(&mut body, "reason", Value::String(r.to_string()));
        }
    }
    body
}

fn readiness_body(failing: &[String], vault: &str) -> Value {
    let failing_set: HashSet<&str> = failing.iter().map(String::as_str).collect();
    let mut dependencies = Map::new();
    for name in COMMON_DEPENDENCIES {
        let mut state = if failing_set.contains(name) { "fail" } else { "ok" };
        if name == "vault" {
            state = if failing_set.contains("vault") { "fail" } else { vault };
        }
        dependencies.insert(name.to_string(), json!({"status": state, "latency_ms": 3}));
    }
    let mut reasons: Vec<String> = Vec::new();
    if failing_set.contains("postgres") {
        reasons.push("postgres: probe failed".to_string());
    }
    if failing_set.contains("vault") || matches!(vault, "sealed" | "uninitialized" | "unreachable") {
        let label = if vault != "ok" { vault } else { "sealed" };
        reasons.push(format!("vault: {}", label));
    }
    let status = if failing_set.contains("postgres")
        || (failing_set.contains("vault") && matches!(vault, "sealed" | "uninitialized"))
    {
        "unavailable"
    } else if !failing.is_empty() || matches!(vault, "sealed" | "uninitialized" | "unreachable") {
        "degraded"
    } else {
        "ok"
    };
    json!({
        "status": status,
        "service": "botserver",
        "failing": failing,
        "reasons": reasons,
        "dependencies": Value::Object(dependencies),
    })
}

fn ops_status_body(database: bool, cache: bool) -> Value {
    json!({
        "status": if database { "operational" } else { "degraded" },
        "database": if database { "up" } else { "down" },
        "cache": if cache { "up" } else { "down" },
        "timestamp": "2026-12-13T00:00:00Z",
    })
}

fn ops_services_html(failing: &[String]) -> String {
    let failing_set: HashSet<&str> = failing.iter().map(String::as_str).collect();
    let mut out = String::new();
    for name in OPS_SERVICES {
        let healthy = !failing_set.contains(name);
        let css = if healthy { "healthy" } else { "unhealthy" };
        let label = if healthy { "Operational" } else { "Unreachable" };
        out.push_str(&format!(
            "<div class=\"service-row\" data-service=\"{}\"><span class=\"service-dot {}\"></span><span class=\"service-status {}\">{}</span></div>",
            name, css, css, label
        ));
    }
    out
}

fn parse_ops_services(html: &str) -> BTreeMap<String, String> {
    let mut services = BTreeMap::new();
    let pattern = r#"(?s)data-service="([^"]+)".*?service-status\s+(healthy|unhealthy)"#;
    let re = match Regex::new(pattern) {
        Ok(r) => r,
        Err(_) => return services,
    };
    for cap in re.captures_iter(html) {
        if let (Some(name), Some(state)) = (cap.get(1), cap.get(2)) {
            services.insert(name.as_str().to_string(), state.as_str().to_string());
        }
    }
    services
}

fn json_to_py_string(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        other => py_display(other),
    }
}

fn probe_value(body: &Value, probe: &str) -> String {
    if !body.is_object() {
        return String::new();
    }
    let mut current = body;
    for part in probe.split('.') {
        let next = match current.as_object().and_then(|m| m.get(part)) {
            Some(v) => v,
            None => return String::new(),
        };
        current = next;
    }
    if let Some(map) = current.as_object() {
        return map.get("status").map(json_to_py_string).unwrap_or_default();
    }
    json_to_py_string(current)
}

fn classify(objective: &Objective, observation: &Observation) -> Verdict {
    if !observation.error.is_empty() {
        return Verdict {
            state: FAILED.to_string(),
            value: observation.error.clone(),
            detail: "health endpoint unreachable".to_string(),
        };
    }
    if objective.probe == "services" {
        let services = parse_ops_services(&observation.body);
        if services.is_empty() {
            return Verdict {
                state: FAILED.to_string(),
                value: "no rows".to_string(),
                detail: "ops dashboard returned no data-service rows".to_string(),
            };
        }
        let unhealthy: Vec<String> = services
            .iter()
            .filter(|(_, state)| state.as_str() != "healthy")
            .map(|(name, _)| name.clone())
            .collect();
        if !unhealthy.is_empty() {
            return Verdict {
                state: FAILED.to_string(),
                value: unhealthy.join(","),
                detail: "ops dashboard reports unhealthy services".to_string(),
            };
        }
        return Verdict {
            state: HEALTHY.to_string(),
            value: "all_healthy".to_string(),
            detail: "every ops dashboard row is healthy".to_string(),
        };
    }
    let value = probe_value(&observation.json, &objective.probe);
    if value.is_empty() {
        if observation.status >= 500 {
            return Verdict {
                state: FAILED.to_string(),
                value: format!("HTTP {}", observation.status),
                detail: "no probe value and a 5xx status".to_string(),
            };
        }
        return Verdict {
            state: DEGRADED.to_string(),
            value: String::new(),
            detail: format!("probe '{}' is absent from the payload", objective.probe),
        };
    }
    if objective.healthy.contains(&value) {
        return Verdict {
            state: HEALTHY.to_string(),
            value,
            detail: "value is in the healthy set".to_string(),
        };
    }
    if objective.degraded.contains(&value) {
        return Verdict {
            state: DEGRADED.to_string(),
            value,
            detail: "value is in the degraded set".to_string(),
        };
    }
    Verdict {
        state: FAILED.to_string(),
        value,
        detail: "value is in neither the healthy nor the degraded set".to_string(),
    }
}

fn render_snapshot(objective: &Objective, observation: &Observation) -> String {
    let status = if observation.status != 0 { observation.status.to_string() } else { "ERR".to_string() };
    format!(
        "{}: {} HTTP {} in {:.1}ms",
        objective.id, observation.path, status, observation.elapsed_ms
    )
}

fn headings(text: &str) -> HashSet<String> {
    let mut titles = HashSet::new();
    let re = match Regex::new(r"(?m)^##\s+(.+)$") {
        Ok(r) => r,
        Err(_) => return titles,
    };
    for cap in re.captures_iter(text) {
        if let Some(m) = cap.get(1) {
            let title = m.as_str().trim().to_lowercase();
            titles.insert(title.clone());
            let first = title
                .split(|c: char| c.is_whitespace() || c == '—' || c == '–' || c == '-')
                .next()
                .unwrap_or("")
                .trim_matches(|c: char| c == ' ' || c == ',' || c == ':' || c == '.')
                .to_string();
            if !first.is_empty() {
                titles.insert(first);
            }
        }
    }
    titles
}

struct FakeClock {
    ms: Cell<i64>,
    sleeps: RefCell<Vec<i64>>,
}

impl FakeClock {
    fn new() -> Self {
        FakeClock { ms: Cell::new(0), sleeps: RefCell::new(Vec::new()) }
    }
    fn now(&self) -> i64 {
        self.ms.get()
    }
    fn advance(&self, milliseconds: i64) {
        if let Ok(mut sleeps) = self.sleeps.try_borrow_mut() {
            sleeps.push(milliseconds);
        }
        self.ms.set(self.ms.get() + milliseconds);
    }
}

// ---------------------------------------------------------------------------
// Minimal HTTP client for health probes (plain HTTP; TLS is not available in
// the std-only port and is reported as an observation error).
// ---------------------------------------------------------------------------
fn parse_http_url(url: &str) -> Result<(String, u16, String), String> {
    let rest = match url.strip_prefix("http://") {
        Some(r) => r,
        None => {
            if url.starts_with("https://") {
                return Err("https is not supported by the std-only recovery port".to_string());
            }
            return Err(format!("unsupported URL: {}", url));
        }
    };
    let (hostport, path) = match rest.find('/') {
        Some(i) => (&rest[..i], rest[i..].to_string()),
        None => (rest, "/".to_string()),
    };
    let (host, port) = if hostport.starts_with('[') {
        match hostport.rfind("]:") {
            Some(i) => (hostport[1..i].to_string(), hostport[i + 2..].parse::<u16>().map_err(|_| "invalid port".to_string())?),
            None => (hostport.trim_matches(|c| c == '[' || c == ']').to_string(), 80u16),
        }
    } else {
        match hostport.rfind(':') {
            Some(i) => (hostport[..i].to_string(), hostport[i + 1..].parse::<u16>().map_err(|_| "invalid port".to_string())?),
            None => (hostport.to_string(), 80u16),
        }
    };
    Ok((host, port, path))
}

fn decode_chunked(input: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos < input.len() {
        let line_end = match input[pos..].windows(2).position(|w| w == b"\r\n") {
            Some(i) => pos + i,
            None => break,
        };
        let line = String::from_utf8_lossy(&input[pos..line_end]);
        let size_text = line.split(';').next().unwrap_or("").trim();
        let size = match usize::from_str_radix(size_text, 16) {
            Ok(n) => n,
            Err(_) => break,
        };
        pos = line_end + 2;
        if size == 0 {
            break;
        }
        let end = (pos + size).min(input.len());
        out.extend_from_slice(&input[pos..end]);
        pos = (end + 2).min(input.len());
    }
    out
}

fn http_get(base_url: &str, path: &str, token: Option<&str>, timeout_secs: f64) -> Observation {
    let started = Instant::now();
    let elapsed = |started: Instant| started.elapsed().as_secs_f64() * 1000.0;
    let full = format!("{}{}", base_url.trim_end_matches('/'), path);
    let (host, port, req_path) = match parse_http_url(&full) {
        Ok(parts) => parts,
        Err(err) => {
            return Observation {
                path: path.to_string(),
                status: 0,
                body: String::new(),
                elapsed_ms: elapsed(started),
                error: err,
                json: Value::Null,
            }
        }
    };
    let timeout = Duration::from_secs_f64(if timeout_secs > 0.0 { timeout_secs } else { 0.001 });
    let addrs = match (host.as_str(), port).to_socket_addrs() {
        Ok(a) => a.collect::<Vec<_>>(),
        Err(err) => {
            return Observation {
                path: path.to_string(),
                status: 0,
                body: String::new(),
                elapsed_ms: elapsed(started),
                error: err.to_string(),
                json: Value::Null,
            }
        }
    };
    let mut stream: Option<TcpStream> = None;
    for addr in addrs {
        match TcpStream::connect_timeout(&addr, timeout) {
            Ok(s) => {
                stream = Some(s);
                break;
            }
            Err(_) => continue,
        }
    }
    let mut stream = match stream {
        Some(s) => s,
        None => {
            return Observation {
                path: path.to_string(),
                status: 0,
                body: String::new(),
                elapsed_ms: elapsed(started),
                error: format!("connection failed: {}:{}", host, port),
                json: Value::Null,
            }
        }
    };
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));
    let mut request = format!(
        "GET {} HTTP/1.1\r\nHost: {}:{}\r\nAccept: application/json, text/html\r\nConnection: close\r\n",
        req_path, host, port
    );
    if let Some(tok) = token {
        if !tok.is_empty() {
            request.push_str(&format!("Authorization: Bearer {}\r\n", tok));
        }
    }
    request.push_str("\r\n");
    if stream.write_all(request.as_bytes()).is_err() {
        return Observation {
            path: path.to_string(),
            status: 0,
            body: String::new(),
            elapsed_ms: elapsed(started),
            error: "failed to write HTTP request".to_string(),
            json: Value::Null,
        };
    }
    let mut raw = Vec::new();
    if stream.read_to_end(&mut raw).is_err() {
        return Observation {
            path: path.to_string(),
            status: 0,
            body: String::new(),
            elapsed_ms: elapsed(started),
            error: "failed to read HTTP response".to_string(),
            json: Value::Null,
        };
    }
    let header_end = raw.windows(4).position(|w| w == b"\r\n\r\n");
    let (head, mut body_bytes) = match header_end {
        Some(i) => (&raw[..i], raw[i + 4..].to_vec()),
        None => {
            return Observation {
                path: path.to_string(),
                status: 0,
                body: String::new(),
                elapsed_ms: elapsed(started),
                error: "malformed HTTP response".to_string(),
                json: Value::Null,
            }
        }
    };
    let head_text = String::from_utf8_lossy(head);
    let mut lines = head_text.split("\r\n");
    let status_line = lines.next().unwrap_or("");
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or(0);
    let mut chunked = false;
    for line in lines {
        let lower = line.to_ascii_lowercase();
        if lower.starts_with("transfer-encoding:") && lower.contains("chunked") {
            chunked = true;
        }
    }
    if chunked {
        body_bytes = decode_chunked(&body_bytes);
    }
    let body = String::from_utf8_lossy(&body_bytes).to_string();
    let parsed = serde_json::from_str::<Value>(&body).unwrap_or(Value::Null);
    Observation {
        path: path.to_string(),
        status,
        body,
        elapsed_ms: elapsed(started),
        error: String::new(),
        json: parsed,
    }
}

// ---------------------------------------------------------------------------
// In-process health fixture (scripts/recovery_fixture.py).
// ---------------------------------------------------------------------------
struct FixtureState {
    responses: HashMap<String, (u16, String, String)>,
    requests: Vec<String>,
}

struct HealthFixture {
    base_url: String,
    state: Arc<Mutex<FixtureState>>,
    stop: Arc<AtomicBool>,
    handle: RefCell<Option<thread::JoinHandle<()>>>,
}

impl HealthFixture {
    fn new() -> Result<Self, String> {
        let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
        let addr = listener.local_addr().map_err(|e| e.to_string())?;
        let _ = listener.set_nonblocking(true);
        let state = Arc::new(Mutex::new(FixtureState { responses: HashMap::new(), requests: Vec::new() }));
        let stop = Arc::new(AtomicBool::new(false));
        let state_thread = Arc::clone(&state);
        let stop_thread = Arc::clone(&stop);
        let handle = thread::spawn(move || {
            while !stop_thread.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
                        let mut buf = [0u8; 4096];
                        let n = stream.read(&mut buf).unwrap_or(0);
                        let request = String::from_utf8_lossy(&buf[..n]);
                        let first = request.lines().next().unwrap_or("");
                        let mut target = first.split_whitespace().nth(1).unwrap_or("/").to_string();
                        if let Some(i) = target.find('?') {
                            target.truncate(i);
                        }
                        let response = {
                            match state_thread.lock() {
                                Ok(mut guard) => {
                                    guard.requests.push(target.clone());
                                    guard.responses.get(&target).cloned()
                                }
                                Err(_) => None,
                            }
                        };
                        let (status, content_type, body) = response
                            .unwrap_or((404, "application/json".to_string(), "{\"error\":\"not found\"}".to_string()));
                        let payload = body.as_bytes();
                        let response_text = format!(
                            "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
                            status,
                            if status == 200 { "OK" } else if status == 404 { "Not Found" } else { "Error" },
                            content_type,
                            payload.len()
                        );
                        let _ = stream.write_all(response_text.as_bytes());
                        let _ = stream.write_all(payload);
                        let _ = stream.flush();
                    }
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(2));
                    }
                    Err(_) => break,
                }
            }
        });
        let fixture = HealthFixture {
            base_url: format!("http://127.0.0.1:{}", addr.port()),
            state,
            stop,
            handle: RefCell::new(Some(handle)),
        };
        fixture.healthy();
        Ok(fixture)
    }

    fn base_url(&self) -> String {
        self.base_url.clone()
    }

    fn requests(&self) -> Vec<String> {
        match self.state.lock() {
            Ok(guard) => guard.requests.clone(),
            Err(_) => Vec::new(),
        }
    }

    fn set_json(&self, path: &str, status: u16, body: &Value) {
        let text = serde_json::to_string(body).unwrap_or_default();
        if let Ok(mut guard) = self.state.lock() {
            guard.responses.insert(path.to_string(), (status, "application/json".to_string(), text));
        }
    }

    fn set_html(&self, path: &str, body: &str, status: u16) {
        if let Ok(mut guard) = self.state.lock() {
            guard.responses.insert(
                path.to_string(),
                (status, "text/html; charset=utf-8".to_string(), body.to_string()),
            );
        }
    }

    fn healthy(&self) {
        for path in ["/health", "/api/health"] {
            self.set_json(path, 200, &liveness_body("ok", None));
        }
        for path in ["/api/ready", "/ready"] {
            self.set_json(path, 200, &readiness_body(&[], "ok"));
        }
        self.set_json("/api/ops/status", 200, &ops_status_body(true, true));
        self.set_html(
            "/api/ops/services/health",
            &ops_services_html(&[]),
            200,
        );
    }

    fn fail_vault(&self, state: &str) {
        for path in ["/health", "/api/health"] {
            self.set_json(path, 503, &liveness_body("unavailable", Some(&format!("vault: {}", state))));
        }
        for path in ["/api/ready", "/ready"] {
            self.set_json(path, 503, &readiness_body(&["vault".to_string()], state));
        }
        self.set_json("/api/ops/status", 200, &ops_status_body(true, true));
        self.set_html("/api/ops/services/health", &ops_services_html(&["cache".to_string()]), 200);
    }

    fn fail_database(&self) {
        for path in ["/health", "/api/health"] {
            self.set_json(path, 503, &liveness_body("unavailable", Some("postgres: probe failed")));
        }
        for path in ["/api/ready", "/ready"] {
            self.set_json(path, 503, &readiness_body(&["postgres".to_string()], "ok"));
        }
        self.set_json("/api/ops/status", 200, &ops_status_body(false, true));
        self.set_html("/api/ops/services/health", &ops_services_html(&["database".to_string()]), 200);
    }

    fn degrade_cache(&self) {
        for path in ["/api/ready", "/ready"] {
            self.set_json(path, 200, &readiness_body(&["cache".to_string()], "ok"));
        }
        self.set_html("/api/ops/services/health", &ops_services_html(&["cache".to_string()]), 200);
    }
}

impl Drop for HealthFixture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Ok(mut guard) = self.handle.try_borrow_mut() {
            if let Some(handle) = guard.take() {
                let _ = handle.join();
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Source contract (scripts/recovery_contract.py).
// ---------------------------------------------------------------------------
const API_SETUP: &str = "botserver/src/main_module/routes/api_setup.rs";
const HEALTH: &str = "botserver/src/main_module/health.rs";
const READINESS: &str = "botserver/src/main_module/readiness.rs";
const URLS: &str = "botserver/crates/botcore/src/urls/users.rs";
const OPS: &str = "botserver/crates/botsettings/src/ops.rs";

fn route_contract(endpoint: &str) -> Option<Vec<(&'static str, &'static str)>> {
    match endpoint {
        "/health" => Some(vec![(API_SETUP, ".route(\"/health\"")]),
        "/api/health" => Some(vec![
            (API_SETUP, ".route(ApiUrls::HEALTH"),
            (URLS, "const HEALTH"),
            (URLS, "\"/api/health\""),
        ]),
        "/api/ready" => Some(vec![(API_SETUP, ".route(\"/api/ready\"")]),
        "/ready" => Some(vec![(API_SETUP, ".route(\"/ready\"")]),
        "/api/ops/status" => Some(vec![(OPS, ".route(\"/api/ops/status\"")]),
        "/api/ops/services/health" => Some(vec![(OPS, ".route(\"/api/ops/services/health\"")]),
        _ => None,
    }
}

fn status_source(endpoint: &str) -> Option<(&'static str, &'static str)> {
    match endpoint {
        "/api/health" => Some((HEALTH, "\"status\": status")),
        "/api/ready" | "/ready" => Some((READINESS, "\"status\": verdict.status")),
        _ => None,
    }
}

const OPS_SERVICE_MARKERS: [&str; 4] = ["(\"api\"", "(\"database\"", "(\"cache\"", "(\"drive\""];

fn dependencies_block(readiness_text: &str) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    let re = match Regex::new(r#"(?s)"dependencies"\s*:\s*\{(.*?)\n\s*\}"#) {
        Ok(r) => r,
        Err(_) => return names,
    };
    let body = match re.captures(readiness_text).and_then(|c| c.get(1)) {
        Some(m) => m.as_str().to_string(),
        None => return names,
    };
    let name_re = match Regex::new(r#""([a-z_]+)"\s*:"#) {
        Ok(r) => r,
        Err(_) => return names,
    };
    for cap in name_re.captures_iter(&body) {
        if let Some(m) = cap.get(1) {
            names.insert(m.as_str().to_string());
        }
    }
    names
}

fn source_text(cache: &mut HashMap<String, String>, root: &Path, relative: &str, problems: &mut Vec<String>) -> String {
    if let Some(existing) = cache.get(relative) {
        return existing.clone();
    }
    let path = root.join(relative);
    let text = match fs::read_to_string(&path) {
        Ok(t) => t,
        Err(err) => {
            problems.push(format!("{}: {}", relative, err));
            String::new()
        }
    };
    cache.insert(relative.to_string(), text.clone());
    text
}

fn validate_contract(objectives: &[Objective], root: &Path) -> Vec<String> {
    let mut problems = Vec::new();
    let mut texts: HashMap<String, String> = HashMap::new();
    let readiness_text = source_text(&mut texts, root, READINESS, &mut problems);
    let plain_dependencies = dependencies_block(&readiness_text);
    let mut seen: HashSet<String> = HashSet::new();
    for objective in objectives {
        if !seen.insert(objective.id.clone()) {
            problems.push(format!("{}: duplicated objective id", objective.id));
        }
        match objective.rpo_policy.as_str() {
            "not_applicable" | "zero_loss" => {
                if objective.rpo_minutes != 0 {
                    problems.push(format!(
                        "{}: rpo_policy {} requires rpo_minutes: 0",
                        objective.id, objective.rpo_policy
                    ));
                }
            }
            "backup" => {
                if objective.rpo_minutes <= 0 {
                    problems.push(format!(
                        "{}: rpo_policy backup requires a positive rpo_minutes",
                        objective.id
                    ));
                }
            }
            other => {
                problems.push(format!("{}: unknown rpo_policy {:?}", objective.id, other));
            }
        }
        match route_contract(&objective.endpoint) {
            None => problems.push(format!(
                "{}: endpoint {:?} is not a known health route",
                objective.id, objective.endpoint
            )),
            Some(contract) => {
                for (relative, marker) in contract {
                    let text = source_text(&mut texts, root, relative, &mut problems);
                    if !text.contains(marker) {
                        problems.push(format!(
                            "{}: {} no longer mounts {:?} (missing {:?})",
                            objective.id, relative, objective.endpoint, marker
                        ));
                    }
                }
            }
        }
        if let Some((relative, marker)) = status_source(&objective.endpoint) {
            let text = source_text(&mut texts, root, relative, &mut problems);
            if !text.contains(marker) {
                problems.push(format!(
                    "{}: {} no longer publishes {:?}",
                    objective.id, relative, marker
                ));
            }
        }
        let probe = objective.probe.as_str();
        if let Some(rest) = probe.strip_prefix("dependencies.") {
            let parts: Vec<&str> = probe.split('.').collect();
            if parts.len() != 3 || parts[2] != "status" {
                problems.push(format!(
                    "{}: probe {:?} is not dependencies.<name>.status",
                    objective.id, probe
                ));
            } else if !plain_dependencies.contains(rest.trim_end_matches(".status")) {
                let dep = parts[1];
                let has: Vec<String> = plain_dependencies.iter().map(|n| format!("'{}'", n)).collect();
                problems.push(format!(
                    "{}: readiness does not publish dependency {:?} (has: [{}])",
                    objective.id,
                    dep,
                    has.join(", ")
                ));
            }
        } else if probe == "services" {
            let ops_text = source_text(&mut texts, root, OPS, &mut problems);
            for marker in OPS_SERVICE_MARKERS {
                if !ops_text.contains(marker) {
                    problems.push(format!(
                        "{}: ops dashboard no longer publishes service {:?}",
                        objective.id, marker
                    ));
                }
            }
        } else if probe != "status" {
            problems.push(format!("{}: probe {:?} is not a known payload field", objective.id, probe));
        }
        let runbook = root.join(&objective.runbook);
        if !runbook.is_file() {
            problems.push(format!("{}: runbook {:?} does not exist", objective.id, objective.runbook));
        } else {
            let text = fs::read_to_string(&runbook).unwrap_or_default();
            let runbook_headings = headings(&text);
            if !runbook_headings.contains("diagnosis") {
                problems.push(format!("{}: runbook has no '## Diagnosis' section", objective.id));
            }
            if !(runbook_headings.contains("mitigation")
                || runbook_headings.contains("recovery")
                || runbook_headings.contains("restore"))
            {
                problems.push(format!(
                    "{}: runbook has no Mitigation/Recovery/Restore section",
                    objective.id
                ));
            }
            if !runbook_headings.contains("verification") {
                problems.push(format!("{}: runbook has no '## Verification' section", objective.id));
            }
        }
        if !objective.rehearsal.is_empty() {
            let tokens: Vec<&str> = objective.rehearsal.split_whitespace().collect();
            let rehearsal = tokens.first().copied().unwrap_or("");
            if rehearsal == "cargo" {
                let mut manifest: Option<&str> = None;
                let mut bin: Option<&str> = None;
                let mut index = 0usize;
                while index < tokens.len() {
                    match tokens[index] {
                        "--manifest-path" => {
                            manifest = tokens.get(index + 1).copied();
                            index += 2;
                        }
                        "--bin" => {
                            bin = tokens.get(index + 1).copied();
                            index += 2;
                        }
                        _ => index += 1,
                    }
                }
                match manifest {
                    Some(relative) if root.join(relative).is_file() => {}
                    _ => problems.push(format!(
                        "{}: rehearsal {:?} has no existing --manifest-path",
                        objective.id, objective.rehearsal
                    )),
                }
                match bin {
                    Some(name) if root.join(format!("scripts/botcheck/src/bin/{}.rs", name)).is_file() => {}
                    _ => problems.push(format!(
                        "{}: rehearsal {:?} has no existing --bin",
                        objective.id, objective.rehearsal
                    )),
                }
                if !objective.rehearsal.contains("--self-test")
                    && !objective.rehearsal.contains("--verify-only")
                {
                    problems.push(format!(
                        "{}: rehearsal {:?} has no offline self-test",
                        objective.id, objective.rehearsal
                    ));
                }
            } else {
                let rehearsal_path = root.join(rehearsal);
                if !rehearsal_path.is_file() {
                    problems.push(format!("{}: rehearsal {:?} does not exist", objective.id, rehearsal));
                } else {
                    let extension = rehearsal_path.extension().and_then(|s| s.to_str()).unwrap_or("");
                    if extension == "py" || extension == "sh" {
                        let text = fs::read_to_string(&rehearsal_path).unwrap_or_default();
                        if !text.contains("--self-test") && !text.contains("--verify-only") {
                            problems.push(format!(
                                "{}: rehearsal {:?} has no offline self-test",
                                objective.id, rehearsal
                            ));
                        }
                    }
                }
            }
        }
    }
    problems
}

// ---------------------------------------------------------------------------
// Recovery exercise schema (scripts/recovery_exercise_schema.py).
// ---------------------------------------------------------------------------
const EXERCISE_DEPENDENCIES: [&str; 6] = [
    "authentication",
    "database",
    "object_storage",
    "key_recovery",
    "search_indexes",
    "queues",
];
const INTEGRITY_KINDS: [&str; 5] = [
    "schema",
    "row_counts",
    "tenant_isolation",
    "document_checksum",
    "queue_state",
];
const PRIVATE_PREFIXES: [&str; 2] = ["private:", "restricted:"];

fn step_requirements(kind: &str) -> Option<&'static [&'static str]> {
    match kind {
        "saved_document" => Some(&["restore", "sign_in", "access_check", "reopen"]),
        "pending_workflow" => Some(&["restore", "sign_in", "access_check", "reopen", "queue_resume"]),
        _ => None,
    }
}

fn schema_text(value: &Value) -> bool {
    value.as_str().map_or(false, |s| !s.trim().is_empty())
}

fn schema_integer(value: &Value, minimum: i64) -> bool {
    match value {
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                i >= minimum
            } else if let Some(u) = n.as_u64() {
                u <= i64::MAX as u64 && (u as i64) >= minimum
            } else {
                false
            }
        }
        _ => false,
    }
}

fn schema_moment(value: &Value) -> Option<Moment> {
    value.as_str().and_then(|s| parse_iso_ts(s, false).ok())
}

fn schema_evidence(value: &Value) -> bool {
    match value.as_str() {
        Some(s) if !s.trim().is_empty() => {
            let trimmed = s.trim();
            PRIVATE_PREFIXES.iter().any(|prefix| trimmed.starts_with(prefix))
        }
        _ => false,
    }
}

fn require_value(value: Option<&Value>, shape: &str, label: &str, problems: &mut Vec<String>) -> bool {
    let null = Value::Null;
    let value = value.unwrap_or(&null);
    match shape {
        "text" => {
            if !schema_text(value) {
                problems.push(format!("{} is required", label));
                return false;
            }
        }
        "evidence" => {
            if !schema_evidence(value) {
                problems.push(format!(
                    "{} must be a restricted evidence reference (private: or restricted:)",
                    label
                ));
                return false;
            }
        }
        "time" => {
            if schema_moment(value).is_none() {
                problems.push(format!("{} must be an ISO-8601 timestamp", label));
                return false;
            }
        }
        "positive" => {
            if !schema_integer(value, 1) {
                problems.push(format!("{} must be a positive integer", label));
                return false;
            }
        }
        "nonnegative" => {
            if !schema_integer(value, 0) {
                problems.push(format!("{} must be a non-negative integer", label));
                return false;
            }
        }
        _ => {}
    }
    true
}

fn seconds_value(value: Option<&Value>) -> String {
    let number = match value {
        Some(Value::Number(n)) => n.as_f64(),
        _ => None,
    };
    match number {
        None => "unavailable".to_string(),
        Some(f) => {
            let mut text = format!("{:.6}", f);
            while text.ends_with('0') {
                text.pop();
            }
            if text.ends_with('.') {
                text.pop();
            }
            format!("{}s", text)
        }
    }
}

fn dependency_state_value(entry: Option<&Value>, verified: bool) -> String {
    let entry = match entry {
        Some(v) if v.is_object() => v,
        _ => return "missing".to_string(),
    };
    if let Some(Value::Bool(false)) = get_field(entry, "restored") {
        return "failed".to_string();
    }
    let restored_true = matches!(get_field(entry, "restored"), Some(Value::Bool(true)));
    if restored_true && verified {
        "restored".to_string()
    } else {
        "unverified".to_string()
    }
}

fn dependency_states(exercise: &Value) -> Value {
    let empty = Map::new();
    let source = get_field(exercise, "dependencies")
        .and_then(Value::as_object)
        .unwrap_or(&empty);
    let mut states = Map::new();
    for name in EXERCISE_DEPENDENCIES {
        let entry = source.get(name);
        let verified = match entry {
            Some(v) if v.is_object() => {
                schema_moment(get_field(v, "verified_at").unwrap_or(&Value::Null)).is_some()
                    && schema_evidence(get_field(v, "evidence_reference").unwrap_or(&Value::Null))
            }
            _ => false,
        };
        let state = dependency_state_value(entry, verified);
        let verified_at = match entry {
            Some(v) if v.is_object() => get_or_null(v, "verified_at"),
            _ => Value::Null,
        };
        let reference = match entry {
            Some(v) if v.is_object() => get_or_null(v, "evidence_reference"),
            _ => Value::Null,
        };
        states.insert(
            name.to_string(),
            json!({"state": state, "verified_at": verified_at, "reference": reference}),
        );
    }
    Value::Object(states)
}

fn missing_measurement(objective: &Value) -> Value {
    json!({
        "id": get_or_null(objective, "id"),
        "kind": get_or_null(objective, "kind"),
        "steps": [],
        "missing": true,
        "evidence_met": false,
        "rto_seconds": null,
        "rto_objective": get_or_null(objective, "rto_seconds"),
        "rpo_seconds": null,
        "rpo_objective": get_or_null(objective, "rpo_seconds"),
        "rto_met": null,
        "rpo_met": null,
    })
}

fn objective_findings(objectives: &Value) -> Vec<String> {
    let mut problems = Vec::new();
    let obj = match objectives.as_object() {
        Some(o) => o,
        None => return vec!["objectives must be a JSON object".to_string()],
    };
    for key in ["version", "owner_role", "approved_by_role"] {
        require_value(obj.get(key), "text", &format!("objectives.{}", key), &mut problems);
    }
    require_value(obj.get("approved_at"), "time", "objectives.approved_at", &mut problems);
    require_value(
        obj.get("evidence_reference"),
        "evidence",
        "objectives.evidence_reference",
        &mut problems,
    );
    require_value(
        obj.get("degraded_operation"),
        "text",
        "objectives.degraded_operation",
        &mut problems,
    );
    require_value(obj.get("escalation"), "text", "objectives.escalation", &mut problems);
    require_value(
        obj.get("review_period_days"),
        "positive",
        "objectives.review_period_days",
        &mut problems,
    );
    match obj.get("dependencies").and_then(Value::as_object) {
        None => problems.push("objectives.dependencies must be an object".to_string()),
        Some(dependencies) => {
            for name in EXERCISE_DEPENDENCIES {
                let entry = match dependencies.get(name).and_then(Value::as_object) {
                    Some(e) => e,
                    None => {
                        problems.push(format!("objectives.dependencies.{} is missing", name));
                        continue;
                    }
                };
                require_value(
                    entry.get("owner_role"),
                    "text",
                    &format!("objectives.dependencies.{}.owner_role", name),
                    &mut problems,
                );
                require_value(
                    entry.get("recovery"),
                    "text",
                    &format!("objectives.dependencies.{}.recovery", name),
                    &mut problems,
                );
            }
        }
    }
    let workflows = match obj.get("workflows").and_then(Value::as_array) {
        Some(w) if !w.is_empty() => w,
        _ => {
            problems.push("objectives.workflows must list the critical workflows".to_string());
            return problems;
        }
    };
    let mut seen: HashSet<String> = HashSet::new();
    let mut kinds: HashSet<String> = HashSet::new();
    for (index, workflow) in workflows.iter().enumerate() {
        let label = format!("objectives.workflows[{}]", index);
        let wf = match workflow.as_object() {
            Some(o) => o,
            None => {
                problems.push(format!("{} must be an object", label));
                continue;
            }
        };
        match wf.get("id") {
            Some(v) if schema_text(v) => {
                let identifier = v.as_str().unwrap_or("").to_string();
                if !seen.insert(identifier.clone()) {
                    problems.push(format!("{}.id `{}` is duplicated", label, identifier));
                }
            }
            _ => problems.push(format!("{}.id is required", label)),
        }
        match wf.get("kind").and_then(Value::as_str) {
            Some(kind) if step_requirements(kind).is_some() => {
                kinds.insert(kind.to_string());
            }
            _ => problems.push(format!(
                "{}.kind must be one of saved_document, pending_workflow",
                label
            )),
        }
        require_value(wf.get("business_impact"), "text", &format!("{}.business_impact", label), &mut problems);
        require_value(wf.get("owner_role"), "text", &format!("{}.owner_role", label), &mut problems);
        require_value(wf.get("rto_seconds"), "positive", &format!("{}.rto_seconds", label), &mut problems);
        require_value(wf.get("rpo_seconds"), "nonnegative", &format!("{}.rpo_seconds", label), &mut problems);
    }
    for kind in ["saved_document", "pending_workflow"] {
        if !kinds.contains(kind) {
            problems.push(format!("objectives must include a `{}` critical workflow", kind));
        }
    }
    problems
}

fn objectives_template() -> Value {
    let mut deps = Map::new();
    for name in EXERCISE_DEPENDENCIES {
        deps.insert(name.to_string(), json!({"owner_role": "REPLACE", "recovery": "REPLACE"}));
    }
    json!({
        "version": "REPLACE-WITH-APPROVED-VERSION",
        "owner_role": "REPLACE",
        "approved_by_role": "REPLACE",
        "approved_at": "REPLACE-ISO-8601",
        "review_period_days": 0,
        "evidence_reference": "private:REPLACE",
        "degraded_operation": "REPLACE-DEGRADED-MODE",
        "escalation": "REPLACE-ESCALATION-CRITERIA",
        "dependencies": Value::Object(deps),
        "workflows": [
            {
                "id": "saved-document",
                "kind": "saved_document",
                "business_impact": "REPLACE",
                "owner_role": "REPLACE",
                "rto_seconds": 0,
                "rpo_seconds": 0,
            },
            {
                "id": "pending-workflow",
                "kind": "pending_workflow",
                "business_impact": "REPLACE",
                "owner_role": "REPLACE",
                "rto_seconds": 0,
                "rpo_seconds": 0,
            }
        ],
    })
}

fn exercise_template() -> Value {
    let mut deps = Map::new();
    for name in EXERCISE_DEPENDENCIES {
        deps.insert(
            name.to_string(),
            json!({
                "restored": false,
                "verified_at": "REPLACE-ISO-8601",
                "evidence_reference": "private:REPLACE",
            }),
        );
    }
    json!({
        "exercise_id": "REPLACE",
        "objectives_version": "REPLACE",
        "approved": false,
        "isolated": false,
        "synthetic": false,
        "owner_role": "REPLACE",
        "evidence_reference": "private:REPLACE",
        "outage_started_at": "REPLACE-ISO-8601",
        "started_at": "REPLACE-ISO-8601",
        "service_restored_at": "REPLACE-ISO-8601",
        "dependencies": Value::Object(deps),
        "workflows": [],
        "integrity_checks": [],
        "failures": [],
        "cleanup": {
            "completed": false,
            "verified_at": "REPLACE-ISO-8601",
            "synthetic_artifacts_remaining": 1,
            "evidence_reference": "private:REPLACE",
        },
    })
}

// ---------------------------------------------------------------------------
// Recovery exercise evaluator (scripts/recovery_exercise_eval.py).
// ---------------------------------------------------------------------------
#[derive(Clone, Copy, Default)]
struct Bounds {
    outage: Option<Moment>,
    started: Option<Moment>,
    service: Option<Moment>,
}

fn workflow_findings(workflow: &Value, objective: &Value, bounds: &Bounds) -> (Vec<String>, Value) {
    let mut problems: Vec<String> = Vec::new();
    let mut evidence_problems: Vec<String> = Vec::new();
    let outage = bounds.outage;
    let started = bounds.started;
    let service = bounds.service;

    let mut note = |message: String, evidence_issue: bool, problems: &mut Vec<String>, evidence: &mut Vec<String>| {
        problems.push(message.clone());
        if evidence_issue {
            evidence.push(message);
        }
    };

    let identifier = get_or_null(objective, "id");
    let id_text = py_display(&identifier);
    let kind_value = get_or_null(objective, "kind");
    let kind_text = if kind_value.is_string() { py_display(&kind_value) } else { String::new() };
    if !py_eq(&get_or_null(workflow, "kind"), &kind_value) {
        note(
            format!(
                "workflow `{}` kind is `{}`, expected `{}`",
                id_text,
                py_display(&get_or_null(workflow, "kind")),
                py_display(&kind_value)
            ),
            true,
            &mut problems,
            &mut evidence_problems,
        );
    }
    let ready = schema_moment(&get_or_null(workflow, "ready_at"));
    if ready.is_none() {
        note(
            format!("workflow `{}`.ready_at is required", id_text),
            false,
            &mut problems,
            &mut evidence_problems,
        );
    }
    let newest = schema_moment(&get_or_null(workflow, "newest_recoverable_at"));
    if newest.is_none() {
        note(
            format!("workflow `{}`.newest_recoverable_at is required", id_text),
            false,
            &mut problems,
            &mut evidence_problems,
        );
    }

    let trace_value = get_field(workflow, "trace");
    let trace_list: Option<&Vec<Value>> = trace_value.and_then(Value::as_array);
    let trace_len = match trace_value {
        Some(Value::Array(a)) => a.len(),
        Some(Value::String(s)) => s.chars().count(),
        Some(Value::Object(o)) => o.len(),
        _ => 0,
    };
    let mut steps: HashMap<String, Value> = HashMap::new();
    let mut times: Vec<Moment> = Vec::new();
    match trace_list {
        Some(list) if !list.is_empty() => {
            for (index, entry) in list.iter().enumerate() {
                let label = format!("workflow `{}`.trace[{}]", id_text, index);
                let obj = match entry.as_object() {
                    Some(o) => o,
                    None => {
                        note(
                            format!("{} must be an object", label),
                            true,
                            &mut problems,
                            &mut evidence_problems,
                        );
                        continue;
                    }
                };
                let step = match obj.get("step") {
                    Some(v) if schema_text(v) => v.as_str().unwrap_or("").to_string(),
                    _ => {
                        note(
                            format!("{}.step is required", label),
                            true,
                            &mut problems,
                            &mut evidence_problems,
                        );
                        continue;
                    }
                };
                if steps.contains_key(&step) {
                    note(
                        format!("workflow `{}` repeats step `{}`", id_text, step),
                        true,
                        &mut problems,
                        &mut evidence_problems,
                    );
                }
                steps.insert(step.clone(), entry.clone());
                let before = problems.len();
                require_value(
                    obj.get("evidence_reference"),
                    "evidence",
                    &format!("{}.evidence_reference", label),
                    &mut problems,
                );
                evidence_problems.extend(problems[before..].iter().cloned());
                let at = schema_moment(obj.get("at").unwrap_or(&Value::Null));
                match at {
                    None => note(
                        format!("{}.at must be an ISO-8601 timestamp", label),
                        true,
                        &mut problems,
                        &mut evidence_problems,
                    ),
                    Some(t) => times.push(t),
                }
                if !matches!(obj.get("ok"), Some(Value::Bool(true))) {
                    note(
                        format!("workflow `{}` step `{}` did not succeed", id_text, step),
                        true,
                        &mut problems,
                        &mut evidence_problems,
                    );
                }
            }
        }
        _ => note(
            format!("workflow `{}`.trace must record the recovery steps", id_text),
            true,
            &mut problems,
            &mut evidence_problems,
        ),
    }
    let chronological_len_ok = times.len() == trace_len;
    let mut chronological = chronological_len_ok;
    if chronological {
        for pair in times.windows(2) {
            if pair[0] > pair[1] {
                chronological = false;
                break;
            }
        }
    }
    if chronological_len_ok && !chronological {
        note(
            format!("workflow `{}` trace must be chronological", id_text),
            true,
            &mut problems,
            &mut evidence_problems,
        );
    }
    if let Some(required) = step_requirements(&kind_text) {
        for step in required {
            if !steps.contains_key(*step) {
                note(
                    format!("workflow `{}` is missing the `{}` step", id_text, step),
                    true,
                    &mut problems,
                    &mut evidence_problems,
                );
            }
        }
    }

    if let Some(sign_in) = steps.get("sign_in") {
        if !matches!(get_field(sign_in, "signed_in"), Some(Value::Bool(true))) {
            note(
                format!("workflow `{}` sign-in did not complete", id_text),
                true,
                &mut problems,
                &mut evidence_problems,
            );
        }
        if !matches!(get_field(sign_in, "tenant_matches"), Some(Value::Bool(true))) {
            note(
                format!("workflow `{}` sign-in did not preserve the synthetic tenant", id_text),
                true,
                &mut problems,
                &mut evidence_problems,
            );
        }
        let before = problems.len();
        require_value(
            get_field(sign_in, "synthetic_identity"),
            "text",
            &format!("workflow `{}` sign-in identity", id_text),
            &mut problems,
        );
        evidence_problems.extend(problems[before..].iter().cloned());
    }
    if let Some(access) = steps.get("access_check") {
        let own = get_field(access, "own_access").and_then(Value::as_str).unwrap_or("");
        if own != "granted" && own != "allowed" {
            note(
                format!("workflow `{}` owner access was not granted", id_text),
                true,
                &mut problems,
                &mut evidence_problems,
            );
        }
        let other = get_field(access, "other_tenant_access").and_then(Value::as_str).unwrap_or("");
        if other != "denied" && other != "not_found" {
            note(
                format!("workflow `{}` cross-tenant access must be denied", id_text),
                true,
                &mut problems,
                &mut evidence_problems,
            );
        }
        if !matches!(get_field(access, "scope_matches"), Some(Value::Bool(true))) {
            note(
                format!("workflow `{}` access check did not confirm the restored scope", id_text),
                true,
                &mut problems,
                &mut evidence_problems,
            );
        }
    }
    if let Some(reopen) = steps.get("reopen") {
        if !matches!(get_field(reopen, "reopened"), Some(Value::Bool(true))) {
            note(
                format!("workflow `{}` content did not reopen", id_text),
                true,
                &mut problems,
                &mut evidence_problems,
            );
        }
        let before_value = get_field(reopen, "checksum_before").unwrap_or(&Value::Null);
        let after_value = get_field(reopen, "checksum_after").unwrap_or(&Value::Null);
        let before_text = schema_text(before_value);
        let after_text = schema_text(after_value);
        if !before_text || !after_text || !py_eq(before_value, after_value) {
            note(
                format!("workflow `{}` reopened checksum does not match", id_text),
                true,
                &mut problems,
                &mut evidence_problems,
            );
        }
    }
    if let Some(queue) = steps.get("queue_resume") {
        if !matches!(get_field(queue, "safe_resume"), Some(Value::Bool(true))) {
            note(
                format!("workflow `{}` queue resumption was not marked safe", id_text),
                true,
                &mut problems,
                &mut evidence_problems,
            );
        }
        let pending = get_field(queue, "pending_before").unwrap_or(&Value::Null);
        if !schema_integer(pending, 1) {
            note(
                format!("workflow `{}` queue must start with pending work", id_text),
                true,
                &mut problems,
                &mut evidence_problems,
            );
        }
        let resumed = get_field(queue, "resumed").unwrap_or(&Value::Null);
        if !py_eq(resumed, pending) {
            note(
                format!("workflow `{}` did not resume every pending queue item", id_text),
                true,
                &mut problems,
                &mut evidence_problems,
            );
        }
        let zero = json!(0);
        let duplicates = get_field(queue, "duplicates").unwrap_or(&Value::Null);
        if !py_eq(duplicates, &zero) {
            note(
                format!("workflow `{}` queue resumed with duplicate work", id_text),
                true,
                &mut problems,
                &mut evidence_problems,
            );
        }
        let lost = get_field(queue, "lost").unwrap_or(&Value::Null);
        if !py_eq(lost, &zero) {
            note(
                format!("workflow `{}` queue resumed with lost work", id_text),
                true,
                &mut problems,
                &mut evidence_problems,
            );
        }
    }

    let trace_outside = started.map_or(false, |s| times.iter().any(|t| *t < s))
        || ready.map_or(false, |r| times.iter().any(|t| *t > r));
    let ready_outside = matches!((ready, outage), (Some(r), Some(o)) if r < o);
    if ready_outside {
        note(
            format!(
                "workflow `{}`: trace_outside_recovery — ready_at must not precede the outage",
                id_text
            ),
            true,
            &mut problems,
            &mut evidence_problems,
        );
    } else if trace_outside {
        note(
            format!(
                "workflow `{}`: trace_outside_recovery — every trace step must fall between exercise start and readiness",
                id_text
            ),
            true,
            &mut problems,
            &mut evidence_problems,
        );
    }

    let mut rpo_reason: Option<String> = None;
    if newest.is_none() {
        rpo_reason = Some("missing_newest_recoverable_at".to_string());
    } else if let Some(newest_moment) = newest {
        let mut ceiling = outage;
        if let Some(r) = ready {
            if ceiling.map_or(true, |c| r < c) {
                ceiling = Some(r);
            }
        }
        if ceiling.map_or(false, |c| newest_moment > c) {
            note(
                format!(
                    "workflow `{}`: invalid_recovery_point — the newest recoverable transaction must be at or before the outage and before readiness",
                    id_text
                ),
                true,
                &mut problems,
                &mut evidence_problems,
            );
            rpo_reason = Some("invalid_recovery_point".to_string());
        } else if service.map_or(false, |s| newest_moment > s) {
            note(
                format!(
                    "workflow `{}`: invalid_recovery_point — the newest recoverable transaction is after service restoration",
                    id_text
                ),
                true,
                &mut problems,
                &mut evidence_problems,
            );
            rpo_reason = Some("invalid_recovery_point".to_string());
        }
    }

    let mut rto_reason: Option<String> = None;
    if ready.is_none() {
        rto_reason = Some("missing_ready_at".to_string());
    } else if ready_outside || trace_outside {
        rto_reason = Some("trace_outside_recovery".to_string());
    } else if times.len() != trace_len {
        rto_reason = Some("incomplete_trace".to_string());
    } else if !chronological {
        rto_reason = Some("trace_not_chronological".to_string());
    }

    let mut measurement = json!({
        "id": identifier,
        "kind": kind_value,
        "steps": [],
        "missing": false,
        "evidence_met": false,
        "rto_seconds": null,
        "rto_objective": get_or_null(objective, "rto_seconds"),
        "rpo_seconds": null,
        "rpo_objective": get_or_null(objective, "rpo_seconds"),
        "rto_met": null,
        "rpo_met": null,
        "rto_state": "unmeasured",
        "rpo_state": "unmeasured",
        "rto_reason": null,
        "rpo_reason": null,
    });
    if let Some(required) = step_requirements(&kind_text) {
        let mut step_list: Vec<String> = Vec::new();
        for step in required {
            if steps.contains_key(*step) {
                step_list.push((*step).to_string());
            }
        }
        let required_set: HashSet<&str> = required.iter().copied().collect();
        let mut extra: Vec<String> = steps
            .keys()
            .filter(|k| !required_set.contains(k.as_str()))
            .cloned()
            .collect();
        extra.sort();
        step_list.extend(extra);
        set_key(&mut measurement, "steps", json!(step_list));
    }

    if let (Some(ready_moment), Some(outage_moment)) = (ready, outage) {
        if rto_reason.is_none() {
            let rto_actual = ready_moment.seconds_since(&outage_moment);
            let rto_limit = get_or_null(objective, "rto_seconds");
            set_key(&mut measurement, "rto_seconds", json!(rto_actual));
            let rto_met = schema_integer(&rto_limit, 1)
                && rto_limit.as_f64().map_or(false, |limit| rto_actual <= limit);
            set_key(&mut measurement, "rto_met", Value::Bool(rto_met));
            set_key(&mut measurement, "rto_state", json!("measured"));
            if !rto_met {
                note(
                    format!(
                        "workflow `{}` missed its RTO: {} elapsed, objective {} — corrective action and repeat exercise required",
                        id_text,
                        seconds_value(Some(&json!(rto_actual))),
                        seconds_value(Some(&rto_limit))
                    ),
                    false,
                    &mut problems,
                    &mut evidence_problems,
                );
            }
        } else {
            set_key(&mut measurement, "rto_state", json!("invalid"));
            set_key(
                &mut measurement,
                "rto_reason",
                json!(rto_reason.clone().unwrap_or_else(|| "unmeasured".to_string())),
            );
        }
    } else {
        set_key(&mut measurement, "rto_state", json!("invalid"));
        set_key(
            &mut measurement,
            "rto_reason",
            json!(rto_reason.clone().unwrap_or_else(|| "unmeasured".to_string())),
        );
    }

    if let (Some(newest_moment), Some(outage_moment)) = (newest, outage) {
        if rpo_reason.is_none() {
            let rpo_actual = outage_moment.seconds_since(&newest_moment);
            let rpo_limit = get_or_null(objective, "rpo_seconds");
            set_key(&mut measurement, "rpo_seconds", json!(rpo_actual));
            let rpo_met = schema_integer(&rpo_limit, 0)
                && rpo_limit.as_f64().map_or(false, |limit| rpo_actual <= limit);
            set_key(&mut measurement, "rpo_met", Value::Bool(rpo_met));
            set_key(&mut measurement, "rpo_state", json!("measured"));
            if !rpo_met {
                note(
                    format!(
                        "workflow `{}` missed its RPO: {} of committed work lost, objective {} — corrective action and repeat exercise required",
                        id_text,
                        seconds_value(Some(&json!(rpo_actual))),
                        seconds_value(Some(&rpo_limit))
                    ),
                    false,
                    &mut problems,
                    &mut evidence_problems,
                );
            }
        } else {
            set_key(&mut measurement, "rpo_state", json!("invalid"));
            set_key(
                &mut measurement,
                "rpo_reason",
                json!(rpo_reason.clone().unwrap_or_else(|| "unmeasured".to_string())),
            );
        }
    } else {
        set_key(&mut measurement, "rpo_state", json!("invalid"));
        set_key(
            &mut measurement,
            "rpo_reason",
            json!(rpo_reason.clone().unwrap_or_else(|| "unmeasured".to_string())),
        );
    }
    set_key(&mut measurement, "evidence_met", Value::Bool(evidence_problems.is_empty()));
    (problems, measurement)
}

fn evaluate(objectives: &Value, exercise: &Value) -> Value {
    let mut problems = objective_findings(objectives);
    let mut result = json!({
        "failures": problems.iter().cloned().map(Value::String).collect::<Vec<_>>(),
        "workflows": [],
        "missed": [],
        "elapsed_service_seconds": null,
        "dependencies": {},
    });
    if !problems.is_empty() {
        return result;
    }
    if !exercise.is_object() {
        set_key(&mut result, "failures", json!(["exercise must be a JSON object"]));
        return result;
    }
    set_key(&mut result, "dependencies", dependency_states(exercise));

    for flag in ["approved", "isolated", "synthetic"] {
        if !matches!(get_field(exercise, flag), Some(Value::Bool(true))) {
            problems.push(format!("exercise.{} must be true", flag));
        }
    }
    require_value(get_field(exercise, "exercise_id"), "text", "exercise.exercise_id", &mut problems);
    require_value(get_field(exercise, "owner_role"), "text", "exercise.owner_role", &mut problems);
    require_value(
        get_field(exercise, "evidence_reference"),
        "evidence",
        "exercise.evidence_reference",
        &mut problems,
    );
    if !py_eq(&get_or_null(exercise, "objectives_version"), &get_or_null(objectives, "version")) {
        problems.push("exercise.objectives_version must match the approved objectives version".to_string());
    }
    if schema_text(get_field(exercise, "owner_role").unwrap_or(&Value::Null))
        && !py_eq(&get_or_null(exercise, "owner_role"), &get_or_null(objectives, "owner_role"))
    {
        problems.push("exercise.owner_role must be the objective owner role".to_string());
    }
    let outage = schema_moment(&get_or_null(exercise, "outage_started_at"));
    let started = schema_moment(&get_or_null(exercise, "started_at"));
    let service = schema_moment(&get_or_null(exercise, "service_restored_at"));
    for (value, label) in [
        (outage, "outage_started_at"),
        (started, "started_at"),
        (service, "service_restored_at"),
    ] {
        if value.is_none() {
            problems.push(format!("exercise.{} must be an ISO-8601 timestamp", label));
        }
    }
    if let (Some(outage_m), Some(started_m), Some(service_m)) = (outage, started, service) {
        if started_m < outage_m {
            problems.push("exercise.started_at must not precede the outage".to_string());
        }
        if service_m < started_m {
            problems.push("exercise.service_restored_at must not precede recovery start".to_string());
        }
        if service_m >= outage_m {
            set_key(
                &mut result,
                "elapsed_service_seconds",
                json!(service_m.seconds_since(&outage_m)),
            );
        }
    }
    let approved_at = schema_moment(&get_or_null(objectives, "approved_at"));
    let review_days_value = get_or_null(objectives, "review_period_days");
    if let (Some(approved_m), Some(started_m)) = (approved_at, started) {
        if approved_m > started_m {
            problems.push(
                "objectives.approved_at must not follow exercise.started_at: a retrospective assessment cannot approve a past exercise"
                    .to_string(),
            );
        } else if schema_integer(&review_days_value, 1) {
            let days = review_days_value.as_i64().unwrap_or(0);
            if started_m.micros > approved_m.micros + days * 86_400 * 1_000_000 {
                problems.push("objectives.approved_at is outside its review window for this exercise".to_string());
            }
        }
    }

    match get_field(exercise, "dependencies").and_then(Value::as_object) {
        None => problems.push("exercise.dependencies must record every dependency restore".to_string()),
        Some(dependencies) => {
            for name in EXERCISE_DEPENDENCIES {
                let entry = match dependencies.get(name).and_then(Value::as_object) {
                    Some(e) => e,
                    None => {
                        problems.push(format!("exercise.dependencies.{} is missing", name));
                        continue;
                    }
                };
                if !matches!(entry.get("restored"), Some(Value::Bool(true))) {
                    problems.push(format!("exercise.dependencies.{} was not restored", name));
                }
                require_value(
                    entry.get("verified_at"),
                    "time",
                    &format!("exercise.dependencies.{}.verified_at", name),
                    &mut problems,
                );
                require_value(
                    entry.get("evidence_reference"),
                    "evidence",
                    &format!("exercise.dependencies.{}.evidence_reference", name),
                    &mut problems,
                );
            }
        }
    }

    let empty_workflows: Vec<Value> = Vec::new();
    let workflows = match get_field(exercise, "workflows") {
        Some(Value::Array(a)) => a,
        _ => {
            problems.push("exercise.workflows must trace each critical workflow".to_string());
            &empty_workflows
        }
    };
    let mut present: HashMap<String, Value> = HashMap::new();
    for (index, workflow) in workflows.iter().enumerate() {
        let id = get_field(workflow, "id");
        match id {
            Some(v) if workflow.is_object() && schema_text(v) => {
                let identifier = v.as_str().unwrap_or("").to_string();
                if present.contains_key(&identifier) {
                    problems.push(format!("exercise.workflows repeats `{}`", identifier));
                }
                present.insert(identifier, workflow.clone());
            }
            _ => problems.push(format!("exercise.workflows[{}].id is required", index)),
        }
    }
    if present.is_empty() {
        problems.push(
            "exercise.workflows is empty: a manifest self-test alone cannot close this item".to_string(),
        );
    }
    let mut objective_workflows: Vec<(String, Value)> = Vec::new();
    if let Some(list) = get_field(objectives, "workflows").and_then(Value::as_array) {
        for workflow in list {
            if let Some(identifier) = get_str(workflow, "id") {
                objective_workflows.push((identifier, workflow.clone()));
            }
        }
    }
    let bounds = Bounds { outage, started, service };
    let mut measured_workflows: Vec<Value> = Vec::new();
    let mut missed: Vec<Value> = Vec::new();
    for (identifier, objective) in &objective_workflows {
        match present.get(identifier) {
            None => {
                problems.push(format!("exercise is missing critical workflow `{}`", identifier));
                measured_workflows.push(missing_measurement(objective));
            }
            Some(workflow) => {
                let (found, measurement) = workflow_findings(workflow, objective, &bounds);
                problems.extend(found);
                let mut missed_objectives: Vec<&str> = Vec::new();
                for key in ["rto_met", "rpo_met"] {
                    if let Some(Value::Bool(false)) = get_field(&measurement, key) {
                        missed_objectives.push(key.trim_end_matches("_met"));
                    }
                }
                if !missed_objectives.is_empty() {
                    missed.push(json!({"workflow": identifier, "objectives": missed_objectives}));
                }
                measured_workflows.push(measurement);
            }
        }
    }
    let objective_ids: HashSet<&str> = objective_workflows.iter().map(|(id, _)| id.as_str()).collect();
    let mut extra_ids: Vec<String> = present
        .keys()
        .filter(|id| !objective_ids.contains(id.as_str()))
        .cloned()
        .collect();
    extra_ids.sort();
    for identifier in extra_ids {
        problems.push(format!(
            "exercise.workflows contains `{}`, which the objectives do not own",
            identifier
        ));
    }
    set_key(&mut result, "workflows", Value::Array(measured_workflows));
    set_key(&mut result, "missed", Value::Array(missed.clone()));

    let checks = match get_field(exercise, "integrity_checks").and_then(Value::as_array) {
        Some(c) if !c.is_empty() => Some(c),
        _ => {
            problems.push("exercise.integrity_checks must record the runtime integrity checks".to_string());
            None
        }
    };
    let mut kinds: HashSet<String> = HashSet::new();
    if let Some(checks) = checks {
        for (index, check) in checks.iter().enumerate() {
            let label = format!("exercise.integrity_checks[{}]", index);
            let obj = match check.as_object() {
                Some(o) => o,
                None => {
                    problems.push(format!("{} must be an object", label));
                    continue;
                }
            };
            require_value(obj.get("name"), "text", &format!("{}.name", label), &mut problems);
            require_value(obj.get("kind"), "text", &format!("{}.kind", label), &mut problems);
            require_value(
                obj.get("evidence_reference"),
                "evidence",
                &format!("{}.evidence_reference", label),
                &mut problems,
            );
            if !matches!(obj.get("passed"), Some(Value::Bool(true))) {
                problems.push(format!("{} `{}` failed", label, py_display(&get_or_null(check, "kind"))));
            }
            if schema_text(obj.get("kind").unwrap_or(&Value::Null)) {
                let kind = obj.get("kind").and_then(Value::as_str).unwrap_or("").to_string();
                kinds.insert(kind);
            }
        }
        for kind in INTEGRITY_KINDS {
            if !kinds.contains(kind) {
                problems.push(format!(
                    "exercise.integrity_checks is missing a passed `{}` check",
                    kind
                ));
            }
        }
        if kinds.iter().all(|k| k == "manifest" || k == "manifest_self_test" || k == "self_test") {
            problems.push(
                "integrity checks are only a manifest self-test; a real recovery trace is required"
                    .to_string(),
            );
        }
    }

    match get_field(exercise, "cleanup").and_then(Value::as_object) {
        None => problems.push("exercise.cleanup must record removal of the synthetic environment".to_string()),
        Some(cleanup) => {
            if !matches!(cleanup.get("completed"), Some(Value::Bool(true))) {
                problems.push("exercise.cleanup did not complete".to_string());
            }
            require_value(cleanup.get("verified_at"), "time", "exercise.cleanup.verified_at", &mut problems);
            require_value(
                cleanup.get("evidence_reference"),
                "evidence",
                "exercise.cleanup.evidence_reference",
                &mut problems,
            );
            let zero = json!(0);
            if !py_eq(cleanup.get("synthetic_artifacts_remaining").unwrap_or(&Value::Null), &zero) {
                problems.push("exercise.cleanup must leave no synthetic artifacts behind".to_string());
            }
        }
    }

    let failure_list: Vec<Value> = match get_field(exercise, "failures") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(a)) => a.clone(),
        Some(_) => {
            problems.push("exercise.failures must be a list".to_string());
            Vec::new()
        }
    };
    for (index, failure) in failure_list.iter().enumerate() {
        let label = format!("exercise.failures[{}]", index);
        let obj = match failure.as_object() {
            Some(o) => o,
            None => {
                problems.push(format!("{} must be an object", label));
                continue;
            }
        };
        for key in ["summary", "decision", "owner_role", "corrective_action"] {
            require_value(obj.get(key), "text", &format!("{}.{}", label, key), &mut problems);
        }
        require_value(obj.get("due_at"), "time", &format!("{}.due_at", label), &mut problems);
        if obj.get("status").and_then(Value::as_str) == Some("closed") {
            require_value(obj.get("closed_at"), "time", &format!("{}.closed_at", label), &mut problems);
        }
    }

    if !missed.is_empty() {
        let repeat_value = get_field(exercise, "repeat_exercise");
        let repeats: Vec<Value> = match repeat_value {
            Some(Value::Array(a)) => a.clone(),
            Some(Value::Object(_)) => vec![repeat_value.cloned().unwrap_or(Value::Null)],
            _ => Vec::new(),
        };
        for missed_entry in missed.iter() {
            let workflow_id = get_str(missed_entry, "workflow").unwrap_or_default();
            let matched = repeats.iter().find(|entry| {
                get_field(entry, "workflow_id").and_then(Value::as_str).map(str::to_string)
                    == Some(workflow_id.clone())
            });
            match matched {
                None => problems.push(format!(
                    "workflow `{}` missed an objective and needs a repeat exercise",
                    workflow_id
                )),
                Some(match_entry) => {
                    require_value(
                        get_field(match_entry, "corrective_action"),
                        "text",
                        &format!("repeat exercise `{}`.corrective_action", workflow_id),
                        &mut problems,
                    );
                    require_value(
                        get_field(match_entry, "scheduled_for"),
                        "time",
                        &format!("repeat exercise `{}`.scheduled_for", workflow_id),
                        &mut problems,
                    );
                    if get_field(match_entry, "status").and_then(Value::as_str) != Some("passed") {
                        problems.push(format!(
                            "workflow `{}` repeat exercise has not passed",
                            workflow_id
                        ));
                    }
                }
            }
        }
    }

    set_key(
        &mut result,
        "failures",
        Value::Array(problems.iter().cloned().map(Value::String).collect()),
    );
    result
}

// ---------------------------------------------------------------------------
// Recovery exercise report (scripts/recovery_exercise_report.py).
// ---------------------------------------------------------------------------
fn invalid_timeline(item: &Value) -> bool {
    for key in ["rto", "rpo"] {
        let state = get_field(item, &format!("{}_state", key));
        let reason = get_field(item, &format!("{}_reason", key));
        if let Some(Value::String(s)) = state {
            if s == "invalid" {
                let missing = match reason {
                    None | Some(Value::Null) => true,
                    Some(Value::String(r)) => {
                        r == "unmeasured"
                            || r == "missing_ready_at"
                            || r == "missing_newest_recoverable_at"
                    }
                    Some(_) => false,
                };
                if !missing {
                    return true;
                }
            }
        }
    }
    false
}

fn timing_cell(item: &Value, key: &str) -> String {
    let state = get_field(item, &format!("{}_state", key)).and_then(Value::as_str);
    if invalid_timeline(item) && state == Some("invalid") {
        let reason = get_field(item, &format!("{}_reason", key)).cloned().unwrap_or(Value::Null);
        return format!("invalid — {}", py_display(&reason));
    }
    seconds_value(get_field(item, &format!("{}_seconds", key)))
}

fn timing_verdict(item: &Value) -> String {
    if invalid_timeline(item) {
        return "INVALID".to_string();
    }
    let rto = get_field(item, "rto_met");
    let rpo = get_field(item, "rpo_met");
    if matches!(rto, Some(Value::Bool(false))) || matches!(rpo, Some(Value::Bool(false))) {
        return "FAIL".to_string();
    }
    if matches!(rto, Some(Value::Bool(true))) && matches!(rpo, Some(Value::Bool(true))) {
        return "PASS".to_string();
    }
    "unverified".to_string()
}

fn render_report(objectives: &Value, exercise: &Value, result: &Value) -> String {
    let empty_obj = json!({});
    let objectives = if objectives.is_object() { objectives } else { &empty_obj };
    let exercise = if exercise.is_object() { exercise } else { &empty_obj };
    let result = if result.is_object() { result } else { &empty_obj };
    let findings: Vec<Value> = match get_field(result, "failures") {
        Some(Value::Array(items)) => items.clone(),
        Some(other) if py_truthy(other) => vec![Value::String(py_display(other))],
        _ => Vec::new(),
    };
    let passed = findings.is_empty();
    let mut dependencies = get_field(result, "dependencies").cloned().unwrap_or(Value::Null);
    if !dependencies.as_object().map_or(false, |m| !m.is_empty()) {
        dependencies = dependency_states(exercise);
    }
    let measured: Vec<Value> = get_field(result, "workflows")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let workflows: Vec<Value> = measured
        .iter()
        .map(|item| if item.is_object() { item.clone() } else { json!({}) })
        .collect();

    let field_or_empty = |value: &Value, key: &str| -> String {
        match get_field(value, key) {
            None => String::new(),
            Some(v) => py_display(v),
        }
    };
    let display_or_unavailable = |value: Option<&Value>| -> String {
        match value {
            Some(v) if py_truthy(v) => py_display(v),
            _ => "unavailable".to_string(),
        }
    };
    let mut lines: Vec<String> = vec![
        "# End-to-end recovery exercise".to_string(),
        String::new(),
        format!("- exercise: `{}`", field_or_empty(exercise, "exercise_id")),
        format!(
            "- objectives: `{}` approved by `{}` on {}, reviewed every {} day(s)",
            field_or_empty(objectives, "version"),
            field_or_empty(objectives, "approved_by_role"),
            field_or_empty(objectives, "approved_at"),
            field_or_empty(objectives, "review_period_days")
        ),
        format!("- owner role: `{}`", field_or_empty(objectives, "owner_role")),
        format!(
            "- restricted evidence: `{}`",
            field_or_empty(exercise, "evidence_reference")
        ),
        format!("- result: **{}**", if passed { "PASS" } else { "FAIL" }),
        String::new(),
        "## Measurements (recovery time and recovery point are separate)".to_string(),
        String::new(),
        "| workflow | workflow evidence | RTO actual | RTO objective | RPO actual | RPO objective | Timing verdict |".to_string(),
        "|---|---|---:|---:|---:|---:|---|".to_string(),
    ];
    for item in workflows.iter() {
        let evidence_verdict = if json_truthy_field(item, "missing") {
            "FAIL"
        } else {
            match get_field(item, "evidence_met") {
                Some(Value::Bool(true)) => "PASS",
                Some(Value::Bool(false)) => "FAIL",
                _ => "unverified",
            }
        };
        let id_value = get_field(item, "id").cloned().unwrap_or(Value::Null);
        let id_text = if py_truthy(&id_value) { py_display(&id_value) } else { "unknown".to_string() };
        lines.push(format!(
            "| `{}` | {} | {} | {} | {} | {} | {} |",
            id_text,
            evidence_verdict,
            timing_cell(item, "rto"),
            seconds_value(get_field(item, "rto_objective")),
            timing_cell(item, "rpo"),
            seconds_value(get_field(item, "rpo_objective")),
            timing_verdict(item)
        ));
    }
    if let Some(elapsed) = get_field(result, "elapsed_service_seconds") {
        if elapsed.is_number() {
            lines.push(String::new());
            lines.push(format!(
                "Service restoration elapsed: **{}** from the outage.",
                seconds_value(Some(elapsed))
            ));
            lines.push(String::new());
        }
    }
    lines.push(String::new());
    lines.push("## Trace".to_string());
    lines.push(String::new());
    lines.push("| workflow | steps recorded |".to_string());
    lines.push("|---|---|".to_string());
    for item in workflows.iter() {
        let id_value = get_field(item, "id").cloned().unwrap_or(Value::Null);
        let id_text = if py_truthy(&id_value) { py_display(&id_value) } else { "unknown".to_string() };
        let recorded = match get_field(item, "steps").and_then(Value::as_array) {
            Some(steps) if !steps.is_empty() => steps.iter().map(py_display).collect::<Vec<_>>().join(", "),
            _ => "none".to_string(),
        };
        lines.push(format!("| `{}` | {} |", id_text, recorded));
    }
    lines.push(String::new());
    lines.push("## Dependency evidence".to_string());
    lines.push(String::new());
    lines.push("| dependency | state | verified at | evidence reference |".to_string());
    lines.push("|---|---|---|---|".to_string());
    for name in EXERCISE_DEPENDENCIES {
        let state_obj = match get_field(&dependencies, name) {
            Some(v) if v.is_object() => v.clone(),
            _ => json!({}),
        };
        let state_text = match get_field(&state_obj, "state") {
            Some(v) => py_display(v),
            None => "unverified".to_string(),
        };
        let verified = display_or_unavailable(get_field(&state_obj, "verified_at"));
        let reference = display_or_unavailable(get_field(&state_obj, "reference"));
        lines.push(format!("| {} | {} | {} | `{}` |", name, state_text, verified, reference));
    }
    lines.push(String::new());
    lines.push("## Integrity checks".to_string());
    lines.push(String::new());
    if let Some(checks) = get_field(exercise, "integrity_checks").and_then(Value::as_array) {
        for check in checks {
            if check.is_object() {
                let kind = field_or_empty(check, "kind");
                let passed_check = json_truthy_field(check, "passed");
                let reference = field_or_empty(check, "evidence_reference");
                lines.push(format!(
                    "- {}: {} — `{}`",
                    kind,
                    if passed_check { "PASS" } else { "FAIL" },
                    reference
                ));
            }
        }
    }
    lines.push(String::new());
    lines.push("## Decisions and failures".to_string());
    lines.push(String::new());
    let failures: Vec<Value> = get_field(exercise, "failures")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if !failures.is_empty() {
        for failure in failures.iter() {
            if !failure.is_object() {
                continue;
            }
            lines.push(format!(
                "- {} — decision: {}; corrective action: {} (owner `{}`, due {})",
                field_or_empty(failure, "summary"),
                field_or_empty(failure, "decision"),
                field_or_empty(failure, "corrective_action"),
                field_or_empty(failure, "owner_role"),
                field_or_empty(failure, "due_at")
            ));
        }
    } else {
        lines.push("- none recorded".to_string());
    }
    let cleanup = match get_field(exercise, "cleanup") {
        Some(v) if v.is_object() => v.clone(),
        _ => json!({}),
    };
    let completed = match get_field(&cleanup, "completed") {
        Some(Value::Null) | None => "unavailable".to_string(),
        Some(v) => py_display(v),
    };
    let artifacts = match get_field(&cleanup, "synthetic_artifacts_remaining") {
        Some(Value::Null) | None => "unavailable".to_string(),
        Some(v) => py_display(v),
    };
    lines.push(String::new());
    lines.push("## Cleanup".to_string());
    lines.push(String::new());
    lines.push(format!(
        "- completed: {} at {}; synthetic artifacts remaining: {}",
        completed,
        display_or_unavailable(get_field(&cleanup, "verified_at")),
        artifacts
    ));
    lines.push(format!(
        "- evidence: `{}`",
        display_or_unavailable(get_field(&cleanup, "evidence_reference"))
    ));
    if !findings.is_empty() {
        lines.push(String::new());
        lines.push("## Findings".to_string());
        lines.push(String::new());
        for finding in findings.iter() {
            lines.push(format!("- {}", py_display(finding)));
        }
    }
    lines.push(String::new());
    lines.push("A passing report is exercise evidence, not a certification. A missed objective stays open until the corrective action and repeat exercise pass.".to_string());
    lines.push(String::new());
    lines.join("\n")
}

// ---------------------------------------------------------------------------
// Timeline acceptance self-test (scripts/recovery_exercise_timeline_selftest.py).
// ---------------------------------------------------------------------------
fn failures_contain(result: &Value, needle: &str) -> bool {
    get_field(result, "failures")
        .and_then(Value::as_array)
        .map_or(false, |items| items.iter().any(|item| py_display(item).contains(needle)))
}

fn workflow_at<'a>(measured: &'a Value, index: usize) -> Option<&'a Value> {
    measured.get("workflows").and_then(Value::as_array).and_then(|a| a.get(index))
}

fn workflow_metric(measured: &Value, index: usize, key: &str) -> Option<f64> {
    workflow_at(measured, index).and_then(|wf| get_field(wf, key)).and_then(Value::as_f64)
}

fn workflow_is_null(measured: &Value, index: usize, key: &str) -> bool {
    workflow_at(measured, index)
        .and_then(|wf| get_field(wf, key))
        .map_or(false, Value::is_null)
}

fn timeline_case(
    objectives: &Value,
    exercise: &Value,
    mutator: impl FnOnce(&mut Value),
) -> (Value, Value) {
    let mut data = exercise.clone();
    mutator(&mut data);
    let measured = evaluate(objectives, &data);
    (data, measured)
}

fn timeline_self_test<F: FnMut(bool, &str)>(objectives: &Value, exercise: &Value, check: &mut F) {

    let (_, measured) = timeline_case(objectives, exercise, |entry: &mut Value| {
        if let Some(wf) = entry.get_mut("workflows").and_then(Value::as_array_mut).and_then(|a| a.get_mut(0)) {
            set_key(wf, "ready_at", json!("2026-11-30T23:59:00Z"));
            if let Some(trace) = wf.get_mut("trace").and_then(Value::as_array_mut) {
                for step in trace.iter_mut() {
                    if let Some(at) = get_str(step, "at") {
                        set_key(step, "at", json!(at.replace("2026-12-01", "2026-11-30")));
                    }
                }
            }
        }
    });
    check(
        failures_contain(&measured, "trace_outside_recovery"),
        "a previous-day trace must be rejected as trace_outside_recovery",
    );
    check(
        workflow_is_null(&measured, 0, "rto_seconds"),
        "a rejected RTO must never be reported as zero",
    );
    check(
        workflow_metric(&measured, 0, "rpo_seconds") == Some(120.0),
        "a valid RPO must survive a rejected RTO",
    );
    check(
        workflow_metric(&measured, 1, "rto_seconds") == Some(2280.0),
        "the other workflow must keep its measurement",
    );

    let (row3, measured) = timeline_case(objectives, exercise, |entry: &mut Value| {
        if let Some(wf) = entry.get_mut("workflows").and_then(Value::as_array_mut).and_then(|a| a.get_mut(0)) {
            set_key(wf, "newest_recoverable_at", json!("2026-12-01T00:39:00Z"));
        }
    });
    check(
        failures_contain(&measured, "invalid_recovery_point"),
        "a recovery point after readiness must be rejected as invalid_recovery_point",
    );
    check(
        workflow_is_null(&measured, 0, "rpo_seconds"),
        "a rejected RPO must never be reported as zero",
    );
    check(
        workflow_metric(&measured, 0, "rto_seconds") == Some(2100.0),
        "a valid RTO must survive a rejected RPO",
    );
    let rendered = render_report(objectives, &row3, &measured);
    check(
        rendered.contains("invalid_recovery_point") && !rendered.contains("| 0s |"),
        "rejected evidence must stay visible in the Markdown report",
    );
    let payload = serde_json::to_string_pretty(&measured).unwrap_or_default();
    check(
        payload.contains("\"rpo_state\": \"invalid\"")
            && payload.contains("\"rpo_reason\": \"invalid_recovery_point\"")
            && payload.contains("\"rto_seconds\": 2100.0"),
        "a rejected RPO must keep the valid RTO and name its reason in JSON",
    );

    let (_, measured) = timeline_case(objectives, exercise, |entry: &mut Value| {
        if let Some(wf) = entry.get_mut("workflows").and_then(Value::as_array_mut).and_then(|a| a.get_mut(0)) {
            if let Some(step) = wf.get_mut("trace").and_then(Value::as_array_mut).and_then(|a| a.get_mut(0)) {
                set_key(step, "at", json!("2026-12-01T00:21:00Z"));
            }
        }
    });
    check(
        failures_contain(&measured, "chronological"),
        "an out-of-order trace must be rejected",
    );
    check(
        workflow_is_null(&measured, 0, "rto_seconds"),
        "an out-of-order trace must not produce an RTO",
    );

    let mut late = objectives.clone();
    set_key(&mut late, "approved_at", json!("2026-12-02T00:00:00Z"));
    check(
        failures_contain(&evaluate(&late, exercise), "retrospective"),
        "an objective approved after the exercise started must be rejected",
    );

    let (zero_loss, measured) = timeline_case(objectives, exercise, |entry: &mut Value| {
        if let Some(wf) = entry.get_mut("workflows").and_then(Value::as_array_mut).and_then(|a| a.get_mut(0)) {
            set_key(wf, "newest_recoverable_at", json!("2026-12-01T00:00:00Z"));
        }
    });
    check(
        get_field(&measured, "failures").and_then(Value::as_array).map_or(false, |a| a.is_empty())
            && workflow_metric(&measured, 0, "rpo_seconds") == Some(0.0),
        "equality at the outage is a genuine zero-loss measurement",
    );
    check(
        render_report(objectives, &zero_loss, &measured)
            .matches("| 0s | 300s | PASS |")
            .count()
            == 1,
        "a genuine zero-loss row must be distinguishable from rejected evidence",
    );

    let (_, measured) = timeline_case(objectives, exercise, |entry: &mut Value| {
        if let Some(wf) = entry.get_mut("workflows").and_then(Value::as_array_mut).and_then(|a| a.get_mut(0)) {
            set_key(wf, "ready_at", json!("2026-12-01T01:00:00Z"));
            set_key(wf, "newest_recoverable_at", json!("2026-11-30T23:55:00Z"));
        }
    });
    check(
        get_field(&measured, "failures").and_then(Value::as_array).map_or(false, |a| a.is_empty())
            && matches!(workflow_at(&measured, 0).and_then(|w| get_field(w, "rto_met")), Some(Value::Bool(true)))
            && matches!(workflow_at(&measured, 0).and_then(|w| get_field(w, "rpo_met")), Some(Value::Bool(true))),
        "equality at both objectives must pass",
    );

    let (beyond, measured) = timeline_case(objectives, exercise, |entry: &mut Value| {
        if let Some(wf) = entry.get_mut("workflows").and_then(Value::as_array_mut).and_then(|a| a.get_mut(0)) {
            set_key(wf, "ready_at", json!("2026-12-01T01:00:01Z"));
            set_key(wf, "newest_recoverable_at", json!("2026-11-30T23:54:59Z"));
        }
    });
    check(
        failures_contain(&measured, "missed its RTO"),
        "one second beyond the RTO must be a measured miss",
    );
    check(
        failures_contain(&measured, "missed its RPO"),
        "one second beyond the RPO must be a measured miss",
    );
    check(
        render_report(objectives, &beyond, &measured).contains("| 3601s | 3600s | 301s | 300s | FAIL |"),
        "a one-second miss must stay visible in the Markdown report",
    );

    let (_, measured) = timeline_case(objectives, exercise, |entry: &mut Value| {
        set_key(entry, "outage_started_at", json!("2026-11-30T19:00:00-05:00"));
        set_key(entry, "started_at", json!("2026-12-01T05:05:00+05:00"));
        set_key(entry, "service_restored_at", json!("2026-11-30T19:40:00-05:00"));
        if let Some(wf) = entry.get_mut("workflows").and_then(Value::as_array_mut).and_then(|a| a.get_mut(0)) {
            set_key(wf, "ready_at", json!("2026-11-30T19:35:00-05:00"));
            set_key(wf, "newest_recoverable_at", json!("2026-11-30T18:58:00-05:00"));
        }
    });
    check(
        get_field(&measured, "failures").and_then(Value::as_array).map_or(false, |a| a.is_empty())
            && get_field(&measured, "elapsed_service_seconds").and_then(Value::as_f64) == Some(2400.0)
            && workflow_metric(&measured, 0, "rto_seconds") == Some(2100.0)
            && workflow_metric(&measured, 0, "rpo_seconds") == Some(120.0),
        "equivalent timezone offsets must measure the same timeline",
    );
}

// ---------------------------------------------------------------------------
// Recovery exercise CLI and self-test (scripts/recovery_exercise.py).
// ---------------------------------------------------------------------------
fn build_self_test_fixture() -> Option<(Value, Value)> {
    let mut objectives = objectives_template();
    set_key(&mut objectives, "version", json!("2026-12"));
    set_key(&mut objectives, "owner_role", json!("platform-oncall"));
    set_key(&mut objectives, "approved_by_role", json!("ciso"));
    set_key(&mut objectives, "approved_at", json!("2026-12-01T00:00:00Z"));
    set_key(&mut objectives, "review_period_days", json!(365));
    set_key(&mut objectives, "evidence_reference", json!("private:risk-3586"));
    set_key(&mut objectives, "degraded_operation", json!("read-only mode; new writes paused"));
    set_key(
        &mut objectives,
        "escalation",
        json!("SEV1 to the incident commander when isolation is in doubt"),
    );
    let mut obj_deps = Map::new();
    for name in EXERCISE_DEPENDENCIES {
        obj_deps.insert(name.to_string(), json!({"owner_role": "service-owner", "recovery": "restore and verify"}));
    }
    set_key(&mut objectives, "dependencies", Value::Object(obj_deps));
    if let Some(workflows) = objectives.get_mut("workflows").and_then(Value::as_array_mut) {
        for workflow in workflows.iter_mut() {
            let kind = get_str(workflow, "kind").unwrap_or_default();
            let saved = kind == "saved_document";
            set_key(workflow, "business_impact", json!("customer-visible work stops"));
            set_key(workflow, "owner_role", json!("service-owner"));
            set_key(workflow, "rto_seconds", json!(if saved { 3600 } else { 7200 }));
            set_key(workflow, "rpo_seconds", json!(if saved { 300 } else { 900 }));
        }
    }

    let mut exercise = exercise_template();
    set_key(&mut exercise, "exercise_id", json!("synthetic-2026-12"));
    set_key(&mut exercise, "objectives_version", json!("2026-12"));
    set_key(&mut exercise, "approved", json!(true));
    set_key(&mut exercise, "isolated", json!(true));
    set_key(&mut exercise, "synthetic", json!(true));
    set_key(&mut exercise, "owner_role", json!("platform-oncall"));
    set_key(&mut exercise, "evidence_reference", json!("private:exercise-3586"));
    set_key(&mut exercise, "outage_started_at", json!("2026-12-01T00:00:00Z"));
    set_key(&mut exercise, "started_at", json!("2026-12-01T00:05:00Z"));
    set_key(&mut exercise, "service_restored_at", json!("2026-12-01T00:40:00Z"));
    let mut exercise_deps = Map::new();
    for name in EXERCISE_DEPENDENCIES {
        exercise_deps.insert(
            name.to_string(),
            json!({
                "restored": true,
                "verified_at": "2026-12-01T00:25:00Z",
                "evidence_reference": format!("private:{}-3586", name),
            }),
        );
    }
    set_key(&mut exercise, "dependencies", Value::Object(exercise_deps));
    let integrity_checks = json!([
        {"name": "schema survived", "kind": "schema", "passed": true, "evidence_reference": "private:schema-3586"},
        {"name": "row counts match", "kind": "row_counts", "passed": true, "evidence_reference": "private:row_counts-3586"},
        {"name": "tenant probes zero", "kind": "tenant_isolation", "passed": true, "evidence_reference": "private:tenant_isolation-3586"},
        {"name": "document checksum", "kind": "document_checksum", "passed": true, "evidence_reference": "private:document_checksum-3586"},
        {"name": "queue state", "kind": "queue_state", "passed": true, "evidence_reference": "private:queue_state-3586"},
    ]);
    set_key(&mut exercise, "integrity_checks", integrity_checks);
    set_key(&mut exercise, "failures", json!([]));
    set_key(
        &mut exercise,
        "cleanup",
        json!({
            "completed": true,
            "verified_at": "2026-12-01T01:00:00Z",
            "synthetic_artifacts_remaining": 0,
            "evidence_reference": "private:cleanup-3586",
        }),
    );
    let base_trace = |kind: &str| -> Vec<Value> {
        let mut trace = vec![
            json!({"step": "restore", "at": "2026-12-01T00:06:00Z", "ok": true, "evidence_reference": "private:restore-3586"}),
            json!({"step": "sign_in", "at": "2026-12-01T00:10:00Z", "ok": true, "signed_in": true,
                   "tenant_matches": true, "synthetic_identity": "synthetic-user", "evidence_reference": "private:signin-3586"}),
            json!({"step": "access_check", "at": "2026-12-01T00:12:00Z", "ok": true, "own_access": "granted",
                   "other_tenant_access": "denied", "scope_matches": true, "evidence_reference": "private:access-3586"}),
            json!({"step": "reopen", "at": "2026-12-01T00:20:00Z", "ok": true, "reopened": true,
                   "checksum_before": "sha256:abc", "checksum_after": "sha256:abc", "evidence_reference": "private:reopen-3586"}),
        ];
        if kind == "pending_workflow" {
            trace.push(json!({"step": "queue_resume", "at": "2026-12-01T00:37:00Z", "ok": true,
                "safe_resume": true, "pending_before": 3, "resumed": 3, "duplicates": 0,
                "lost": 0, "evidence_reference": "private:queue-3586"}));
        }
        trace
    };
    set_key(
        &mut exercise,
        "workflows",
        json!([
            {"id": "saved-document", "kind": "saved_document", "ready_at": "2026-12-01T00:35:00Z",
             "newest_recoverable_at": "2026-11-30T23:58:00Z", "trace": base_trace("saved_document")},
            {"id": "pending-workflow", "kind": "pending_workflow", "ready_at": "2026-12-01T00:38:00Z",
             "newest_recoverable_at": "2026-11-30T23:55:00Z", "trace": base_trace("pending_workflow")},
        ]),
    );
    Some((objectives, exercise))
}

fn report_for_exercise(objectives: &Value, exercise: &Value, mutator: impl FnOnce(&mut Value)) -> (Value, String) {
    let mut data = exercise.clone();
    mutator(&mut data);
    let measured = evaluate(objectives, &data);
    let report = render_report(objectives, &data, &measured);
    (measured, report)
}

fn workflow_row(rendered: &str, identifier: &str) -> String {
    let prefix = format!("| `{}` |", identifier);
    rendered
        .lines()
        .find(|line| line.starts_with(&prefix))
        .unwrap_or("")
        .to_string()
}

fn load_json_file(path: &str, label: &str) -> Result<Value, String> {
    let file = Path::new(path);
    if !file.is_file() {
        return Err(format!("{} not found: {}", label, path));
    }
    let text = fs::read_to_string(file).map_err(|e| format!("{} is not valid JSON: {}", label, e))?;
    serde_json::from_str(&text).map_err(|e| format!("{} is not valid JSON: {}", label, e))
}

fn recovery_exercise_self_test() -> i32 {
    let (objectives, exercise) = match build_self_test_fixture() {
        Some(pair) => pair,
        None => {
            eprintln!("self-test FAIL: cannot build fixture");
            return 1;
        }
    };
    let mut checks: i64 = 0;
    let mut failures: Vec<String> = Vec::new();
    let mut check = |condition: bool, label: &str| {
        checks += 1;
        if !condition {
            failures.push(label.to_string());
        }
    };

    let clean = evaluate(&objectives, &exercise);
    check(
        get_field(&clean, "failures").and_then(Value::as_array).map_or(false, |a| a.is_empty()),
        &format!(
            "clean exercise failed: {}",
            get_field(&clean, "failures").map(py_display).unwrap_or_default()
        ),
    );
    check(
        get_field(&clean, "elapsed_service_seconds").and_then(Value::as_f64) == Some(2400.0),
        "service restoration elapsed must be measured",
    );
    check(
        get_field(&clean, "workflows").and_then(Value::as_array).map_or(false, |a| a.len() == 2),
        "both critical workflows must be measured",
    );
    let report = render_report(&objectives, &exercise, &clean);
    check(
        report.contains("RTO actual") && report.contains("RPO actual"),
        "report must show RTO and RPO separately",
    );
    check(report.contains("Service restoration elapsed"), "report must show time to restore service");
    check(
        report.contains("| `saved-document` | PASS | 2100s | 3600s | 120s | 300s | PASS |"),
        "clean control must show verified evidence and exact timing",
    );
    check(
        report.contains("| authentication | restored | 2026-12-01T00:25:00Z | `private:authentication-3586` |"),
        "clean control must show a verified restored dependency",
    );

    timeline_self_test(&objectives, &exercise, &mut check);

    let (measured, failed_report) = report_for_exercise(&objectives, &exercise, |e| {
        if let Some(dep) = e.get_mut("dependencies").and_then(|v| v.get_mut("authentication")) {
            set_key(dep, "restored", json!(false));
        }
    });
    check(
        get_field(&measured, "dependencies")
            .and_then(|d| get_field(d, "authentication"))
            .and_then(|a| get_field(a, "state"))
            .and_then(Value::as_str)
            == Some("failed"),
        "a failed dependency must be typed as failed",
    );
    check(failed_report.contains("| authentication | failed |"), "report must label a failed dependency as failed");
    check(
        !failed_report.contains("| authentication | restored |"),
        "report must not label a failed dependency restored",
    );

    let (measured, missing_report) = report_for_exercise(&objectives, &exercise, |e| {
        if let Some(deps) = e.get_mut("dependencies").and_then(Value::as_object_mut) {
            deps.remove("authentication");
        }
    });
    check(
        get_field(&measured, "dependencies")
            .and_then(|d| get_field(d, "authentication"))
            .and_then(|a| get_field(a, "state"))
            .and_then(Value::as_str)
            == Some("missing"),
        "a missing dependency must be typed as missing",
    );
    check(missing_report.contains("| authentication | missing |"), "report must label a missing dependency as missing");

    let (measured, unverified_report) = report_for_exercise(&objectives, &exercise, |e| {
        if let Some(dep) = e.get_mut("dependencies").and_then(|v| v.get_mut("authentication")).and_then(Value::as_object_mut) {
            dep.remove("verified_at");
        }
    });
    check(
        get_field(&measured, "dependencies")
            .and_then(|d| get_field(d, "authentication"))
            .and_then(|a| get_field(a, "state"))
            .and_then(Value::as_str)
            == Some("unverified"),
        "a dependency without verification time must be unverified",
    );
    check(
        unverified_report.contains("| authentication | unverified |"),
        "report must expose unverified dependencies",
    );

    let (measured, _unverified_report) = report_for_exercise(&objectives, &exercise, |e| {
        if let Some(dep) = e.get_mut("dependencies").and_then(|v| v.get_mut("authentication")) {
            set_key(dep, "evidence_reference", json!(""));
        }
    });
    check(
        get_field(&measured, "dependencies")
            .and_then(|d| get_field(d, "authentication"))
            .and_then(|a| get_field(a, "state"))
            .and_then(Value::as_str)
            == Some("unverified"),
        "a dependency without evidence reference must be unverified",
    );

    let (measured, outage_report) = report_for_exercise(&objectives, &exercise, |e| {
        remove_key(e, "outage_started_at");
    });
    let workflow_ids: Vec<String> = get_field(&measured, "workflows")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|item| get_str(item, "id")).collect())
        .unwrap_or_default();
    check(
        workflow_ids == vec!["saved-document".to_string(), "pending-workflow".to_string()],
        "an unknown outage must still identify every required workflow",
    );
    check(
        get_field(&measured, "workflows").and_then(Value::as_array).map_or(false, |a| a.iter().all(|item| {
            matches!(get_field(item, "rto_seconds"), Some(Value::Null))
                && matches!(get_field(item, "rpo_seconds"), Some(Value::Null))
        })),
        "an unknown outage must leave actuals unavailable, not zero",
    );
    for identifier in ["saved-document", "pending-workflow"] {
        let row = workflow_row(&outage_report, identifier);
        check(
            row.contains("unavailable") && !row.contains("| 0s |"),
            &format!("{} must render unavailable without a crash", identifier),
        );
    }
    check(!outage_report.contains("None"), "an unknown outcome must not leak a Python None");

    let (measured, ready_report) = report_for_exercise(&objectives, &exercise, |e| {
        if let Some(wf) = e.get_mut("workflows").and_then(Value::as_array_mut).and_then(|a| a.get_mut(0)) {
            remove_key(wf, "ready_at");
        }
    });
    let row = workflow_row(&ready_report, "saved-document");
    check(
        row.contains("| unavailable | 3600s | 120s | 300s | unverified |"),
        "missing ready_at must show only the RTO unavailable",
    );
    check(
        workflow_metric(&measured, 0, "rpo_seconds") == Some(120.0),
        "a missing RTO must not erase an observed RPO",
    );
    check(!ready_report.contains("Nones"), "a missing value must not render as Nones");

    let (measured, zero_report) = report_for_exercise(&objectives, &exercise, |e| {
        if let Some(wf) = e.get_mut("workflows").and_then(Value::as_array_mut).and_then(|a| a.get_mut(0)) {
            set_key(wf, "newest_recoverable_at", json!("2026-12-01T00:00:00Z"));
        }
    });
    check(
        workflow_metric(&measured, 0, "rpo_seconds") == Some(0.0),
        "an observed zero-loss RPO must stay zero",
    );
    check(
        zero_report.contains("| 0s | 300s | PASS |"),
        "an observed zero must remain visible, not unavailable",
    );

    let (measured, precision_report) = report_for_exercise(&objectives, &exercise, |e| {
        if let Some(wf) = e.get_mut("workflows").and_then(Value::as_array_mut).and_then(|a| a.get_mut(0)) {
            set_key(wf, "newest_recoverable_at", json!("2026-11-30T23:54:59.900Z"));
        }
    });
    check(
        workflow_metric(&measured, 0, "rpo_seconds") == Some(300.1),
        "300.1 s must survive the evaluator",
    );
    check(
        precision_report.contains("| 300.1s | 300s | FAIL |"),
        "300.1 s must stay distinguishable from 300 s in the table",
    );
    check(
        precision_report.contains("missed its RPO: 300.1s"),
        "findings must keep the same precision as the table",
    );

    let (measured, reopen_report) = report_for_exercise(&objectives, &exercise, |e| {
        if let Some(wf) = e.get_mut("workflows").and_then(Value::as_array_mut).and_then(|a| a.get_mut(0)) {
            if let Some(step) = wf.get_mut("trace").and_then(Value::as_array_mut).and_then(|a| a.get_mut(3)) {
                set_key(step, "ok", json!(false));
            }
        }
    });
    check(
        matches!(
            workflow_at(&measured, 0).and_then(|w| get_field(w, "evidence_met")),
            Some(Value::Bool(false))
        ),
        "a failed step must fail workflow evidence",
    );
    check(
        reopen_report.contains("| `saved-document` | FAIL | 2100s | 3600s | 120s | 300s | PASS |"),
        "a failed step must be distinguishable from the timing verdict",
    );

    let (measured, absent_report) = report_for_exercise(&objectives, &exercise, |e| {
        if let Some(workflows) = e.get_mut("workflows").and_then(Value::as_array_mut) {
            if !workflows.is_empty() {
                workflows.remove(0);
            }
        }
    });
    check(
        workflow_at(&measured, 0).and_then(|w| get_str(w, "id")).as_deref() == Some("saved-document")
            && matches!(workflow_at(&measured, 0).and_then(|w| get_field(w, "missing")), Some(Value::Bool(true))),
        "a missing workflow must still produce an identified measurement",
    );
    check(
        absent_report.contains("| `saved-document` | FAIL | unavailable | 3600s | unavailable | 300s | unverified |"),
        "a missing workflow must render explicitly, not disappear",
    );

    for shape in [
        json!({}),
        json!([]),
        json!({"workflows": "unknown", "dependencies": []}),
        json!({"workflows": [null], "dependencies": {"authentication": null}}),
    ] {
        let measured = evaluate(&objectives, &shape);
        let rendered = render_report(&objectives, &shape, &measured);
        check(
            rendered.contains("End-to-end recovery exercise"),
            &format!("unknown shape {} must render without a crash", py_display(&shape)),
        );
    }
    check(
        render_report(&json!({}), &json!({}), &json!({})).starts_with("# End-to-end recovery exercise"),
        "missing objectives and result must render",
    );
    let malformed = render_report(&objectives, &exercise, &json!({"workflows": 5, "failures": "unknown"}));
    check(
        malformed.contains("End-to-end recovery exercise") && malformed.contains("**FAIL**"),
        "an unexpected result shape must render as a failure without a crash",
    );

    let temp_root = env::temp_dir().join(format!(
        "recovery-exercise-selftest-{}-{}",
        std::process::id(),
        SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0)
    ));
    if fs::create_dir_all(&temp_root).is_ok() {
        let objectives_path = temp_root.join("objectives.json");
        let exercise_path = temp_root.join("exercise.json");
        let report_path = temp_root.join("report.md");
        let json_path = temp_root.join("result.json");
        let _ = fs::write(&objectives_path, serde_json::to_string(&objectives).unwrap_or_default());
        let mut broken = exercise.clone();
        remove_key(&mut broken, "outage_started_at");
        let _ = fs::write(&exercise_path, serde_json::to_string(&broken).unwrap_or_default());
        let mut stdout: Vec<u8> = Vec::new();
        let mut stderr: Vec<u8> = Vec::new();
        let code = recovery_exercise_run(
            &[
                "--objectives".to_string(),
                objectives_path.display().to_string(),
                "--exercise".to_string(),
                exercise_path.display().to_string(),
                "--json".to_string(),
                json_path.display().to_string(),
                "--report".to_string(),
                report_path.display().to_string(),
            ],
            &mut stdout,
            &mut stderr,
        );
        let mut output = String::from_utf8_lossy(&stdout).to_string();
        output.push_str(&String::from_utf8_lossy(&stderr));
        check(code == 1, &format!("missing outage must exit 1, got {}", code));
        check(report_path.is_file() && json_path.is_file(), "missing outage must still write both reports");
        if report_path.is_file() {
            let rendered = fs::read_to_string(&report_path).unwrap_or_default();
            check(
                rendered.contains("saved-document") && rendered.contains("pending-workflow"),
                "report must identify each workflow",
            );
            check(!rendered.contains("| 0s |"), "an absent measurement must never appear as zero");
        }
        check(!output.contains("Traceback"), "missing outage must not print a traceback");
        let _ = fs::remove_dir_all(&temp_root);
    }

    let mutated = |mutator: &dyn Fn(&mut Value), target: &str| -> Vec<String> {
        let mut data = exercise.clone();
        if target == "objectives" {
            let mut obj_data = objectives.clone();
            mutator(&mut obj_data);
            objective_findings(&obj_data)
        } else {
            mutator(&mut data);
            get_field(&evaluate(&objectives, &data), "failures")
                .and_then(Value::as_array)
                .map(|a| a.iter().map(py_display).collect())
                .unwrap_or_default()
        }
    };
    let case_mutators: Vec<(&str, Box<dyn Fn(&mut Value)>, &str)> = vec![
        (
            "missing dependency",
            Box::new(|e| {
                if let Some(deps) = e.get_mut("dependencies").and_then(Value::as_object_mut) {
                    deps.remove("key_recovery");
                }
            }),
            "key_recovery",
        ),
        (
            "manifest only",
            Box::new(|e| set_key(e, "workflows", json!([]))),
            "workflows is empty",
        ),
        (
            "not isolated",
            Box::new(|e| set_key(e, "isolated", json!(false))),
            "isolated",
        ),
        (
            "missing sign-in",
            Box::new(|e| {
                if let Some(wf) = e.get_mut("workflows").and_then(Value::as_array_mut).and_then(|a| a.get_mut(0)) {
                    if let Some(trace) = wf.get_mut("trace").and_then(Value::as_array_mut) {
                        if trace.len() > 1 {
                            trace.remove(1);
                        }
                    }
                }
            }),
            "sign_in",
        ),
        (
            "cross-tenant allowed",
            Box::new(|e| {
                if let Some(step) = e
                    .get_mut("workflows")
                    .and_then(Value::as_array_mut)
                    .and_then(|a| a.get_mut(0))
                    .and_then(|w| w.get_mut("trace"))
                    .and_then(Value::as_array_mut)
                    .and_then(|a| a.get_mut(2))
                {
                    set_key(step, "other_tenant_access", json!("granted"));
                }
            }),
            "cross-tenant",
        ),
        (
            "checksum mismatch",
            Box::new(|e| {
                if let Some(step) = e
                    .get_mut("workflows")
                    .and_then(Value::as_array_mut)
                    .and_then(|a| a.get_mut(0))
                    .and_then(|w| w.get_mut("trace"))
                    .and_then(Value::as_array_mut)
                    .and_then(|a| a.get_mut(3))
                {
                    set_key(step, "checksum_after", json!("sha256:def"));
                }
            }),
            "checksum",
        ),
        (
            "duplicate queue work",
            Box::new(|e| {
                if let Some(step) = e
                    .get_mut("workflows")
                    .and_then(Value::as_array_mut)
                    .and_then(|a| a.get_mut(1))
                    .and_then(|w| w.get_mut("trace"))
                    .and_then(Value::as_array_mut)
                    .and_then(|a| a.get_mut(4))
                {
                    set_key(step, "duplicates", json!(1));
                }
            }),
            "duplicate",
        ),
        (
            "lost queue work",
            Box::new(|e| {
                if let Some(step) = e
                    .get_mut("workflows")
                    .and_then(Value::as_array_mut)
                    .and_then(|a| a.get_mut(1))
                    .and_then(|w| w.get_mut("trace"))
                    .and_then(Value::as_array_mut)
                    .and_then(|a| a.get_mut(4))
                {
                    set_key(step, "lost", json!(1));
                }
            }),
            "lost",
        ),
        (
            "RTO missed",
            Box::new(|e| {
                set_key(e, "service_restored_at", json!("2026-12-01T03:00:00Z"));
                if let Some(wf) = e.get_mut("workflows").and_then(Value::as_array_mut).and_then(|a| a.get_mut(0)) {
                    set_key(wf, "ready_at", json!("2026-12-01T02:00:00Z"));
                }
            }),
            "missed its RTO",
        ),
        (
            "RPO missed",
            Box::new(|e| {
                if let Some(wf) = e.get_mut("workflows").and_then(Value::as_array_mut).and_then(|a| a.get_mut(0)) {
                    set_key(wf, "newest_recoverable_at", json!("2026-11-30T22:00:00Z"));
                }
            }),
            "missed its RPO",
        ),
        (
            "cleanup left artifacts",
            Box::new(|e| {
                if let Some(cleanup) = e.get_mut("cleanup") {
                    set_key(cleanup, "synthetic_artifacts_remaining", json!(1));
                }
            }),
            "cleanup",
        ),
        (
            "failure without decision",
            Box::new(|e| {
                if let Some(failures) = e.get_mut("failures").and_then(Value::as_array_mut) {
                    failures.push(json!({"summary": "x"}));
                }
            }),
            "corrective_action",
        ),
        (
            "public evidence reference",
            Box::new(|e| set_key(e, "evidence_reference", json!("https://example.test/x"))),
            "restricted evidence",
        ),
        (
            "unknown workflow",
            Box::new(|e| {
                if let Some(workflows) = e.get_mut("workflows").and_then(Value::as_array_mut) {
                    workflows.push(json!({"id": "extra", "kind": "saved_document"}));
                }
            }),
            "do not own",
        ),
    ];
    for (label, mutator, needle) in case_mutators.iter() {
        let found = mutated(mutator.as_ref(), "exercise");
        check(
            found.iter().any(|item| item.contains(*needle)),
            &format!("{}: expected `{}` in {:?}", label, needle, found),
        );
    }
    let objective_cases: Vec<(&str, Box<dyn Fn(&mut Value)>, &str)> = vec![
        (
            "objective missing dependency",
            Box::new(|o| {
                if let Some(deps) = o.get_mut("dependencies").and_then(Value::as_object_mut) {
                    deps.remove("queues");
                }
            }),
            "dependencies.queues",
        ),
        (
            "objective missing escalation",
            Box::new(|o| set_key(o, "escalation", json!(""))),
            "escalation",
        ),
        (
            "objective zero RTO",
            Box::new(|o| {
                if let Some(wf) = o.get_mut("workflows").and_then(Value::as_array_mut).and_then(|a| a.get_mut(0)) {
                    set_key(wf, "rto_seconds", json!(0));
                }
            }),
            "rto_seconds",
        ),
        (
            "objective missing workflow kind",
            Box::new(|o| {
                if let Some(workflows) = o.get_mut("workflows").and_then(Value::as_array_mut) {
                    if workflows.len() > 1 {
                        workflows.remove(1);
                    }
                }
            }),
            "pending_workflow",
        ),
    ];
    for (label, mutator, needle) in objective_cases.iter() {
        let found = mutated(mutator.as_ref(), "objectives");
        check(
            found.iter().any(|item| item.contains(*needle)),
            &format!("{}: expected `{}` in {:?}", label, needle, found),
        );
    }
    for (name, template) in [
        ("objectives template", objectives_template()),
        ("exercise template", exercise_template()),
    ] {
        check(
            template.is_object() && !serde_json::to_string(&template).unwrap_or_default().is_empty(),
            &format!("{} must serialize", name),
        );
    }

    if !failures.is_empty() {
        for failure in failures.iter() {
            eprintln!("self-test FAIL: {}", failure);
        }
        return 1;
    }
    println!(
        "self-test: ok ({} checks; clean exercise passes, {} defects fail)",
        checks,
        case_mutators.len() + objective_cases.len()
    );
    0
}

fn recovery_exercise_run(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let mut self_test = false;
    let mut template: Option<String> = None;
    let mut objectives_path: Option<String> = None;
    let mut exercise_path: Option<String> = None;
    let mut report_path: Option<String> = None;
    let mut json_path: Option<String> = None;
    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--self-test" => self_test = true,
            "--template" => {
                i += 1;
                if i >= args.len() {
                    let _ = writeln!(err, "error: --template needs a value");
                    return 2;
                }
                template = Some(args[i].clone());
            }
            "--objectives" => {
                i += 1;
                if i >= args.len() {
                    let _ = writeln!(err, "error: --objectives needs a value");
                    return 2;
                }
                objectives_path = Some(args[i].clone());
            }
            "--exercise" => {
                i += 1;
                if i >= args.len() {
                    let _ = writeln!(err, "error: --exercise needs a value");
                    return 2;
                }
                exercise_path = Some(args[i].clone());
            }
            "--report" => {
                i += 1;
                if i >= args.len() {
                    let _ = writeln!(err, "error: --report needs a value");
                    return 2;
                }
                report_path = Some(args[i].clone());
            }
            "--json" => {
                i += 1;
                if i >= args.len() {
                    let _ = writeln!(err, "error: --json needs a value");
                    return 2;
                }
                json_path = Some(args[i].clone());
            }
            other => {
                let _ = writeln!(err, "error: unrecognized arguments: {}", other);
                return 2;
            }
        }
        i += 1;
    }
    if self_test {
        return recovery_exercise_self_test();
    }
    if let Some(template) = template {
        if template != "objectives" && template != "exercise" {
            let _ = writeln!(err, "error: argument --template: invalid choice: '{}'", template);
            return 2;
        }
        let value = if template == "objectives" { objectives_template() } else { exercise_template() };
        let _ = writeln!(out, "{}", serde_json::to_string_pretty(&value).unwrap_or_default());
        return 0;
    }
    let objectives_path = match objectives_path {
        Some(p) => p,
        None => {
            let _ = writeln!(err, "error: --objectives is required (or use --self-test / --template)");
            return 2;
        }
    };
    let objectives = match load_json_file(&objectives_path, "objectives") {
        Ok(v) => v,
        Err(e) => {
            let _ = writeln!(err, "error: {}", e);
            return 2;
        }
    };
    let findings = objective_findings(&objectives);
    if !findings.is_empty() {
        for finding in findings.iter() {
            let _ = writeln!(err, "MISMATCH: {}", finding);
        }
        let _ = writeln!(
            out,
            "recovery exercise objectives: FAIL ({} finding(s))",
            findings.len()
        );
        return 1;
    }
    let exercise_path = match exercise_path {
        Some(p) => p,
        None => {
            let _ = writeln!(
                out,
                "recovery exercise objectives: PASS (approved, owned, measurable and dependencies named)"
            );
            return 0;
        }
    };
    let exercise = match load_json_file(&exercise_path, "exercise") {
        Ok(v) => v,
        Err(e) => {
            let _ = writeln!(err, "error: {}", e);
            return 2;
        }
    };
    let result = evaluate(&objectives, &exercise);
    if let Some(path) = json_path {
        if let Err(e) = fs::write(&path, serde_json::to_string_pretty(&result).unwrap_or_default()) {
            let _ = writeln!(err, "error: {}", e);
            return 2;
        }
    }
    if let Some(path) = report_path {
        let report = render_report(&objectives, &exercise, &result);
        let report_path_obj = Path::new(&path);
        if let Some(parent) = report_path_obj.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Err(e) = fs::write(report_path_obj, report) {
            let _ = writeln!(err, "error: {}", e);
            return 2;
        }
        let _ = writeln!(out, "report: {}", path);
    }
    let failures: Vec<String> = get_field(&result, "failures")
        .and_then(Value::as_array)
        .map(|a| a.iter().map(py_display).collect())
        .unwrap_or_default();
    for finding in failures.iter() {
        let _ = writeln!(err, "MISMATCH: {}", finding);
    }
    let verdict = if failures.is_empty() {
        "PASS".to_string()
    } else {
        format!("FAIL ({} finding(s))", failures.len())
    };
    let _ = writeln!(out, "recovery exercise: {}", verdict);
    if failures.is_empty() { 0 } else { 1 }
}

// ---------------------------------------------------------------------------
// Recovery objectives contract + drill (#3586, #4165; ported from Python in #4175).
// ---------------------------------------------------------------------------
#[derive(Clone, Debug)]
struct BackupObservation {
    age_minutes: i64,
    source: String,
    observed_at: Option<String>,
}

#[derive(Clone, Debug)]
struct BackupInputs {
    scalar: Option<i64>,
    ages: Vec<(String, String)>,
    observed: Vec<(String, String)>,
    metadata: Option<Value>,
}

#[derive(Clone, Debug)]
struct FreshnessEvaluation {
    status: String,
    age_minutes: Option<i64>,
    detail: String,
}

fn evaluate_backup_freshness(
    objective: &Objective,
    observation: Option<&BackupObservation>,
) -> FreshnessEvaluation {
    match objective.rpo_policy.as_str() {
        "not_applicable" => FreshnessEvaluation {
            status: "not_applicable".to_string(),
            age_minutes: None,
            detail: format!(
                "backup freshness not_applicable: policy not_applicable (RPO {} min)",
                objective.rpo_minutes
            ),
        },
        "backup" | "zero_loss" => match observation {
            None => FreshnessEvaluation {
                status: "missing".to_string(),
                age_minutes: None,
                detail: format!(
                    "backup freshness missing: no backup observation supplied for {}; RPO {} min ({})",
                    objective.id, objective.rpo_minutes, objective.rpo_policy
                ),
            },
            Some(obs) => {
                let source_note = match obs.observed_at.as_deref() {
                    Some(timestamp) => format!("{} observed_at={}", obs.source, timestamp),
                    None => obs.source.clone(),
                };
                if obs.age_minutes <= objective.rpo_minutes {
                    FreshnessEvaluation {
                        status: "met".to_string(),
                        age_minutes: Some(obs.age_minutes),
                        detail: format!(
                            "backup freshness met: age {} min <= RPO {} min ({}, {})",
                            obs.age_minutes, objective.rpo_minutes, objective.rpo_policy, source_note
                        ),
                    }
                } else {
                    FreshnessEvaluation {
                        status: "breached".to_string(),
                        age_minutes: Some(obs.age_minutes),
                        detail: format!(
                            "backup freshness breached: age {} min > RPO {} min ({}, {})",
                            obs.age_minutes, objective.rpo_minutes, objective.rpo_policy, source_note
                        ),
                    }
                }
            }
        },
        other => FreshnessEvaluation {
            status: "missing".to_string(),
            age_minutes: None,
            detail: format!("backup freshness missing: unknown rpo_policy {:?}", other),
        },
    }
}

fn synthetic_backup_map(entries: &[(&str, i64)]) -> HashMap<String, BackupObservation> {
    let mut map = HashMap::new();
    for (id, age) in entries {
        map.insert(
            (*id).to_string(),
            BackupObservation {
                age_minutes: *age,
                source: "synthetic_age".to_string(),
                observed_at: None,
            },
        );
    }
    map
}

fn parse_age_minutes_text(id: &str, text: &str) -> Result<i64, String> {
    let trimmed = text.trim();
    if trimmed.is_empty() || !trimmed.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!(
            "invalid backup age for objective '{}': expected a non-negative integer number of minutes",
            id
        ));
    }
    trimmed.parse::<i64>().map_err(|_| {
        format!("invalid backup age for objective '{}': out of range", id)
    })
}

fn strict_json_age(id: &str, value: &Value) -> Result<i64, String> {
    match value {
        Value::Number(number) => {
            if let Some(integer) = number.as_i64() {
                if integer < 0 {
                    return Err(format!(
                        "invalid backup age {} for objective '{}': expected a non-negative integer",
                        integer, id
                    ));
                }
                Ok(integer)
            } else if let Some(unsigned) = number.as_u64() {
                if unsigned <= i64::MAX as u64 {
                    Ok(unsigned as i64)
                } else {
                    Err(format!("invalid backup age for objective '{}': out of range", id))
                }
            } else {
                Err(format!(
                    "invalid backup age {} for objective '{}': expected an integer number of minutes",
                    number, id
                ))
            }
        }
        Value::String(text) => parse_age_minutes_text(id, text),
        _ => Err(format!(
            "invalid backup age for objective '{}': expected a non-negative integer",
            id
        )),
    }
}

fn age_from_observed_at(id: &str, text: &str, now: Moment) -> Result<(i64, String), String> {
    let moment = parse_iso_ts(text.trim(), true).map_err(|error| {
        format!(
            "invalid observation timestamp for objective '{}': {}",
            id, error
        )
    })?;
    let diff = now.micros as i128 - moment.micros as i128;
    if diff < 0 {
        return Err(format!(
            "observation timestamp for objective '{}' is in the future",
            id
        ));
    }
    let minutes = (diff + 59_999_999) / 60_000_000;
    if minutes > i64::MAX as i128 {
        return Err(format!(
            "observation timestamp for objective '{}' is out of range",
            id
        ));
    }
    Ok((minutes as i64, format_iso_utc(moment, true)))
}

fn insert_backup_observation(
    evidence: &mut HashMap<String, BackupObservation>,
    objectives: &[Objective],
    id: &str,
    observation: BackupObservation,
) -> Result<(), String> {
    let objective = objectives
        .iter()
        .find(|objective| objective.id.as_str() == id)
        .ok_or_else(|| format!("unknown objective id {:?} in backup evidence", id))?;
    if objective.rpo_policy == "not_applicable" {
        return Err(format!(
            "objective '{}' has rpo_policy not_applicable and does not accept backup freshness evidence",
            id
        ));
    }
    if evidence.contains_key(id) {
        return Err(format!(
            "duplicate or conflicting backup evidence for objective '{}'",
            id
        ));
    }
    evidence.insert(id.to_string(), observation);
    Ok(())
}

fn resolve_backup_evidence(
    objectives: &[Objective],
    selected_ids: &[String],
    inputs: &BackupInputs,
    now: Moment,
) -> Result<HashMap<String, BackupObservation>, String> {
    let mut evidence: HashMap<String, BackupObservation> = HashMap::new();
    for (id, raw_age) in &inputs.ages {
        let age = parse_age_minutes_text(id, raw_age)?;
        insert_backup_observation(
            &mut evidence,
            objectives,
            id,
            BackupObservation {
                age_minutes: age,
                source: "synthetic_age".to_string(),
                observed_at: None,
            },
        )?;
    }
    for (id, raw_timestamp) in &inputs.observed {
        let (age, observed_at) = age_from_observed_at(id, raw_timestamp, now)?;
        insert_backup_observation(
            &mut evidence,
            objectives,
            id,
            BackupObservation {
                age_minutes: age,
                source: "observed_at".to_string(),
                observed_at: Some(observed_at),
            },
        )?;
    }
    if let Some(metadata) = &inputs.metadata {
        let map = metadata.as_object().ok_or_else(|| {
            "backup metadata must be a JSON object keyed by objective id".to_string()
        })?;
        for (id, value) in map {
            let observation = match value {
                Value::Number(_) | Value::String(_) => BackupObservation {
                    age_minutes: strict_json_age(id, value)?,
                    source: "metadata_age".to_string(),
                    observed_at: None,
                },
                Value::Object(fields) => {
                    for key in fields.keys() {
                        if key != "age_minutes" && key != "observed_at" {
                            return Err(format!(
                                "backup metadata for objective '{}' has unknown field {:?}",
                                id, key
                            ));
                        }
                    }
                    let has_age = fields.contains_key("age_minutes");
                    let has_observed = fields.contains_key("observed_at");
                    if has_age && has_observed {
                        return Err(format!(
                            "backup metadata for objective '{}' has both age_minutes and observed_at",
                            id
                        ));
                    }
                    if !has_age && !has_observed {
                        return Err(format!(
                            "backup metadata for objective '{}' needs age_minutes or observed_at",
                            id
                        ));
                    }
                    if let Some(age_value) = fields.get("age_minutes") {
                        BackupObservation {
                            age_minutes: strict_json_age(id, age_value)?,
                            source: "metadata_age".to_string(),
                            observed_at: None,
                        }
                    } else {
                        let timestamp_value = match fields.get("observed_at") {
                            Some(value) => value,
                            None => {
                                return Err(format!(
                                    "backup metadata for objective '{}' needs observed_at",
                                    id
                                ));
                            }
                        };
                        let timestamp = timestamp_value.as_str().ok_or_else(|| {
                            format!(
                                "observed_at for objective '{}' must be an ISO-8601 string with timezone",
                                id
                            )
                        })?;
                        let (age, observed_at) = age_from_observed_at(id, timestamp, now)?;
                        BackupObservation {
                            age_minutes: age,
                            source: "metadata_observed_at".to_string(),
                            observed_at: Some(observed_at),
                        }
                    }
                }
                _ => {
                    return Err(format!(
                        "backup metadata for objective '{}' must be a non-negative integer or object",
                        id
                    ));
                }
            };
            insert_backup_observation(&mut evidence, objectives, id, observation)?;
        }
    }
    if let Some(scalar) = inputs.scalar {
        if scalar < 0 {
            return Err(format!(
                "invalid backup age {} for objective --last-backup-minutes-ago: expected a non-negative integer",
                scalar
            ));
        }
        let applicable: Vec<&str> = selected_ids
            .iter()
            .filter_map(|id| {
                let objective = objectives
                    .iter()
                    .find(|objective| objective.id.as_str() == id.as_str())?;
                if objective.rpo_policy == "not_applicable" {
                    None
                } else {
                    Some(objective.id.as_str())
                }
            })
            .collect();
        if applicable.is_empty() {
            return Err(
                "scalar --last-backup-minutes-ago requires an objective with an applicable backup freshness requirement"
                    .to_string(),
            );
        }
        if applicable.len() > 1 {
            return Err(format!(
                "scalar --last-backup-minutes-ago is ambiguous for multiple objectives ({}); pass per-objective backup evidence",
                applicable.join(", ")
            ));
        }
        let id = applicable[0];
        if evidence.contains_key(id) {
            return Err(format!(
                "duplicate or conflicting backup evidence for objective '{}'",
                id
            ));
        }
        insert_backup_observation(
            &mut evidence,
            objectives,
            id,
            BackupObservation {
                age_minutes: scalar,
                source: "scalar".to_string(),
                observed_at: None,
            },
        )?;
    }
    Ok(evidence)
}

#[derive(Clone, Debug)]
struct ObjectiveResult {
    objective: String,
    tier: i64,
    initial: String,
    final_state: String,
    recovered: bool,
    elapsed_ms: i64,
    rto_ms: i64,
    rpo_minutes: i64,
    rpo_policy: String,
    health_status: String,
    health_ok: bool,
    recovery_time_status: String,
    recovery_time_ok: bool,
    backup_freshness_status: String,
    backup_age_minutes: Option<i64>,
    backup_source: Option<String>,
    backup_observed_at: Option<String>,
    completeness_status: String,
    rpo_ok: Option<bool>,
    passes: bool,
    evidence: Vec<String>,
}

impl ObjectiveResult {
    fn to_json(&self) -> Value {
        json!({
            "objective": self.objective.clone(),
            "tier": self.tier,
            "initial": self.initial.clone(),
            "final": self.final_state.clone(),
            "recovered": self.recovered,
            "elapsed_ms": self.elapsed_ms,
            "rto_ms": self.rto_ms,
            "rpo_minutes": self.rpo_minutes,
            "rpo_policy": self.rpo_policy.clone(),
            "health_status": self.health_status.clone(),
            "health_ok": self.health_ok,
            "recovery_time_status": self.recovery_time_status.clone(),
            "recovery_time_ok": self.recovery_time_ok,
            "backup_freshness_status": self.backup_freshness_status.clone(),
            "backup_freshness": {
                "status": self.backup_freshness_status.clone(),
                "policy": self.rpo_policy.clone(),
                "age_minutes": self.backup_age_minutes,
                "rpo_minutes": self.rpo_minutes,
                "source": self.backup_source.clone(),
                "observed_at": self.backup_observed_at.clone(),
            },
            "completeness_status": self.completeness_status.clone(),
            "rpo_ok": self.rpo_ok,
            "passes": self.passes,
            "evidence": self.evidence.clone(),
        })
    }
}

fn run_drill<P, C, T, R>(
    objectives: &[Objective],
    mut probe: P,
    mut clock: C,
    mut tick: T,
    mut recover: R,
    backup_evidence: &HashMap<String, BackupObservation>,
    max_wait_ms: Option<i64>,
) -> Vec<ObjectiveResult>
where
    P: FnMut(&Objective) -> Observation,
    C: FnMut() -> i64,
    T: FnMut(),
    R: FnMut(&Objective),
{
    let mut results = Vec::new();
    for objective in objectives {
        let mut deadline = objective.rto_ms();
        if let Some(max_wait) = max_wait_ms {
            if max_wait < deadline {
                deadline = max_wait;
            }
        }
        let started = clock();
        let first = probe(objective);
        let mut verdict = classify(objective, &first);
        let mut evidence = vec![render_snapshot(objective, &first), verdict.detail.clone()];
        let initial_state = verdict.state.clone();
        let mut final_state = verdict.state.clone();
        let mut recovered = final_state == HEALTHY;

        if !recovered {
            recover(objective);
            while clock() - started < deadline {
                let observation = probe(objective);
                verdict = classify(objective, &observation);
                evidence.push(format!("{} → {}", render_snapshot(objective, &observation), verdict.state));
                final_state = verdict.state.clone();
                if final_state == HEALTHY {
                    recovered = true;
                    break;
                }
                tick();
            }
            if !recovered {
                evidence.push(format!(
                    "no healthy read within {} min (objective RTO {} min)",
                    deadline / 60_000,
                    objective.rto_minutes
                ));
            }
        }
        let elapsed = clock() - started;
        let backup_observation = backup_evidence.get(&objective.id);
        let freshness = evaluate_backup_freshness(objective, backup_observation);
        evidence.push(freshness.detail.clone());
        let health_ok = recovered;
        let recovery_time_ok = recovered && elapsed <= objective.rto_ms();
        let freshness_ok = freshness.status == "met" || freshness.status == "not_applicable";
        let rpo_ok = match freshness.status.as_str() {
            "met" => Some(true),
            "breached" => Some(false),
            _ => None,
        };
        let completeness_status = if freshness.status == "missing" {
            "incomplete".to_string()
        } else {
            "complete".to_string()
        };
        let passes = health_ok && recovery_time_ok && freshness_ok;
        let (backup_source, backup_observed_at) = match backup_observation {
            Some(observation) if freshness.status != "not_applicable" => {
                (Some(observation.source.clone()), observation.observed_at.clone())
            }
            _ => (None, None),
        };
        results.push(ObjectiveResult {
            objective: objective.id.clone(),
            tier: objective.tier,
            initial: initial_state,
            final_state: final_state.clone(),
            recovered,
            elapsed_ms: elapsed,
            rto_ms: objective.rto_ms(),
            rpo_minutes: objective.rpo_minutes,
            rpo_policy: objective.rpo_policy.clone(),
            health_status: final_state,
            health_ok,
            recovery_time_status: if recovery_time_ok {
                "met".to_string()
            } else {
                "breached".to_string()
            },
            recovery_time_ok,
            backup_freshness_status: freshness.status,
            backup_age_minutes: freshness.age_minutes,
            backup_source,
            backup_observed_at,
            completeness_status,
            rpo_ok,
            passes,
            evidence,
        });
    }
    results
}

#[derive(Clone, Debug)]
struct ReportSummary {
    contract_only: bool,
    assessment: String,
    health_ok: Option<bool>,
    complete: bool,
    all_objectives_passed: bool,
    requested_ids: Vec<String>,
    evaluated_ids: Vec<String>,
    skipped_ids: Vec<String>,
    skipped_reasons: BTreeMap<String, String>,
    incomplete_ids: Vec<String>,
    incomplete_reasons: BTreeMap<String, String>,
    failed_ids: Vec<String>,
    failed_reasons: BTreeMap<String, String>,
}

fn build_report_summary(
    requested_ids: &[String],
    results: &[ObjectiveResult],
    skipped: &BTreeMap<String, String>,
    problems: &[String],
    contract_only: bool,
) -> ReportSummary {
    let evaluated_ids: Vec<String> = results.iter().map(|r| r.objective.clone()).collect();
    if contract_only {
        return ReportSummary {
            contract_only: true,
            assessment: if problems.is_empty() {
                "contract_ok".to_string()
            } else {
                "failed".to_string()
            },
            health_ok: None,
            complete: false,
            all_objectives_passed: false,
            requested_ids: requested_ids.to_vec(),
            evaluated_ids: Vec::new(),
            skipped_ids: Vec::new(),
            skipped_reasons: BTreeMap::new(),
            incomplete_ids: Vec::new(),
            incomplete_reasons: BTreeMap::new(),
            failed_ids: Vec::new(),
            failed_reasons: BTreeMap::new(),
        };
    }
    let mut skipped_ids: Vec<String> = Vec::new();
    let mut skipped_reasons: BTreeMap<String, String> = BTreeMap::new();
    let mut incomplete_ids: Vec<String> = Vec::new();
    let mut incomplete_reasons: BTreeMap<String, String> = BTreeMap::new();
    let mut failed_ids: Vec<String> = Vec::new();
    let mut failed_reasons: BTreeMap<String, String> = BTreeMap::new();
    for id in requested_ids {
        if let Some(reason) = skipped.get(id) {
            skipped_ids.push(id.clone());
            skipped_reasons.insert(id.clone(), reason.clone());
        }
        if let Some(result) = results
            .iter()
            .find(|result| result.objective.as_str() == id.as_str())
        {
            let mut failure_reasons: Vec<String> = Vec::new();
            if !result.health_ok {
                failure_reasons.push(format!("health is {}", result.health_status));
            }
            if !result.recovery_time_ok {
                failure_reasons.push(format!(
                    "recovery time breached: {}ms > RTO {}ms",
                    result.elapsed_ms, result.rto_ms
                ));
            }
            if result.backup_freshness_status == "breached" {
                let age = match result.backup_age_minutes {
                    Some(minutes) => format!("{} min", minutes),
                    None => "unknown".to_string(),
                };
                failure_reasons.push(format!(
                    "backup freshness breached: age {} > RPO {} min",
                    age, result.rpo_minutes
                ));
            }
            if !failure_reasons.is_empty() {
                failed_ids.push(id.clone());
                failed_reasons.insert(id.clone(), failure_reasons.join("; "));
            }
            let mut incomplete_reason: Option<String> = None;
            if result.backup_freshness_status == "missing" {
                incomplete_reason = Some(format!(
                    "backup freshness missing: no observation supplied; RPO {} min",
                    result.rpo_minutes
                ));
            }
            if let Some(reason) = skipped.get(id) {
                let skipped_text = format!("skipped: {}", reason);
                incomplete_reason = Some(match incomplete_reason {
                    Some(previous) => format!("{}; {}", previous, skipped_text),
                    None => skipped_text,
                });
            }
            if let Some(reason) = incomplete_reason {
                incomplete_ids.push(id.clone());
                incomplete_reasons.insert(id.clone(), reason);
            }
        } else if let Some(reason) = skipped.get(id) {
            incomplete_ids.push(id.clone());
            incomplete_reasons.insert(id.clone(), format!("skipped: {}", reason));
        } else {
            incomplete_ids.push(id.clone());
            incomplete_reasons.insert(id.clone(), "not evaluated".to_string());
        }
    }
    let health_ok = if results.is_empty() {
        None
    } else {
        Some(results.iter().all(|result| result.health_ok))
    };
    let complete = problems.is_empty()
        && skipped.is_empty()
        && incomplete_ids.is_empty()
        && results.len() == requested_ids.len()
        && results
            .iter()
            .all(|result| result.completeness_status == "complete");
    let assessment = if !problems.is_empty() || !failed_ids.is_empty() {
        "failed".to_string()
    } else if !complete {
        "incomplete".to_string()
    } else {
        "ok".to_string()
    };
    let all_objectives_passed = assessment == "ok" && !requested_ids.is_empty();
    ReportSummary {
        contract_only: false,
        assessment,
        health_ok,
        complete,
        all_objectives_passed,
        requested_ids: requested_ids.to_vec(),
        evaluated_ids,
        skipped_ids,
        skipped_reasons,
        incomplete_ids,
        incomplete_reasons,
        failed_ids,
        failed_reasons,
    }
}

fn report_to_json(
    summary: &ReportSummary,
    results: &[ObjectiveResult],
    problems: &[String],
) -> Value {
    let result_values: Vec<Value> = results.iter().map(ObjectiveResult::to_json).collect();
    json!({
        "problems": problems.to_vec(),
        "contract_only": summary.contract_only,
        "contract_ok": problems.is_empty(),
        "assessment": summary.assessment.clone(),
        "health_ok": summary.health_ok,
        "health_check": {
            "status": match summary.health_ok {
                Some(true) => "pass",
                Some(false) => "fail",
                None => "not_evaluated",
            },
            "ok": summary.health_ok,
            "evaluated": summary.evaluated_ids.len(),
            "ids": summary.evaluated_ids.clone(),
        },
        "complete": summary.complete,
        "all_objectives_passed": summary.all_objectives_passed,
        "requested": {
            "count": summary.requested_ids.len(),
            "ids": summary.requested_ids.clone(),
        },
        "evaluated": {
            "count": summary.evaluated_ids.len(),
            "ids": summary.evaluated_ids.clone(),
        },
        "skipped": {
            "count": summary.skipped_ids.len(),
            "ids": summary.skipped_ids.clone(),
            "reasons": summary.skipped_reasons.clone(),
        },
        "incomplete": {
            "count": summary.incomplete_ids.len(),
            "ids": summary.incomplete_ids.clone(),
            "reasons": summary.incomplete_reasons.clone(),
        },
        "failed": {
            "count": summary.failed_ids.len(),
            "ids": summary.failed_ids.clone(),
            "reasons": summary.failed_reasons.clone(),
        },
        "results": result_values,
    })
}

fn objectives_exit_code(problems: &[String], summary: &ReportSummary) -> i32 {
    if !problems.is_empty() {
        1
    } else if summary.contract_only {
        0
    } else if summary.assessment == "ok" {
        0
    } else {
        1
    }
}

fn ids_display(ids: &[String]) -> String {
    format!("[{}]", ids.join(", "))
}

fn render_text_results(
    results: &[ObjectiveResult],
    problems: &[String],
    summary: &ReportSummary,
) -> String {
    let mut lines: Vec<String> = Vec::new();
    if !problems.is_empty() {
        lines.push(format!("recovery objectives: {} contract problem(s)", problems.len()));
        for problem in problems {
            lines.push(format!("  DRIFT {}", problem));
        }
    } else if summary.contract_only && results.is_empty() {
        lines.push("recovery objectives: contract ok".to_string());
    }
    for result in results {
        let status = if result.passes {
            "PASS"
        } else if result.backup_freshness_status == "missing"
            && result.health_ok
            && result.recovery_time_ok
        {
            "INCOMPLETE"
        } else {
            "FAIL"
        };
        let age_text = match (result.backup_age_minutes, result.backup_freshness_status.as_str()) {
            (Some(minutes), _) => format!("{} min", minutes),
            (None, "not_applicable") => "not_applicable".to_string(),
            _ => "missing".to_string(),
        };
        let source_text = match &result.backup_source {
            Some(source) => format!(" source={}", source),
            None => String::new(),
        };
        lines.push(format!(
            "  {} {} tier={} {}→{} {}ms (RTO {}ms, RPO {} min) health={} recovery_time={} backup_freshness={} age={}{} completeness={}",
            status,
            result.objective,
            result.tier,
            result.initial,
            result.final_state,
            result.elapsed_ms,
            result.rto_ms,
            result.rpo_minutes,
            result.health_status,
            result.recovery_time_status,
            result.backup_freshness_status,
            age_text,
            source_text,
            result.completeness_status
        ));
        if !result.passes {
            let start = result.evidence.len().saturating_sub(4);
            for item in &result.evidence[start..] {
                lines.push(format!("    {}", item));
            }
        }
    }
    lines.push(format!(
        "  REQUESTED: {} {}",
        summary.requested_ids.len(),
        ids_display(&summary.requested_ids)
    ));
    lines.push(format!(
        "  EVALUATED: {} {}",
        summary.evaluated_ids.len(),
        ids_display(&summary.evaluated_ids)
    ));
    lines.push(format!(
        "  SKIPPED: {} {}",
        summary.skipped_ids.len(),
        ids_display(&summary.skipped_ids)
    ));
    for id in &summary.skipped_ids {
        if let Some(reason) = summary.skipped_reasons.get(id) {
            lines.push(format!("    {}: {}", id, reason));
        }
    }
    lines.push(format!(
        "  INCOMPLETE: {} {}",
        summary.incomplete_ids.len(),
        ids_display(&summary.incomplete_ids)
    ));
    for id in &summary.incomplete_ids {
        if let Some(reason) = summary.incomplete_reasons.get(id) {
            lines.push(format!("    {}: {}", id, reason));
        }
    }
    let health_label = match summary.health_ok {
        Some(true) => "PASS".to_string(),
        Some(false) => "FAIL".to_string(),
        None => "not evaluated".to_string(),
    };
    if !summary.contract_only {
        lines.push(format!(
            "  HEALTH CHECK: {} ({}/{} evaluated)",
            health_label,
            summary.evaluated_ids.len(),
            summary.requested_ids.len()
        ));
    }
    let passed = results.iter().filter(|result| result.passes).count();
    if summary.contract_only {
        if problems.is_empty() {
            lines.push(format!(
                "RESULT: contract ok (requested {}, evaluated 0, skipped 0, incomplete 0)",
                summary.requested_ids.len()
            ));
        } else {
            lines.push(format!(
                "RESULT: FAILED ({} contract problem(s))",
                problems.len()
            ));
        }
    } else if summary.assessment == "ok" {
        lines.push(format!(
            "RESULT: ok ({}/{} objectives passed; complete)",
            passed,
            summary.requested_ids.len()
        ));
    } else if summary.assessment == "incomplete" {
        lines.push(format!(
            "RESULT: INCOMPLETE ({}/{} objectives passed; {} incomplete; {} skipped; health check {})",
            passed,
            summary.requested_ids.len(),
            summary.incomplete_ids.len(),
            summary.skipped_ids.len(),
            health_label
        ));
    } else {
        lines.push(format!(
            "RESULT: FAILED ({}/{} objectives passed; {} failed; {} incomplete; {} skipped; health check {})",
            passed,
            summary.requested_ids.len(),
            summary.failed_ids.len(),
            summary.incomplete_ids.len(),
            summary.skipped_ids.len(),
            health_label
        ));
    }
    lines.join("\n")
}

fn clean_fixture_tree(root: &Path) -> Result<(), String> {
    fs::create_dir_all(root.join("botserver/src/main_module/routes")).map_err(|e| e.to_string())?;
    fs::create_dir_all(root.join("botserver/src/main_module")).map_err(|e| e.to_string())?;
    fs::create_dir_all(root.join("botserver/crates/botcore/src/urls")).map_err(|e| e.to_string())?;
    fs::create_dir_all(root.join("botserver/crates/botsettings/src")).map_err(|e| e.to_string())?;
    fs::write(
        root.join("botserver/src/main_module/routes/api_setup.rs"),
        ".route(\"/health\", get(x))\n.route(\"/api/ready\", get(x))\n.route(\"/ready\", get(x))\n.route(ApiUrls::HEALTH, get(x))\n",
    )
    .map_err(|e| e.to_string())?;
    fs::write(
        root.join("botserver/crates/botcore/src/urls/users.rs"),
        "const HEALTH: &str = \"/api/health\";",
    )
    .map_err(|e| e.to_string())?;
    fs::write(
        root.join("botserver/src/main_module/health.rs"),
        "\"status\": status,",
    )
    .map_err(|e| e.to_string())?;
    fs::write(
        root.join("botserver/src/main_module/readiness.rs"),
        "\"status\": verdict.status,\n\"dependencies\": {\n    \"postgres\": postgres,\n    \"cache\": cache,\n    \"drive\": drive,\n    \"llm\": llm,\n    \"vault\": vault\n}",
    )
    .map_err(|e| e.to_string())?;
    fs::write(
        root.join("botserver/crates/botsettings/src/ops.rs"),
        ".route(\"/api/ops/status\", get(x))\n.route(\"/api/ops/services/health\", get(x))\n(\"api\", db, \"HTTP API\"), (\"database\", db, \"PostgreSQL\"), (\"cache\", c, \"Valkey\"), (\"drive\", d, \"OtterIO\")",
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

fn recovery_objectives_self_test(objectives_path: &Path) -> i32 {
    let mut checks: i64 = 0;
    let mut failures: Vec<String> = Vec::new();
    let mut check = |condition: bool, label: &str| {
        checks += 1;
        if !condition {
            failures.push(label.to_string());
        }
    };
    let objectives = match load_objectives(objectives_path) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("self-test: cannot load {}: {}", objectives_path.display(), e);
            return 1;
        }
    };
    let root = repo_root();
    let problems = validate_contract(&objectives, &root);
    check(
        problems.is_empty(),
        &format!("committed objectives pass the source contract: {:?}", problems),
    );
    check(objectives.len() >= 6, "objectives cover every dependency and the request path");

    let temp_root = env::temp_dir().join(format!(
        "recovery-selftest-{}-{}",
        std::process::id(),
        SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0)
    ));
    if clean_fixture_tree(&temp_root).is_ok() {
        let first_runbook = objectives.first().map(|o| o.runbook.clone()).unwrap_or_default();
        let runbook_path = temp_root.join(&first_runbook);
        if let Some(parent) = runbook_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(&runbook_path, "## Diagnosis\n\n## Mitigation\n\n## Verification\n");
        let fixture_objective = Objective {
            id: "fixture".to_string(),
            service: "botserver".to_string(),
            endpoint: "/api/health".to_string(),
            probe: "status".to_string(),
            healthy: vec!["ok".to_string()],
            degraded: Vec::new(),
            rto_minutes: 5,
            rpo_minutes: 0,
            rpo_policy: "not_applicable".to_string(),
            runbook: first_runbook.clone(),
            rehearsal: String::new(),
            tier: 2,
        };
        let fixture_problems = validate_contract(&[fixture_objective.clone()], &temp_root);
        check(
            fixture_problems.is_empty(),
            &format!("a clean fixture tree passes the contract: {:?}", fixture_problems),
        );
        let _ = fs::remove_file(&runbook_path);
        check(
            !validate_contract(&[fixture_objective.clone()], &temp_root).is_empty(),
            "a missing runbook is drift",
        );
        let _ = fs::write(&runbook_path, "## Diagnosis\n\n## Mitigation\n\n## Verification\n");
        let dependency = Objective {
            id: "fixture-db".to_string(),
            service: "postgres".to_string(),
            endpoint: "/api/ready".to_string(),
            probe: "dependencies.postgres.status".to_string(),
            healthy: vec!["ok".to_string()],
            degraded: Vec::new(),
            rto_minutes: 5,
            rpo_minutes: 5,
            rpo_policy: "backup".to_string(),
            runbook: first_runbook.clone(),
            rehearsal: String::new(),
            tier: 2,
        };
        let _ = fs::write(
            temp_root.join(READINESS),
            "\"status\": verdict.status,\n\"dependencies\": {",
        );
        check(
            !validate_contract(&[dependency], &temp_root).is_empty(),
            "a probe absent from the payload is drift",
        );
        let _ = fs::remove_dir_all(&temp_root);
    }

    if let Ok(fixture) = HealthFixture::new() {
        let mut by_id: HashMap<String, Objective> = HashMap::new();
        for objective in &objectives {
            by_id.insert(objective.id.clone(), objective.clone());
        }
        let vault = match by_id.get("vault") {
            Some(v) => v.clone(),
            None => Objective {
                id: "vault".to_string(),
                service: "vault".to_string(),
                endpoint: "/api/ready".to_string(),
                probe: "dependencies.vault.status".to_string(),
                healthy: vec!["ok".to_string()],
                degraded: vec!["not_configured".to_string()],
                rto_minutes: 10,
                rpo_minutes: 0,
                rpo_policy: "not_applicable".to_string(),
                runbook: String::new(),
                rehearsal: String::new(),
                tier: 1,
            },
        };

        let clock = FakeClock::new();
        fixture.fail_vault("sealed");
        let results = run_drill(
            &[vault.clone()],
            |objective| http_get(&fixture.base_url(), &objective.endpoint, None, 2.0),
            || clock.now(),
            || clock.advance(15_000),
            |_objective| fixture.healthy(),
            &HashMap::new(),
            Some(vault.rto_ms()),
        );
        check(
            results.first().map_or(false, |r| r.passes),
            "a recovery inside the RTO passes the objective",
        );
        check(
            results.first().map_or(false, |r| r.initial == FAILED),
            "the sealed Vault is detected as a failure",
        );

        let clock2 = FakeClock::new();
        fixture.fail_vault("sealed");
        let restore_at = vault.rto_ms() + 15_000;
        let late = run_drill(
            &[vault.clone()],
            |objective| {
                if clock2.now() >= restore_at {
                    fixture.healthy();
                }
                http_get(&fixture.base_url(), &objective.endpoint, None, 2.0)
            },
            || clock2.now(),
            || clock2.advance(15_000),
            |_objective| {},
            &HashMap::new(),
            None,
        );
        check(
            late.first().map_or(false, |r| !r.passes),
            "a recovery after the RTO fails the objective",
        );
        check(
            late.first().map_or(false, |r| r.final_state == FAILED),
            "the late drill still records the failed state",
        );

        fixture.degrade_cache();
        if let Some(cache) = by_id.get("cache") {
            let cache_state = classify(cache, &http_get(&fixture.base_url(), &cache.endpoint, None, 2.0));
            check(
                cache_state.state == FAILED,
                "a failing optional dependency fails its objective",
            );
        }
        if let Some(readiness) = by_id.get("readiness") {
            let readiness_verdict = classify(readiness, &http_get(&fixture.base_url(), &readiness.endpoint, None, 2.0));
            check(
                readiness_verdict.state == "degraded",
                "readiness answers degraded for an optional fault",
            );
        }

        fixture.healthy();
        if let Some(database) = by_id.get("database") {
            let missing_clock = FakeClock::new();
            let missing = run_drill(
                &[database.clone()],
                |objective| http_get(&fixture.base_url(), &objective.endpoint, None, 2.0),
                || missing_clock.now(),
                || {},
                |_objective| {},
                &HashMap::new(),
                None,
            );
            check(
                missing.first().map_or(false, |r| {
                    !r.passes
                        && r.health_ok
                        && r.backup_freshness_status == "missing"
                        && r.completeness_status == "incomplete"
                }),
                "missing backup evidence is incomplete and never passes",
            );
            let stale_clock = FakeClock::new();
            let stale = run_drill(
                &[database.clone()],
                |objective| http_get(&fixture.base_url(), &objective.endpoint, None, 2.0),
                || stale_clock.now(),
                || {},
                |_objective| {},
                &synthetic_backup_map(&[("database", 6)]),
                None,
            );
            check(
                stale.first().map_or(false, |r| {
                    !r.passes && r.backup_freshness_status == "breached"
                }),
                "a backup older than the RPO breaching the boundary fails the database objective",
            );
            let fresh_clock = FakeClock::new();
            let fresh = run_drill(
                &[database.clone()],
                |objective| http_get(&fixture.base_url(), &objective.endpoint, None, 2.0),
                || fresh_clock.now(),
                || {},
                |_objective| {},
                &synthetic_backup_map(&[("database", 5)]),
                None,
            );
            check(
                fresh.first().map_or(false, |r| {
                    r.passes && r.backup_freshness_status == "met"
                }),
                "a backup at the RPO boundary passes the database objective",
            );
        }
        if let (Some(database), Some(drive)) = (by_id.get("database"), by_id.get("drive")) {
            let boundary_clock = FakeClock::new();
            let boundary = run_drill(
                &[database.clone(), drive.clone()],
                |objective| http_get(&fixture.base_url(), &objective.endpoint, None, 2.0),
                || boundary_clock.now(),
                || {},
                |_objective| {},
                &synthetic_backup_map(&[("database", 5), ("drive", 15)]),
                None,
            );
            check(
                boundary.iter().all(|r| r.passes && r.backup_freshness_status == "met"),
                "per-objective backup ages pass each store at its own boundary",
            );
            let partial_clock = FakeClock::new();
            let partial = run_drill(
                &[database.clone(), drive.clone()],
                |objective| http_get(&fixture.base_url(), &objective.endpoint, None, 2.0),
                || partial_clock.now(),
                || {},
                |_objective| {},
                &synthetic_backup_map(&[("drive", 1)]),
                None,
            );
            check(
                partial.iter().any(|r| {
                    r.objective == "database"
                        && r.backup_freshness_status == "missing"
                        && !r.passes
                }) && partial.iter().any(|r| {
                    r.objective == "drive"
                        && r.backup_freshness_status == "met"
                        && r.passes
                }),
                "one store's age is never borrowed for the other store",
            );
        }

        fixture.set_html(
            "/api/ops/services/health",
            "<div class=\"service-row\" data-service=\"database\"><span class=\"service-dot unhealthy\"></span><span class=\"service-status unhealthy\">Unreachable</span></div>",
            200,
        );
        if let Some(ops) = by_id.get("ops_services") {
            let verdict = classify(ops, &http_get(&fixture.base_url(), "/api/ops/services/health", None, 2.0));
            check(verdict.state == FAILED, "an unhealthy ops-dashboard row fails the objective");
        }
        fixture.healthy();
        if let Some(ops) = by_id.get("ops_services") {
            let verdict = classify(ops, &http_get(&fixture.base_url(), "/api/ops/services/health", None, 2.0));
            check(verdict.state == HEALTHY, "all-healthy ops rows pass the objective");
        }
    }

    if !failures.is_empty() {
        for failure in failures.iter() {
            eprintln!("self-test FAILED: {}", failure);
        }
    }
    println!("self-test: {}/{} checks passed", checks - failures.len() as i64, checks);
    if failures.is_empty() { 0 } else { 1 }
}

fn parse_key_value_arg(flag: &str, raw: &str) -> Result<(String, String), String> {
    match raw.split_once('=') {
        Some((id, value)) => {
            let id = id.trim();
            let value = value.trim();
            if id.is_empty() {
                return Err(format!("{} expects ID=VALUE", flag));
            }
            if value.is_empty() {
                return Err(format!("{} expects a value for objective '{}'", flag, id));
            }
            Ok((id.to_string(), value.to_string()))
        }
        None => Err(format!("{} expects ID=VALUE", flag)),
    }
}

fn recovery_objectives_run(args: &[String]) -> i32 {
    let mut objectives_path = default_objectives_path().display().to_string();
    let mut live = false;
    let mut base_url = env::var("GB_HEALTH_URL").unwrap_or_else(|_| "http://localhost:8080".to_string());
    let mut token = env::var("GB_TOKEN").unwrap_or_default();
    let mut wait_seconds: i64 = 0;
    let mut last_backup: Option<i64> = None;
    let mut backup_ages: Vec<(String, String)> = Vec::new();
    let mut backup_observed: Vec<(String, String)> = Vec::new();
    let mut backup_metadata_path: Option<String> = None;
    let mut objective_filters: Vec<String> = Vec::new();
    let mut as_json = false;
    let mut self_test = false;
    let value_for = |args: &[String], idx: &mut usize, name: &str| -> Option<String> {
        *idx += 1;
        match args.get(*idx) {
            Some(v) => Some(v.clone()),
            None => {
                eprintln!("error: argument {} expected one argument", name);
                None
            }
        }
    };
    let mut i = 0usize;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--objectives" => match value_for(args, &mut i, "--objectives") {
                Some(v) => objectives_path = v,
                None => return 2,
            },
            "--live" => live = true,
            "--base-url" => match value_for(args, &mut i, "--base-url") {
                Some(v) => base_url = v,
                None => return 2,
            },
            "--token" => match value_for(args, &mut i, "--token") {
                Some(v) => token = v,
                None => return 2,
            },
            "--wait-seconds" => match value_for(args, &mut i, "--wait-seconds") {
                Some(v) => match v.parse::<i64>() {
                    Ok(n) => wait_seconds = n,
                    Err(_) => {
                        eprintln!("error: argument --wait-seconds: invalid int value: '{}'", v);
                        return 2;
                    }
                },
                None => return 2,
            },
            "--last-backup-minutes-ago" => match value_for(args, &mut i, "--last-backup-minutes-ago") {
                Some(v) => match parse_age_minutes_text("scalar", &v) {
                    Ok(n) => {
                        if last_backup.is_some() {
                            eprintln!("error: duplicate --last-backup-minutes-ago input");
                            return 2;
                        }
                        last_backup = Some(n);
                    }
                    Err(_) => {
                        eprintln!(
                            "error: argument --last-backup-minutes-ago: expected a non-negative integer value"
                        );
                        return 2;
                    }
                },
                None => return 2,
            },
            "--backup-age" => match value_for(args, &mut i, "--backup-age") {
                Some(v) => match parse_key_value_arg("--backup-age", &v) {
                    Ok(pair) => backup_ages.push(pair),
                    Err(error) => {
                        eprintln!("error: {}", error);
                        return 2;
                    }
                },
                None => return 2,
            },
            "--backup-observed-at" => match value_for(args, &mut i, "--backup-observed-at") {
                Some(v) => match parse_key_value_arg("--backup-observed-at", &v) {
                    Ok(pair) => backup_observed.push(pair),
                    Err(error) => {
                        eprintln!("error: {}", error);
                        return 2;
                    }
                },
                None => return 2,
            },
            "--backup-metadata" => match value_for(args, &mut i, "--backup-metadata") {
                Some(v) => {
                    if backup_metadata_path.is_some() {
                        eprintln!("error: duplicate --backup-metadata input");
                        return 2;
                    }
                    backup_metadata_path = Some(v);
                }
                None => return 2,
            },
            "--objective" => match value_for(args, &mut i, "--objective") {
                Some(v) => objective_filters.push(v),
                None => return 2,
            },
            "--json" => as_json = true,
            "--self-test" => self_test = true,
            other => {
                eprintln!("error: unrecognized arguments: {}", other);
                return 2;
            }
        }
        i += 1;
    }

    if self_test {
        return recovery_objectives_self_test(Path::new(&objectives_path));
    }
    let objectives = match load_objectives(Path::new(&objectives_path)) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("recovery_objectives: {}", e);
            return 2;
        }
    };
    let problems = validate_contract(&objectives, &repo_root());
    let unknown_filters: Vec<String> = objective_filters
        .iter()
        .filter(|filter| !objectives.iter().any(|objective| &objective.id == *filter))
        .cloned()
        .collect();
    if !unknown_filters.is_empty() {
        let formatted: Vec<String> = unknown_filters.iter().map(|f| py_repr_string(f)).collect();
        eprintln!("recovery_objectives: unknown objective named [{}]", formatted.join(", "));
        return 2;
    }
    let requested: Vec<Objective> = objectives
        .iter()
        .filter(|o| objective_filters.is_empty() || objective_filters.contains(&o.id))
        .cloned()
        .collect();
    if !objective_filters.is_empty() && requested.is_empty() {
        let formatted: Vec<String> = objective_filters.iter().map(|f| py_repr_string(f)).collect();
        eprintln!("recovery_objectives: no objective named [{}]", formatted.join(", "));
        return 2;
    }
    let requested_ids: Vec<String> = requested.iter().map(|objective| objective.id.clone()).collect();
    let metadata = match &backup_metadata_path {
        Some(path) => match fs::read_to_string(path) {
            Ok(text) => match serde_json::from_str::<Value>(&text) {
                Ok(value) => Some(value),
                Err(error) => {
                    eprintln!("recovery_objectives: invalid backup metadata JSON: {}", error);
                    return 2;
                }
            },
            Err(error) => {
                eprintln!("recovery_objectives: cannot read backup metadata file: {}", error);
                return 2;
            }
        },
        None => None,
    };
    let backup_inputs = BackupInputs {
        scalar: last_backup,
        ages: backup_ages,
        observed: backup_observed,
        metadata,
    };
    let backup_evidence = match resolve_backup_evidence(
        &objectives,
        &requested_ids,
        &backup_inputs,
        now_utc(),
    ) {
        Ok(evidence) => evidence,
        Err(error) => {
            eprintln!("recovery_objectives: {}", error);
            return 2;
        }
    };
    let mut results: Vec<ObjectiveResult> = Vec::new();
    let mut skipped: BTreeMap<String, String> = BTreeMap::new();
    if live {
        if wait_seconds < 0 {
            eprintln!("recovery_objectives: --wait-seconds cannot be negative");
            return 2;
        }
        let wait_ms = match wait_seconds.checked_mul(1000) {
            Some(value) => value,
            None => {
                eprintln!("recovery_objectives: --wait-seconds is out of range");
                return 2;
            }
        };
        let mut evaluated_objectives = requested.clone();
        if token.is_empty() {
            let protected: Vec<String> = requested
                .iter()
                .filter(|o| o.needs_authentication())
                .map(|o| o.id.clone())
                .collect();
            if !protected.is_empty() {
                eprintln!(
                    "recovery_objectives: warning — no --token/GB_TOKEN; skipping authenticated objectives: {}",
                    protected.join(", ")
                );
            }
            for objective in requested.iter().filter(|objective| objective.needs_authentication()) {
                skipped.insert(
                    objective.id.clone(),
                    "no --token/GB_TOKEN; authenticated endpoint skipped".to_string(),
                );
            }
            evaluated_objectives.retain(|objective| !objective.needs_authentication());
            if evaluated_objectives.is_empty() {
                eprintln!(
                    "recovery_objectives: warning — nothing to probe without a token (/api/health is public, /api/ready and /api/ops are authenticated)"
                );
            }
        }
        let started = Instant::now();
        let token_opt = if token.is_empty() { None } else { Some(token.as_str()) };
        results = run_drill(
            &evaluated_objectives,
            |objective| http_get(&base_url, &objective.endpoint, token_opt, 2.0),
            || started.elapsed().as_millis() as i64,
            || thread::sleep(Duration::from_millis(250)),
            |_objective| {},
            &backup_evidence,
            Some(wait_ms),
        );
    }
    let summary = build_report_summary(&requested_ids, &results, &skipped, &problems, !live);
    if as_json {
        let payload = report_to_json(&summary, &results, &problems);
        println!("{}", serde_json::to_string_pretty(&payload).unwrap_or_default());
    } else {
        println!("{}", render_text_results(&results, &problems, &summary));
    }
    objectives_exit_code(&problems, &summary)
}

// ---------------------------------------------------------------------------
// Subprocess helper with timeout (std-only replacement for Python timeout=).
// ---------------------------------------------------------------------------
enum CmdFailure {
    Spawn(String),
    Timeout,
}

struct CmdResult {
    code: i32,
    stdout: String,
    stderr: String,
}

fn run_command_timeout(
    program: &str,
    args: &[String],
    envs: &[(String, String)],
    stdin_data: Option<String>,
    timeout: Duration,
) -> Result<CmdResult, CmdFailure> {
    let mut command = Command::new(program);
    command.args(args);
    for (key, value) in envs {
        command.env(key, value);
    }
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    if stdin_data.is_some() {
        command.stdin(Stdio::piped());
    } else {
        command.stdin(Stdio::null());
    }
    let mut child = command.spawn().map_err(|e| CmdFailure::Spawn(e.to_string()))?;
    let stdin_handle = match (stdin_data, child.stdin.take()) {
        (Some(data), Some(mut stdin)) => Some(thread::spawn(move || {
            let _ = stdin.write_all(data.as_bytes());
            let _ = stdin.flush();
        })),
        _ => None,
    };
    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();
    let stdout_handle = stdout_pipe.map(|mut pipe| {
        thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = pipe.read_to_end(&mut buf);
            String::from_utf8_lossy(&buf).to_string()
        })
    });
    let stderr_handle = stderr_pipe.map(|mut pipe| {
        thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = pipe.read_to_end(&mut buf);
            String::from_utf8_lossy(&buf).to_string()
        })
    });
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if started.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(CmdFailure::Timeout);
                }
                thread::sleep(Duration::from_millis(20));
            }
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(CmdFailure::Spawn(e.to_string()));
            }
        }
    };
    if let Some(handle) = stdin_handle {
        let _ = handle.join();
    }
    let stdout = stdout_handle.and_then(|h| h.join().ok()).unwrap_or_default();
    let stderr = stderr_handle.and_then(|h| h.join().ok()).unwrap_or_default();
    Ok(CmdResult { code: status.code().unwrap_or(-1), stdout, stderr })
}

// ---------------------------------------------------------------------------
// Credential hygiene (scripts/restore_drill_credentials.py).
// ---------------------------------------------------------------------------
const SECRET_KEYS: [&str; 3] = ["password", "passfile", "pgpassfile"];

fn percent_decode(input: &str, plus_as_space: bool) -> String {
    let bytes = input.as_bytes();
    let mut out: Vec<u8> = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if plus_as_space && b == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        if b == b'%' && i + 2 < bytes.len() {
            let hex = |c: u8| -> Option<u8> {
                match c {
                    b'0'..=b'9' => Some(c - b'0'),
                    b'a'..=b'f' => Some(c - b'a' + 10),
                    b'A'..=b'F' => Some(c - b'A' + 10),
                    _ => None,
                }
            };
            if let (Some(hi), Some(lo)) = (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                out.push(hi * 16 + lo);
                i += 3;
                continue;
            }
        }
        out.push(b);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn url_query_encode(input: &str) -> String {
    let mut out = String::new();
    for b in input.as_bytes() {
        let c = *b;
        if c.is_ascii_alphanumeric() || matches!(c, b'_' | b'.' | b'-' | b'~') {
            out.push(c as char);
        } else if c == b' ' {
            out.push('+');
        } else {
            out.push_str(&format!("%{:02X}", c));
        }
    }
    out
}

fn split_credentials(dsn: &str) -> (String, String, String) {
    let (scheme, rest) = match dsn.find("://") {
        Some(idx) => (&dsn[..idx], &dsn[idx + 3..]),
        None => ("", dsn),
    };
    let (before_fragment, fragment) = match rest.find('#') {
        Some(idx) => (&rest[..idx], Some(&rest[idx + 1..])),
        None => (rest, None),
    };
    let (before_query, query) = match before_fragment.find('?') {
        Some(idx) => (&before_fragment[..idx], Some(&before_fragment[idx + 1..])),
        None => (before_fragment, None),
    };
    let (mut netloc, path) = match before_query.find('/') {
        Some(idx) => (&before_query[..idx], &before_query[idx..]),
        None => (before_query, ""),
    };
    let mut user = String::new();
    let mut password = String::new();
    if let Some(at) = netloc.rfind('@') {
        let userinfo = &netloc[..at];
        netloc = &netloc[at + 1..];
        match userinfo.find(':') {
            Some(colon) => {
                user = percent_decode(&userinfo[..colon], false);
                password = percent_decode(&userinfo[colon + 1..], false);
            }
            None => {
                user = percent_decode(userinfo, false);
            }
        }
    }
    let mut query_pairs: Vec<(String, String)> = Vec::new();
    if let Some(query) = query {
        for part in query.split('&') {
            if part.is_empty() {
                continue;
            }
            let (raw_key, raw_value) = match part.find('=') {
                Some(eq) => (&part[..eq], &part[eq + 1..]),
                None => (part, ""),
            };
            let key = percent_decode(raw_key, true);
            let value = percent_decode(raw_value, true);
            let lower = key.to_ascii_lowercase();
            if lower == "password" {
                password = percent_decode(&value, false);
            } else if !SECRET_KEYS.contains(&lower.as_str()) {
                query_pairs.push((key, value));
            }
        }
    }
    let encoded_query = query_pairs
        .iter()
        .map(|(k, v)| format!("{}={}", url_query_encode(k), url_query_encode(v)))
        .collect::<Vec<_>>()
        .join("&");
    let mut safe = String::new();
    if !scheme.is_empty() {
        safe.push_str(scheme);
        safe.push_str("://");
    }
    safe.push_str(netloc);
    safe.push_str(path);
    if !encoded_query.is_empty() {
        safe.push('?');
        safe.push_str(&encoded_query);
    }
    if let Some(frag) = fragment {
        safe.push('#');
        safe.push_str(frag);
    }
    (safe, user, password)
}

fn shlex_quote(value: &str) -> String {
    if value.is_empty() {
        return "''".to_string();
    }
    let safe = value
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b"_@%+=:,./-".contains(&b));
    if safe {
        return value.to_string();
    }
    format!("'{}'", value.replace('\'', "'\\''"))
}

fn write_pg_env(dsn: &str, env_path: &Path) -> Result<String, String> {
    let (safe, user, password) = split_credentials(dsn);
    if let Some(parent) = env_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
    }
    let mut lines: Vec<String> = Vec::new();
    if !user.is_empty() {
        lines.push(format!("export PGUSER={}", shlex_quote(&user)));
    }
    if !password.is_empty() {
        lines.push(format!("export PGPASSWORD={}", shlex_quote(&password)));
    }
    let content = if lines.is_empty() {
        String::new()
    } else {
        format!("{}\n", lines.join("\n"))
    };
    fs::write(env_path, content).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let perms = fs::Permissions::from_mode(0o600);
        fs::set_permissions(env_path, perms).map_err(|e| e.to_string())?;
    }
    Ok(safe)
}

fn credential_self_test(failures: &mut Vec<String>) {
    let cases = [
        ("postgres://alice:S3cr3t%21@db.example:5432/botserver?sslmode=disable", "S3cr3t!", "alice"),
        ("postgres://db.example:5432/botserver?password=leak&sslmode=disable", "leak", ""),
    ];
    let tmp = env::temp_dir().join(format!(
        "restore-drill-cred-{}-{}",
        std::process::id(),
        SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0)
    ));
    if fs::create_dir_all(&tmp).is_err() {
        failures.push("cannot create temporary directory for credential self-test".to_string());
        return;
    }
    for (fake, secret, user) in cases {
        let path = tmp.join("pg.env");
        let safe = match write_pg_env(fake, &path) {
            Ok(s) => s,
            Err(e) => {
                failures.push(format!("write_pg_env failed: {}", e));
                continue;
            }
        };
        if safe.contains(secret) || (!user.is_empty() && safe.contains(user)) || safe.contains("password=") {
            failures.push(format!("safe DSN still carries credential material: {}", safe));
        }
        let mode = fs::metadata(&path)
            .ok()
            .map(|m| {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    m.permissions().mode() & 0o777
                }
                #[cfg(not(unix))]
                {
                    0o600
                }
            })
            .unwrap_or(0);
        if mode != 0o600 {
            failures.push(format!("credential env file mode is {:o}, expected 600", mode));
        }
        let content = fs::read_to_string(&path).unwrap_or_default();
        if !content.contains("PGPASSWORD=") || !content.contains(secret) {
            failures.push("credential env file did not carry the decoded password".to_string());
        }
        if !user.is_empty() && !content.contains(&format!("PGUSER={}", shlex_quote(user))) {
            failures.push("credential env file did not carry the decoded user".to_string());
        }
        let _ = fs::remove_file(&path);

        if Path::new("/proc/self/cmdline").is_file() {
            let child = Command::new("python3")
                .args(["-c", "import time; time.sleep(30)"])
                .arg(&safe)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .stdin(Stdio::null())
                .spawn();
            if let Ok(mut proc) = child {
                let pid = proc.id();
                let argv = fs::read(format!("/proc/{}/cmdline", pid)).unwrap_or_default();
                let _ = proc.kill();
                let _ = proc.wait();
                let secret_bytes = secret.as_bytes();
                let user_bytes = user.as_bytes();
                let leaked = argv.windows(secret_bytes.len()).any(|w| w == secret_bytes)
                    || (!user.is_empty() && argv.windows(user_bytes.len()).any(|w| w == user_bytes));
                if leaked {
                    failures.push(format!("credential leaked into a process argument list: {}", safe));
                }
            }
        }
    }
    let _ = fs::remove_dir_all(&tmp);
}

// ---------------------------------------------------------------------------
// Restore drill checks (scripts/restore_drill_checks.py).
// ---------------------------------------------------------------------------
const CORE_TABLES: [&str; 4] = ["organizations", "branches", "bots", "users"];
const SCOPE_COLUMNS: [&str; 4] = ["org_id", "branch_id", "bot_id", "tenant_id"];
const GLOBAL_SCOPE: &str = "00000000-0000-0000-0000-000000000000";
const MIGRATIONS_TABLE: &str = "__diesel_schema_migrations";
const MAX_DETAILS: usize = 8;
const RESTORE_TIMEOUT_SECS: u64 = 900;

fn last_line(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .last()
        .unwrap_or("")
        .to_string()
}

fn mask_dsn(dsn: &str) -> String {
    match Regex::new(r"^([a-zA-Z][a-zA-Z0-9+.\-]*)://[^@/]*@") {
        Ok(re) => re.replace(dsn, "$1://***@").to_string(),
        Err(_) => dsn.to_string(),
    }
}

fn swap_database(dsn: &str, name: &str) -> Result<String, String> {
    let (base, query) = match dsn.find('?') {
        Some(idx) => (&dsn[..idx], Some(&dsn[idx + 1..])),
        None => (dsn, None),
    };
    let cut = match base.rfind('/') {
        Some(i) => i,
        None => return Err(format!("cannot find the database name in {}", mask_dsn(dsn))),
    };
    let swapped = format!("{}/{}", &base[..cut], name);
    Ok(match query {
        Some(q) => format!("{}?{}", swapped, q),
        None => swapped,
    })
}

fn restore_psql(dsn: &str, sql: &str) -> Result<Vec<Vec<String>>, String> {
    let args: Vec<String> = vec![
        dsn.to_string(),
        "-tA".to_string(),
        "-F".to_string(),
        "\t".to_string(),
        "-v".to_string(),
        "ON_ERROR_STOP=1".to_string(),
        "-q".to_string(),
        "-c".to_string(),
        sql.to_string(),
    ];
    let result = match run_command_timeout("psql", &args, &[], None, Duration::from_secs(RESTORE_TIMEOUT_SECS)) {
        Ok(r) => r,
        Err(CmdFailure::Timeout) => return Err(format!("psql timed out after {}s", RESTORE_TIMEOUT_SECS)),
        Err(CmdFailure::Spawn(msg)) => return Err(format!("psql is not installed: {}", msg)),
    };
    if result.code != 0 {
        let detail = if !last_line(&result.stderr).is_empty() {
            last_line(&result.stderr)
        } else {
            last_line(&result.stdout)
        };
        return Err(format!("psql failed: {}", detail));
    }
    Ok(result
        .stdout
        .lines()
        .filter(|line| !line.is_empty())
        .map(|line| line.split('\t').map(str::to_string).collect())
        .collect())
}

fn quote_ident(identifier: &str) -> String {
    format!("\"{}\"", identifier.replace('"', "\"\""))
}

fn base_tables(dsn: &str) -> Result<Vec<String>, String> {
    let rows = restore_psql(
        dsn,
        "select table_name from information_schema.tables where table_schema = 'public' and table_type = 'BASE TABLE' order by table_name",
    )?;
    Ok(rows.into_iter().filter_map(|row| row.get(0).cloned()).collect())
}

fn column_inventory(dsn: &str) -> Result<BTreeMap<String, BTreeSet<String>>, String> {
    let columns = SCOPE_COLUMNS.iter().map(|c| format!("'{}'", c)).collect::<Vec<_>>().join(", ");
    let rows = restore_psql(
        dsn,
        &format!(
            "select table_name, column_name from information_schema.columns where table_schema = 'public' and data_type = 'uuid' and column_name in ({})",
            columns
        ),
    )?;
    let mut inventory: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for row in rows {
        if row.len() == 2 {
            if let (Some(table), Some(column)) = (row.get(0), row.get(1)) {
                inventory.entry(table.clone()).or_default().insert(column.clone());
            }
        }
    }
    Ok(inventory)
}

fn table_counts(dsn: &str, tables: &[String]) -> Result<BTreeMap<String, i64>, String> {
    if tables.is_empty() {
        return Ok(BTreeMap::new());
    }
    let union = tables
        .iter()
        .map(|table| format!("select '{}' as table_name, count(*) from public.{}", table, quote_ident(table)))
        .collect::<Vec<_>>()
        .join(" union all ");
    let rows = restore_psql(dsn, &union)?;
    let mut counts = BTreeMap::new();
    for row in rows {
        if row.len() == 2 {
            if let (Some(name), Some(value)) = (row.get(0), row.get(1)) {
                if let Ok(count) = value.trim().parse::<i64>() {
                    counts.insert(name.clone(), count);
                }
            }
        }
    }
    Ok(counts)
}

fn migration_count(dsn: &str, tables: &[String]) -> Result<i64, String> {
    if !tables.iter().any(|t| t == MIGRATIONS_TABLE) {
        return Ok(0);
    }
    let rows = restore_psql(dsn, &format!("select count(*) from public.{}", quote_ident(MIGRATIONS_TABLE)))?;
    Ok(rows
        .first()
        .and_then(|row| row.first())
        .and_then(|value| value.trim().parse::<i64>().ok())
        .unwrap_or(0))
}

fn probe_statements(
    inventory: &BTreeMap<String, BTreeSet<String>>,
    tables: &[String],
) -> BTreeMap<String, String> {
    let mut probes: BTreeMap<String, String> = BTreeMap::new();
    let tenant = format!("x.org_id is not null and x.org_id <> '{}'::uuid", GLOBAL_SCOPE);
    for (table, columns) in inventory.iter() {
        let target = format!("public.{} x", quote_ident(table));
        if columns.contains("org_id") && table.as_str() != "organizations" {
            probes.insert(
                format!("org_orphan:{}", table),
                format!(
                    "select count(*) from {} where {} and not exists (select 1 from public.organizations o where o.org_id = x.org_id)",
                    target, tenant
                ),
            );
        }
        if columns.contains("branch_id") && columns.contains("org_id") {
            probes.insert(
                format!("branch_cross_org:{}", table),
                format!(
                    "select count(*) from {} join public.branches b on b.id = x.branch_id where {} and b.org_id <> x.org_id",
                    target, tenant
                ),
            );
        }
        if columns.contains("bot_id") && columns.contains("org_id") {
            probes.insert(
                format!("bot_cross_org:{}", table),
                format!(
                    "select count(*) from {} join public.bots b on b.id = x.bot_id where {} and b.org_id <> x.org_id",
                    target, tenant
                ),
            );
        }
    }
    let has = |name: &str| tables.iter().any(|t| t.as_str() == name);
    if has("bots") && has("branches") {
        probes.insert(
            "bots_branch_cross_org".to_string(),
            format!(
                "select count(*) from public.bots b join public.branches br on br.id = b.branch_id where b.org_id <> '{}'::uuid and br.org_id <> b.org_id",
                GLOBAL_SCOPE
            ),
        );
    }
    if has("branches") && has("organizations") {
        probes.insert(
            "branches_org_orphan".to_string(),
            format!(
                "select count(*) from public.branches br where br.org_id <> '{}'::uuid and not exists (select 1 from public.organizations o where o.org_id = br.org_id)",
                GLOBAL_SCOPE
            ),
        );
    }
    if has("organizations") && has("tenants") {
        probes.insert(
            "organizations_tenant_orphan".to_string(),
            "select count(*) from public.organizations o where o.tenant_id is not null and not exists (select 1 from public.tenants t where t.id = o.tenant_id)".to_string(),
        );
    }
    probes
}

fn run_probes(
    dsn: &str,
    inventory: &BTreeMap<String, BTreeSet<String>>,
    tables: &[String],
) -> Result<BTreeMap<String, i64>, String> {
    let mut results = BTreeMap::new();
    for (name, sql) in probe_statements(inventory, tables) {
        let rows = restore_psql(dsn, &sql)?;
        let count = rows
            .first()
            .and_then(|row| row.first())
            .and_then(|value| value.trim().parse::<i64>().ok())
            .unwrap_or(0);
        results.insert(name, count);
    }
    Ok(results)
}

fn observe_database(dsn: &str) -> Result<Value, String> {
    let tables = base_tables(dsn)?;
    if tables.is_empty() {
        return Err(format!(
            "no tables in the public schema of {} — is this the right database?",
            mask_dsn(dsn)
        ));
    }
    let inventory = column_inventory(dsn)?;
    let migrations = migration_count(dsn, &tables)?;
    let counts = table_counts(dsn, &tables)?;
    let probes = run_probes(dsn, &inventory, &tables)?;
    let mut core_missing: Vec<String> = Vec::new();
    for table in CORE_TABLES {
        if !tables.iter().any(|t| t.as_str() == table) {
            core_missing.push(table.to_string());
        }
    }
    let tables_value: Map<String, Value> = counts.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
    let probes_value: Map<String, Value> = probes.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
    Ok(json!({
        "dsn": mask_dsn(dsn),
        "taken_at": format_iso_utc(now_utc(), true),
        "migrations": migrations,
        "tables": Value::Object(tables_value),
        "probes": Value::Object(probes_value),
        "core_missing": core_missing,
    }))
}

fn int_field(value: &Value, key: &str) -> i64 {
    match get_field(value, key) {
        Some(Value::Number(n)) => n.as_i64().unwrap_or(0),
        Some(Value::String(s)) => s.trim().parse::<i64>().unwrap_or(0),
        _ => 0,
    }
}

fn compare_restore(observed: &Value, expected: Option<&Value>, min_migrations: i64) -> Vec<String> {
    let mut failures: Vec<String> = Vec::new();
    if let Some(missing) = get_field(observed, "core_missing").and_then(Value::as_array) {
        for table in missing {
            failures.push(format!(
                "core table `{}` is missing — this is not a General Bots schema",
                py_display(table)
            ));
        }
    }
    let migrations = int_field(observed, "migrations");
    if migrations < min_migrations {
        failures.push(format!(
            "`{}` has {} row(s), expected at least {} — the migration history did not survive the restore",
            MIGRATIONS_TABLE, migrations, min_migrations
        ));
    }
    if let Some(expected) = expected {
        if py_truthy(expected) {
            let empty_map = Map::new();
            let wanted = get_field(expected, "tables").and_then(Value::as_object).unwrap_or(&empty_map);
            let restored_map = get_field(observed, "tables").and_then(Value::as_object).unwrap_or(&empty_map);
            let mut differences: Vec<String> = Vec::new();
            let mut wanted_keys: Vec<&String> = wanted.keys().collect();
            wanted_keys.sort();
            for table in wanted_keys {
                let wanted_val = wanted.get(table).cloned().unwrap_or(Value::Null);
                match restored_map.get(table) {
                    None => differences.push(format!(
                        "`{}` is missing (the source had {} rows)",
                        table,
                        py_display(&wanted_val)
                    )),
                    Some(restored_val) => {
                        if !py_eq(restored_val, &wanted_val) {
                            differences.push(format!(
                                "`{}`: {} rows, the source had {}",
                                table,
                                py_display(restored_val),
                                py_display(&wanted_val)
                            ));
                        }
                    }
                }
            }
            let mut extra: Vec<&String> = restored_map.keys().filter(|k| !wanted.contains_key(*k)).collect();
            extra.sort();
            if !extra.is_empty() {
                let names = extra
                    .iter()
                    .take(MAX_DETAILS)
                    .map(|name| format!("`{}`", name))
                    .collect::<Vec<_>>()
                    .join(", ");
                differences.push(format!(
                    "{} table(s) exist only in the restore: {}",
                    extra.len(),
                    names
                ));
            }
            if !differences.is_empty() {
                failures.push(format!(
                    "{} row-count difference(s) against the source manifest",
                    differences.len()
                ));
                for diff in differences.iter().take(MAX_DETAILS) {
                    failures.push(diff.clone());
                }
                if differences.len() > MAX_DETAILS {
                    failures.push(format!(
                        "... and {} more difference(s)",
                        differences.len() - MAX_DETAILS
                    ));
                }
            }
        }
    }
    if let Some(probes) = get_field(observed, "probes").and_then(Value::as_object) {
        let mut names: Vec<&String> = probes.keys().collect();
        names.sort();
        for name in names {
            if let Some(rows) = probes.get(name) {
                if py_truthy(rows) {
                    failures.push(format!(
                        "`{}`: {} row(s) point outside their own tenant",
                        name,
                        py_display(rows)
                    ));
                }
            }
        }
    }
    failures
}

fn restore_summary(observed: &Value, failures: &[String]) -> String {
    let tables = get_field(observed, "tables").and_then(Value::as_object);
    let probes = get_field(observed, "probes").and_then(Value::as_object);
    let total: i64 = tables
        .map(|t| t.values().filter_map(Value::as_i64).sum())
        .unwrap_or(0);
    let probe_count: i64 = probes
        .map(|p| p.values().filter_map(Value::as_i64).sum())
        .unwrap_or(0);
    let verdict = if failures.is_empty() {
        "PASS".to_string()
    } else {
        format!("FAIL ({} failure(s))", failures.len())
    };
    format!(
        "restore drill: {} — {} migration(s), {} table(s), {} row(s), {} tenant probe(s) returning {} foreign row(s)",
        verdict,
        py_display(get_field(observed, "migrations").unwrap_or(&Value::Null)),
        tables.map(|t| t.len()).unwrap_or(0),
        total,
        probes.map(|p| p.len()).unwrap_or(0),
        probe_count
    )
}

fn write_restore_report(
    path: &Path,
    observed: &Value,
    failures: &[String],
    label: &str,
    note: &str,
) -> Result<(), String> {
    let field_default = |key: &str| -> String {
        match get_field(observed, key) {
            None => String::new(),
            Some(v) => py_display(v),
        }
    };
    let table_count = get_field(observed, "tables").and_then(Value::as_object).map(|t| t.len()).unwrap_or(0);
    let table_rows: i64 = get_field(observed, "tables")
        .and_then(Value::as_object)
        .map(|t| t.values().filter_map(Value::as_i64).sum())
        .unwrap_or(0);
    let probe_count = get_field(observed, "probes").and_then(Value::as_object).map(|p| p.len()).unwrap_or(0);
    let probe_rows: i64 = get_field(observed, "probes")
        .and_then(Value::as_object)
        .map(|p| p.values().filter_map(Value::as_i64).sum())
        .unwrap_or(0);
    let mut lines = vec![
        format!("# Restore drill — {}", field_default("taken_at")),
        String::new(),
        format!("- target: `{}`", field_default("dsn")),
        format!("- mode: {}", label),
    ];
    if !note.is_empty() {
        lines.push(format!("- source: {}", note));
    }
    lines.push(format!(
        "- migrations applied: {}",
        get_field(observed, "migrations").map(py_display).unwrap_or_else(|| "0".to_string())
    ));
    lines.push(format!(
        "- tables compared: {} ({} rows)",
        table_count, table_rows
    ));
    lines.push(format!(
        "- tenant probes: {}, {} row(s) outside their tenant",
        probe_count, probe_rows
    ));
    lines.push(format!("- result: **{}**", if failures.is_empty() { "PASS" } else { "FAIL" }));
    lines.push(String::new());
    if !failures.is_empty() {
        lines.push("## Failures".to_string());
        lines.push(String::new());
        for failure in failures {
            lines.push(format!("- {}", failure));
        }
        lines.push(String::new());
    }
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
    }
    fs::write(path, lines.join("\n")).map_err(|e| e.to_string())
}

fn fixture_inventory() -> BTreeMap<String, BTreeSet<String>> {
    let mut inventory: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut bots = BTreeSet::new();
    for c in ["org_id", "branch_id", "bot_id"] {
        bots.insert(c.to_string());
    }
    inventory.insert("bots".to_string(), bots);
    let mut messages = BTreeSet::new();
    for c in ["org_id", "bot_id"] {
        messages.insert(c.to_string());
    }
    inventory.insert("messages".to_string(), messages);
    let mut organizations = BTreeSet::new();
    organizations.insert("org_id".to_string());
    inventory.insert("organizations".to_string(), organizations);
    let mut branches = BTreeSet::new();
    branches.insert("org_id".to_string());
    inventory.insert("branches".to_string(), branches);
    inventory
}

fn restore_fixture_self_test() -> i32 {
    let inventory = fixture_inventory();
    let fixture_tables: Vec<String> = ["bots", "branches", "messages", "organizations"]
        .iter()
        .map(|s| (*s).to_string())
        .collect();
    let probe_map = probe_statements(&inventory, &fixture_tables);
    let probes: Map<String, Value> = probe_map.keys().map(|k| (k.clone(), json!(0))).collect();
    let tables_value = json!({
        "organizations": 3,
        "branches": 4,
        "bots": 6,
        "users": 9,
        "messages": 120,
    });
    let tables_obj = tables_value.as_object().cloned().unwrap_or_default();
    let clean = json!({
        "migrations": 137,
        "tables": tables_value,
        "probes": Value::Object(probes.clone()),
        "core_missing": [],
    });
    let manifest = json!({"tables": Value::Object(tables_obj.clone())});

    let mut failures: Vec<String> = Vec::new();
    credential_self_test(&mut failures);

    let mut short_tables = tables_obj.clone();
    short_tables.insert("users".to_string(), json!(7));
    let mut extra_tables = tables_obj.clone();
    extra_tables.insert("leftover".to_string(), json!(4));
    let mut missing_msg_tables = tables_obj.clone();
    missing_msg_tables.remove("messages");
    let mut cross_probes = probes.clone();
    cross_probes.insert("bot_cross_org:messages".to_string(), json!(2));

    let cases: Vec<(&str, Value, Option<Value>, i64, bool, &str)> = vec![
        ("clean restore", clean.clone(), Some(manifest.clone()), 1, true, ""),
        ("no manifest still checks tenancy", clean.clone(), None, 1, true, ""),
        (
            "short table",
            json!({"migrations": 137, "tables": Value::Object(short_tables), "probes": Value::Object(probes.clone()), "core_missing": []}),
            Some(manifest.clone()),
            1,
            false,
            "`users`",
        ),
        (
            "cross-tenant bot",
            json!({"migrations": 137, "tables": Value::Object(tables_obj.clone()), "probes": Value::Object(cross_probes), "core_missing": []}),
            Some(manifest.clone()),
            1,
            false,
            "bot_cross_org:messages",
        ),
        (
            "missing table",
            json!({"migrations": 137, "tables": Value::Object(missing_msg_tables), "probes": Value::Object(probes.clone()), "core_missing": []}),
            Some(manifest.clone()),
            1,
            false,
            "`messages`",
        ),
        (
            "empty migration history",
            json!({"migrations": 0, "tables": Value::Object(tables_obj.clone()), "probes": Value::Object(probes.clone()), "core_missing": []}),
            Some(manifest.clone()),
            1,
            false,
            MIGRATIONS_TABLE,
        ),
        (
            "not a bot schema",
            json!({"migrations": 137, "tables": {"users": 9}, "probes": Value::Object(probes.clone()), "core_missing": ["bots"]}),
            None,
            1,
            false,
            "core table `bots`",
        ),
        (
            "extra table only in the restore",
            json!({"migrations": 137, "tables": Value::Object(extra_tables), "probes": Value::Object(probes.clone()), "core_missing": []}),
            Some(manifest.clone()),
            1,
            false,
            "`leftover`",
        ),
    ];
    for (name, observed, expected, minimum, should_pass, needle) in cases.iter() {
        let found = compare_restore(observed, expected.as_ref(), *minimum);
        if *should_pass && !found.is_empty() {
            failures.push(format!("case `{}`: expected PASS, got {:?}", name, found));
        }
        if !*should_pass && found.is_empty() {
            failures.push(format!("case `{}`: expected FAIL, got a pass", name));
        }
        if !needle.is_empty() && !found.iter().any(|m| m.contains(*needle)) {
            failures.push(format!("case `{}`: no failure mentions {}: {:?}", name, needle, found));
        }
    }
    match swap_database("postgres://gb:secret@127.0.0.1:5432/botserver?sslmode=disable", "gb_restore_drill_42") {
        Ok(swapped) => {
            if swapped != "postgres://gb:secret@127.0.0.1:5432/gb_restore_drill_42?sslmode=disable" {
                failures.push(format!("scratch URL rewrite is wrong: {}", swapped));
            }
        }
        Err(e) => failures.push(format!("scratch URL rewrite failed: {}", e)),
    }
    if mask_dsn("postgres://gb:secret@127.0.0.1:5432/botserver") != "postgres://***@127.0.0.1:5432/botserver" {
        failures.push("mask() leaked credentials".to_string());
    }
    if let Some(org_probe) = probe_statements(&inventory, &fixture_tables).get("org_orphan:messages") {
        if !org_probe.contains(GLOBAL_SCOPE) {
            failures.push("org probes must treat the nil UUID as the global scope, not as a tenant".to_string());
        }
    } else {
        failures.push("org_orphan:messages probe missing".to_string());
    }

    if !failures.is_empty() {
        for failure in failures.iter() {
            eprintln!("FAIL: {}", failure);
        }
        return 1;
    }
    println!(
        "self-test: ok ({} assertion case(s), scratch URL, masking, 0600 creds)",
        cases.len()
    );
    0
}

fn restore_checks_run(args: &[String]) -> i32 {
    let mut self_test = false;
    let mut dsn: Option<String> = None;
    let mut expected: Option<String> = None;
    let mut manifest: Option<String> = None;
    let mut out_path: Option<String> = None;
    let mut report: Option<String> = None;
    let mut label = "restored copy".to_string();
    let mut note = String::new();
    let mut min_migrations: i64 = 1;
    let mut scratch_url: Option<String> = None;
    let mut name: Option<String> = None;
    let mut prepare_conn: Option<String> = None;
    let mut i = 0usize;
    let value_of = |args: &[String], idx: &mut usize, opt: &str| -> Result<String, ()> {
        *idx += 1;
        match args.get(*idx) {
            Some(v) => Ok(v.clone()),
            None => {
                eprintln!("error: argument {} expected one argument", opt);
                Err(())
            }
        }
    };
    while i < args.len() {
        match args[i].as_str() {
            "--self-test" => self_test = true,
            "--dsn" => match value_of(args, &mut i, "--dsn") {
                Ok(v) => dsn = Some(v),
                Err(_) => return 2,
            },
            "--expected" => match value_of(args, &mut i, "--expected") {
                Ok(v) => expected = Some(v),
                Err(_) => return 2,
            },
            "--manifest" => match value_of(args, &mut i, "--manifest") {
                Ok(v) => manifest = Some(v),
                Err(_) => return 2,
            },
            "--out" => match value_of(args, &mut i, "--out") {
                Ok(v) => out_path = Some(v),
                Err(_) => return 2,
            },
            "--report" => match value_of(args, &mut i, "--report") {
                Ok(v) => report = Some(v),
                Err(_) => return 2,
            },
            "--label" => match value_of(args, &mut i, "--label") {
                Ok(v) => label = v,
                Err(_) => return 2,
            },
            "--note" => match value_of(args, &mut i, "--note") {
                Ok(v) => note = v,
                Err(_) => return 2,
            },
            "--min-migrations" => match value_of(args, &mut i, "--min-migrations") {
                Ok(v) => match v.parse::<i64>() {
                    Ok(n) => min_migrations = n,
                    Err(_) => {
                        eprintln!("error: argument --min-migrations: invalid int value: '{}'", v);
                        return 2;
                    }
                },
                Err(_) => return 2,
            },
            "--scratch-url" => match value_of(args, &mut i, "--scratch-url") {
                Ok(v) => scratch_url = Some(v),
                Err(_) => return 2,
            },
            "--name" => match value_of(args, &mut i, "--name") {
                Ok(v) => name = Some(v),
                Err(_) => return 2,
            },
            "--prepare-conn" => match value_of(args, &mut i, "--prepare-conn") {
                Ok(v) => prepare_conn = Some(v),
                Err(_) => return 2,
            },
            other => {
                eprintln!("error: unrecognized arguments: {}", other);
                return 2;
            }
        }
        i += 1;
    }

    if let Some(env_file) = prepare_conn {
        let mut input = String::new();
        if std::io::stdin().read_to_string(&mut input).is_err() {
            eprintln!("error: cannot read DSN from stdin");
            return 2;
        }
        let dsn_text = input.trim_end_matches('\n').to_string();
        match write_pg_env(&dsn_text, Path::new(&env_file)) {
            Ok(safe) => {
                println!("{}", safe);
                return 0;
            }
            Err(e) => {
                eprintln!("error: {}", e);
                return 2;
            }
        }
    }
    if self_test {
        return restore_fixture_self_test();
    }
    if let Some(url) = scratch_url {
        let name = match name {
            Some(n) => n,
            None => {
                eprintln!("error: --scratch-url needs --name");
                return 2;
            }
        };
        match swap_database(&url, &name) {
            Ok(value) => {
                println!("{}", value);
                return 0;
            }
            Err(e) => {
                eprintln!("error: {}", e);
                return 2;
            }
        }
    }
    let dsn = match dsn {
        Some(d) => d,
        None => {
            eprintln!("error: --dsn is required (or use --self-test / --scratch-url)");
            return 2;
        }
    };

    if let Some(manifest_path) = manifest {
        let observed = match observe_database(&dsn) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("error: {}", e);
                return 2;
            }
        };
        let path = Path::new(&manifest_path);
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                let _ = fs::create_dir_all(parent);
            }
        }
        let manifest_value = json!({
            "dsn": get_or_null(&observed, "dsn"),
            "tables": get_or_null(&observed, "tables"),
            "migrations": get_or_null(&observed, "migrations"),
        });
        if let Err(e) = fs::write(path, serde_json::to_string_pretty(&manifest_value).unwrap_or_default()) {
            eprintln!("error: {}", e);
            return 2;
        }
        let table_count = get_field(&observed, "tables")
            .and_then(Value::as_object)
            .map(|t| t.len())
            .unwrap_or(0);
        println!("manifest: {} ({} tables)", manifest_path, table_count);
        return 0;
    }
    let expected_value = match expected {
        Some(path) => {
            let file = Path::new(&path);
            if !file.is_file() {
                eprintln!("error: expected manifest not found: {}", path);
                return 2;
            }
            let text = match fs::read_to_string(file) {
                Ok(t) => t,
                Err(e) => {
                    eprintln!("error: {}", e);
                    return 2;
                }
            };
            match serde_json::from_str::<Value>(&text) {
                Ok(v) => Some(v),
                Err(e) => {
                    eprintln!("error: expected manifest is not valid JSON: {}", e);
                    return 2;
                }
            }
        }
        None => None,
    };
    let observed = match observe_database(&dsn) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("error: {}", e);
            return 2;
        }
    };
    let failures = compare_restore(&observed, expected_value.as_ref(), min_migrations);
    if let Some(out) = out_path {
        if let Err(e) = fs::write(&out, serde_json::to_string_pretty(&observed).unwrap_or_default()) {
            eprintln!("error: {}", e);
            return 2;
        }
    }
    if let Some(report_path) = report {
        if let Err(e) = write_restore_report(Path::new(&report_path), &observed, &failures, &label, &note) {
            eprintln!("error: {}", e);
            return 2;
        }
    }
    for failure in failures.iter() {
        eprintln!("MISMATCH: {}", failure);
    }
    println!("{}", restore_summary(&observed, &failures));
    if failures.is_empty() { 0 } else { 1 }
}

fn restore_credentials_run(args: &[String]) -> i32 {
    let mut self_test = false;
    let mut prepare_conn: Option<String> = None;
    let mut split_dsn: Option<String> = None;
    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--self-test" => self_test = true,
            "--prepare-conn" => {
                i += 1;
                match args.get(i) {
                    Some(v) => prepare_conn = Some(v.clone()),
                    None => {
                        eprintln!("error: --prepare-conn needs a file");
                        return 2;
                    }
                }
            }
            "--split" => {
                i += 1;
                match args.get(i) {
                    Some(v) => split_dsn = Some(v.clone()),
                    None => {
                        eprintln!("error: --split needs a DSN");
                        return 2;
                    }
                }
            }
            other => {
                eprintln!("error: unrecognized arguments: {}", other);
                return 2;
            }
        }
        i += 1;
    }
    if let Some(env_file) = prepare_conn {
        let mut input = String::new();
        if std::io::stdin().read_to_string(&mut input).is_err() {
            eprintln!("error: cannot read DSN from stdin");
            return 2;
        }
        let text = input.trim_end_matches('\n').to_string();
        match write_pg_env(&text, Path::new(&env_file)) {
            Ok(safe) => {
                println!("{}", safe);
                return 0;
            }
            Err(e) => {
                eprintln!("error: {}", e);
                return 2;
            }
        }
    }
    if let Some(dsn) = split_dsn {
        let (safe, user, password) = split_credentials(&dsn);
        let payload = json!({"safe_dsn": safe, "user": user, "password": password});
        println!("{}", serde_json::to_string_pretty(&payload).unwrap_or_default());
        return 0;
    }
    if !self_test {
        self_test = true;
    }
    if self_test {
        let mut failures = Vec::new();
        credential_self_test(&mut failures);
        if !failures.is_empty() {
            for failure in failures.iter() {
                eprintln!("FAIL: {}", failure);
            }
            return 1;
        }
        println!("self-test: ok (credential hygiene)");
        return 0;
    }
    0
}

// ---------------------------------------------------------------------------
// Rollback ledger publication (scripts/publish_rollback_ledgers.py).
// ---------------------------------------------------------------------------
const ROLLBACK_MAX_ROWS: usize = 100_000;
const ROLLBACK_SURFACES: [&str; 8] = [
    "mail", "identity", "calendar", "contacts", "files", "bots", "knowledge", "settings",
];

const EXPORT_SQL: &str = r#"
BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY;
SET LOCAL statement_timeout = '20s';
SET LOCAL lock_timeout = '2s';
WITH headers AS (
    SELECT capture_id, surface, captured_at, expected_rows, complete
    FROM public.gb_migration_rollback_export_headers
    WHERE job_id = :'job_id'::uuid AND org_id = :'org_id'::uuid
      AND branch_id = :'branch_id'::uuid AND side = :'side'
      AND capture_id IN (:'baseline_id'::uuid, :'observation_id'::uuid)
    LIMIT 17
), records AS (
    SELECT capture_id, surface, record_key, digest
    FROM public.gb_migration_rollback_export_records
    WHERE job_id = :'job_id'::uuid AND org_id = :'org_id'::uuid
      AND branch_id = :'branch_id'::uuid AND side = :'side'
      AND capture_id IN (:'baseline_id'::uuid, :'observation_id'::uuid)
    LIMIT 200001
)
SELECT json_build_object(
    'side', (SELECT side FROM public.gb_migration_rollback_export_binding),
    'headers', COALESCE((SELECT json_agg(headers) FROM headers), '[]'::json),
    'records', COALESCE((SELECT json_agg(records) FROM records), '[]'::json)
);
COMMIT;
"#;

const PUBLISH_SQL: &str = r##"
BEGIN;
SET LOCAL statement_timeout = '25s';
SET LOCAL lock_timeout = '2s';
CREATE TEMP TABLE submitted_rollback_observation (payload jsonb) ON COMMIT DROP;
INSERT INTO submitted_rollback_observation VALUES (PAYLOAD);

WITH published AS (
    INSERT INTO gb_rollback_ledger.observations (
        observation_id, job_id, org_id, branch_id, cutover_at, cutover_revision, observed_at
    )
    SELECT (payload->>'observation_id')::uuid, (payload->>'job_id')::uuid,
           (payload->>'org_id')::uuid, (payload->>'branch_id')::uuid,
           (payload->>'cutover_at')::timestamptz, payload->>'cutover_revision',
           (payload->>'observed_at')::timestamptz
    FROM submitted_rollback_observation
    ON CONFLICT (observation_id) DO NOTHING
    RETURNING observation_id
)
SELECT EXISTS (SELECT 1 FROM published) AS inserted
\gset
\if :inserted
    INSERT INTO gb_rollback_ledger.surfaces (observation_id, surface, expected_rows, complete)
    SELECT (p.payload->>'observation_id')::uuid, s.surface, s.expected_rows, true
    FROM submitted_rollback_observation p
    CROSS JOIN LATERAL jsonb_to_recordset(p.payload->'surfaces') AS s(surface text, expected_rows bigint);

    INSERT INTO gb_rollback_ledger.versions (
        observation_id, surface, record_key, baseline_digest, current_digest
    )
    SELECT (p.payload->>'observation_id')::uuid, v.surface, v.record_key, v.baseline_digest, v.current_digest
    FROM submitted_rollback_observation p
    CROSS JOIN LATERAL jsonb_to_recordset(p.payload->'versions') AS v(
        surface text, record_key text, baseline_digest text, current_digest text
    );
\endif

-- A retry can complete a one-sided publication. An observation ID may never
-- be reused with changed scope, counts or record versions.
WITH submitted AS (SELECT payload AS p FROM submitted_rollback_observation)
SELECT (
    EXISTS (
        SELECT 1 FROM gb_rollback_ledger.observations o
        WHERE o.observation_id=(p->>'observation_id')::uuid AND o.job_id=(p->>'job_id')::uuid
          AND o.org_id=(p->>'org_id')::uuid AND o.branch_id=(p->>'branch_id')::uuid
          AND o.cutover_at=(p->>'cutover_at')::timestamptz AND o.cutover_revision=p->>'cutover_revision'
          AND o.observed_at=(p->>'observed_at')::timestamptz
    )
    AND p->'surfaces' = COALESCE((
        SELECT jsonb_agg(jsonb_build_object('surface', s.surface, 'expected_rows', s.expected_rows)
                         ORDER BY s.surface COLLATE "C")
        FROM gb_rollback_ledger.surfaces s
        WHERE s.observation_id=(p->>'observation_id')::uuid AND s.complete
    ), '[]'::jsonb)
    AND (SELECT count(*) FROM gb_rollback_ledger.surfaces s
         WHERE s.observation_id=(p->>'observation_id')::uuid) = jsonb_array_length(p->'surfaces')
    AND p->'versions' = COALESCE((
        SELECT jsonb_agg(jsonb_build_object(
            'surface', v.surface, 'record_key', v.record_key,
            'baseline_digest', v.baseline_digest, 'current_digest', v.current_digest)
            ORDER BY v.surface COLLATE "C", v.record_key COLLATE "C")
        FROM gb_rollback_ledger.versions v WHERE v.observation_id=(p->>'observation_id')::uuid
    ), '[]'::jsonb)
) AS matches FROM submitted
\gset
\if :matches
    COMMIT;
\else
    ROLLBACK;
    SELECT 1 / 0;
\endif
"##;

#[derive(Debug)]
enum PubErr {
    Publication(String),
    Input,
}

fn normalize_uuid(raw: &str) -> Result<String, PubErr> {
    let mut text = raw.trim().to_string();
    if text.get(..9).map_or(false, |prefix| prefix.eq_ignore_ascii_case("urn:uuid:")) {
        if let Some(rest) = text.get(9..) {
            text = rest.to_string();
        }
    }
    if text.starts_with('{') && text.ends_with('}') && text.len() >= 2 {
        text = text[1..text.len() - 1].to_string();
    }
    let cleaned: String = text.chars().filter(|c| *c != '-').collect();
    if cleaned.len() != 32 || !cleaned.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(PubErr::Input);
    }
    let lower = cleaned.to_ascii_lowercase();
    if lower.chars().all(|c| c == '0') {
        return Err(PubErr::Input);
    }
    Ok(format!(
        "{}-{}-{}-{}-{}",
        &lower[0..8],
        &lower[8..12],
        &lower[12..16],
        &lower[16..20],
        &lower[20..32]
    ))
}

fn utc_strict(value: &Value) -> Result<Moment, String> {
    let text = value.as_str().ok_or_else(|| "timezone required".to_string())?;
    parse_iso_ts(text, true)
}

fn scoped_job(path: &Path) -> Result<Value, PubErr> {
    let text = fs::read_to_string(path).map_err(|_| PubErr::Input)?;
    let parsed: Value = serde_json::from_str(&text).map_err(|_| PubErr::Input)?;
    let mut job = parsed.as_object().cloned().ok_or(PubErr::Input)?;
    for field in ["job_id", "org_id", "branch_id", "baseline_id", "observation_id"] {
        let value = job.get(field).and_then(Value::as_str).ok_or(PubErr::Input)?;
        let normalized = normalize_uuid(value)?;
        job.insert(field.to_string(), Value::String(normalized));
    }
    if job.get("baseline_id") == job.get("observation_id") {
        return Err(PubErr::Input);
    }
    let revision = job
        .get("cutover_revision")
        .and_then(Value::as_str)
        .ok_or(PubErr::Input)?
        .to_string();
    let revision_len = revision.chars().count();
    if revision_len < 1 || revision_len > 128 || !revision.is_ascii() {
        return Err(PubErr::Input);
    }
    let surfaces = match job.get("surfaces").and_then(Value::as_array) {
        Some(s) if !s.is_empty() => s.clone(),
        _ => return Err(PubErr::Input),
    };
    let mut seen: HashSet<String> = HashSet::new();
    for surface in surfaces.iter() {
        let name = surface.as_str().ok_or(PubErr::Input)?;
        if !seen.insert(name.to_string()) {
            return Err(PubErr::Input);
        }
        if !ROLLBACK_SURFACES.contains(&name) {
            return Err(PubErr::Input);
        }
    }
    let cutover = utc_strict(job.get("cutover_at").unwrap_or(&Value::Null)).map_err(|_| PubErr::Input)?;
    job.insert("cutover_at".to_string(), Value::String(format_iso_utc(cutover, false)));
    Ok(Value::Object(job))
}

fn rollback_valid_digest(value: Option<&Value>) -> bool {
    match value.and_then(Value::as_str) {
        Some(s) => {
            s.len() == 64
                && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        }
        None => false,
    }
}

fn prepare_versions(job: &Value, exported: &Value) -> Result<(Value, Moment), String> {
    let baseline = get_str(job, "baseline_id").ok_or_else(|| "invalid job".to_string())?;
    let current = get_str(job, "observation_id").ok_or_else(|| "invalid job".to_string())?;
    let job_surfaces: Vec<String> = job
        .get("surfaces")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect())
        .unwrap_or_default();
    let mut scope: HashSet<(String, String)> = HashSet::new();
    for capture in [&baseline, &current] {
        for surface in &job_surfaces {
            scope.insert((capture.clone(), surface.clone()));
        }
    }
    let mut counts: HashMap<(String, String), i64> = HashMap::new();
    let mut timestamps: HashMap<String, Moment> = HashMap::new();
    let headers = exported
        .get("headers")
        .and_then(Value::as_array)
        .ok_or_else(|| "invalid or incomplete export headers".to_string())?;
    for header in headers {
        let capture = get_str(header, "capture_id")
            .ok_or_else(|| "invalid or incomplete export headers".to_string())?;
        let surface = get_str(header, "surface")
            .ok_or_else(|| "invalid or incomplete export headers".to_string())?;
        let key = (capture.clone(), surface);
        let count_value = get_or_null(header, "expected_rows");
        let at_value = get_or_null(header, "captured_at");
        let at = utc_strict(&at_value).map_err(|_| "invalid or incomplete export headers".to_string())?;
        let complete_true = matches!(get_field(header, "complete"), Some(Value::Bool(true)));
        let count = int_from_value(&count_value);
        let mut invalid = !scope.contains(&key)
            || counts.contains_key(&key)
            || !complete_true
            || !schema_integer(&count_value, 0)
            || count.map_or(true, |c| c > ROLLBACK_MAX_ROWS as i64);
        if !invalid {
            match timestamps.get(&capture) {
                Some(existing) => {
                    if *existing != at {
                        invalid = true;
                    }
                }
                None => {
                    timestamps.insert(capture.clone(), at);
                }
            }
        }
        if invalid {
            return Err("invalid or incomplete export headers".to_string());
        }
        counts.insert(key, count.unwrap_or(0));
    }
    let complete_scope = counts.len() == scope.len() && scope.iter().all(|k| counts.contains_key(k));
    let mut over_budget = false;
    for capture in [baseline.as_str(), current.as_str()] {
        let mut total: i64 = 0;
        for surface in job_surfaces.iter() {
            if let Some(value) = counts.get(&(capture.to_string(), surface.clone())) {
                total += *value;
            }
        }
        if total > ROLLBACK_MAX_ROWS as i64 {
            over_budget = true;
        }
    }
    if !complete_scope || over_budget {
        return Err("export scope is incomplete or exceeds the record budget".to_string());
    }

    let cutover_at = utc_strict(job.get("cutover_at").unwrap_or(&Value::Null))
        .map_err(|_| "capture timestamps do not bracket cutover".to_string())?;
    let now = now_utc();
    let baseline_at = timestamps
        .get(&baseline)
        .copied()
        .ok_or_else(|| "capture timestamps do not bracket cutover".to_string())?;
    let current_at = timestamps
        .get(&current)
        .copied()
        .ok_or_else(|| "capture timestamps do not bracket cutover".to_string())?;
    if !(baseline_at <= cutover_at && cutover_at <= current_at && current_at <= now) {
        return Err("capture timestamps do not bracket cutover".to_string());
    }
    if now.micros - current_at.micros >= 5 * 60 * 1_000_000 {
        return Err("current capture has expired".to_string());
    }

    let mut snapshots: HashMap<(String, String), HashMap<String, String>> = HashMap::new();
    for key in scope.iter() {
        snapshots.insert(key.clone(), HashMap::new());
    }
    let records = exported
        .get("records")
        .and_then(Value::as_array)
        .ok_or_else(|| "unexpected, duplicate or invalid export record".to_string())?;
    for record in records {
        let capture = get_str(record, "capture_id");
        let surface = get_str(record, "surface");
        let key = match (capture, surface) {
            (Some(c), Some(s)) => (c, s),
            _ => return Err("unexpected, duplicate or invalid export record".to_string()),
        };
        let record_key_value = get_field(record, "record_key");
        let digest_value = get_field(record, "digest");
        if !scope.contains(&key)
            || !rollback_valid_digest(record_key_value)
            || !rollback_valid_digest(digest_value)
        {
            return Err("unexpected, duplicate or invalid export record".to_string());
        }
        let record_key = record_key_value.and_then(Value::as_str).unwrap_or("").to_string();
        let digest = digest_value.and_then(Value::as_str).unwrap_or("").to_string();
        let snapshot = match snapshots.get_mut(&key) {
            Some(s) => s,
            None => return Err("unexpected, duplicate or invalid export record".to_string()),
        };
        let limit = counts.get(&key).copied().unwrap_or(0) as usize;
        if snapshot.contains_key(&record_key) || snapshot.len() >= limit {
            return Err("unexpected, duplicate or invalid export record".to_string());
        }
        snapshot.insert(record_key, digest);
    }
    if scope.iter().any(|key| {
        snapshots
            .get(key)
            .map(|snap| snap.len() as i64 != counts.get(key).copied().unwrap_or(0))
            .unwrap_or(true)
    }) {
        return Err("exports do not match the independently reported record counts".to_string());
    }

    let mut sorted_surfaces = job_surfaces.clone();
    sorted_surfaces.sort();
    let mut surfaces_out: Vec<Value> = Vec::new();
    let mut versions_out: Vec<Value> = Vec::new();
    for surface in sorted_surfaces {
        let old = snapshots
            .get(&(baseline.clone(), surface.clone()))
            .cloned()
            .unwrap_or_default();
        let new = snapshots
            .get(&(current.clone(), surface.clone()))
            .cloned()
            .unwrap_or_default();
        let mut keys: BTreeSet<String> = BTreeSet::new();
        for k in old.keys() {
            keys.insert(k.clone());
        }
        for k in new.keys() {
            keys.insert(k.clone());
        }
        if versions_out.len() + keys.len() > ROLLBACK_MAX_ROWS {
            return Err("observation exceeds the record budget".to_string());
        }
        surfaces_out.push(json!({"surface": surface.clone(), "expected_rows": keys.len()}));
        for key in keys {
            let baseline_digest = match old.get(&key) {
                Some(d) => Value::String(d.clone()),
                None => Value::Null,
            };
            let current_digest = match new.get(&key) {
                Some(d) => Value::String(d.clone()),
                None => Value::Null,
            };
            versions_out.push(json!({
                "surface": surface.clone(),
                "record_key": key,
                "baseline_digest": baseline_digest,
                "current_digest": current_digest,
            }));
        }
    }
    let mut payload = Map::new();
    for name in ["job_id", "org_id", "branch_id", "observation_id", "cutover_at", "cutover_revision"] {
        payload.insert(name.to_string(), get_or_null(job, name));
    }
    payload.insert(
        "observed_at".to_string(),
        Value::String(format_iso_utc(current_at, false)),
    );
    payload.insert("surfaces".to_string(), Value::Array(surfaces_out));
    payload.insert("versions".to_string(), Value::Array(versions_out));
    Ok((Value::Object(payload), baseline_at))
}

fn rollback_psql(service: &str, sql: &str, variables: &[(String, String)]) -> Result<String, PubErr> {
    let envs = vec![
        ("PGSERVICE".to_string(), service.to_string()),
        ("PGCONNECT_TIMEOUT".to_string(), "5".to_string()),
        ("PGCLIENTENCODING".to_string(), "UTF8".to_string()),
    ];
    let mut args: Vec<String> = vec![
        "--no-psqlrc",
        "--no-password",
        "--quiet",
        "--tuples-only",
        "--no-align",
        "--set=ON_ERROR_STOP=1",
    ]
    .into_iter()
    .map(str::to_string)
    .collect();
    for (name, value) in variables {
        args.push("--set".to_string());
        args.push(format!("{}={}", name, value));
    }
    let result = match run_command_timeout(
        "psql",
        &args,
        &envs,
        Some(sql.to_string()),
        Duration::from_secs(75),
    ) {
        Ok(r) => r,
        Err(_) => return Err(PubErr::Input),
    };
    if result.code != 0 {
        return Err(PubErr::Publication(
            "PostgreSQL export or publication rejected".to_string(),
        ));
    }
    Ok(result.stdout)
}

fn read_side(service: &str, side: &str, job: &Value) -> Result<(Value, Moment), PubErr> {
    let names = ["job_id", "org_id", "branch_id", "baseline_id", "observation_id"];
    let mut variables: Vec<(String, String)> = Vec::new();
    for name in names {
        let value = get_str(job, name).ok_or(PubErr::Input)?;
        variables.push((name.to_string(), value));
    }
    variables.push(("side".to_string(), side.to_string()));
    let stdout = rollback_psql(service, EXPORT_SQL, &variables)?;
    let exported: Value = serde_json::from_str(&stdout).map_err(|_| PubErr::Input)?;
    if get_field(&exported, "side").and_then(Value::as_str) != Some(side) {
        return Err(PubErr::Publication(
            "PostgreSQL service is bound to the wrong ledger side".to_string(),
        ));
    }
    prepare_versions(job, &exported).map_err(PubErr::Publication)
}

fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push_str(&format!("{:02x}", *b));
    }
    out
}

fn publish_side(service: &str, payload: &Value) -> Result<(), PubErr> {
    let encoded_json = serde_json::to_string(payload).map_err(|_| PubErr::Input)?;
    let encoded = hex_encode(encoded_json.as_bytes());
    let replacement = format!("convert_from(decode('{}', 'hex'), 'UTF8')::jsonb", encoded);
    let sql = PUBLISH_SQL.replacen("PAYLOAD", &replacement, 1);
    rollback_psql(service, &sql, &[])?;
    Ok(())
}

fn rollback_service_valid(name: &str) -> bool {
    let len = name.len();
    (1..=80).contains(&len)
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
}

fn publish_rollback_run(args: &[String]) -> i32 {
    let mut scope_path: Option<String> = None;
    let mut source_service: Option<String> = None;
    let mut destination_service: Option<String> = None;
    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--source-service" => {
                i += 1;
                match args.get(i) {
                    Some(v) => source_service = Some(v.clone()),
                    None => {
                        eprintln!("error: argument --source-service expected one argument");
                        return 2;
                    }
                }
            }
            "--destination-service" => {
                i += 1;
                match args.get(i) {
                    Some(v) => destination_service = Some(v.clone()),
                    None => {
                        eprintln!("error: argument --destination-service expected one argument");
                        return 2;
                    }
                }
            }
            other if other.starts_with("--") => {
                eprintln!("error: unrecognized arguments: {}", other);
                return 2;
            }
            other => {
                if scope_path.is_none() {
                    scope_path = Some(other.to_string());
                } else {
                    eprintln!("error: unrecognized arguments: {}", other);
                    return 2;
                }
            }
        }
        i += 1;
    }
    let scope_path = match scope_path {
        Some(p) => p,
        None => {
            eprintln!("error: the following arguments are required: scope");
            return 2;
        }
    };
    let (source_service, destination_service) = match (source_service, destination_service) {
        (Some(s), Some(d)) => (s, d),
        _ => {
            eprintln!("error: the following arguments are required: --source-service, --destination-service");
            return 2;
        }
    };
    if source_service == destination_service
        || !rollback_service_valid(&source_service)
        || !rollback_service_valid(&destination_service)
    {
        eprintln!("error: two distinct libpq service names are required");
        return 2;
    }
    let mut stage = "scope validation";
    let outcome = (|| -> Result<(), PubErr> {
        let job = scoped_job(Path::new(&scope_path))?;
        stage = "source export";
        let (source, source_baseline) = read_side(&source_service, "source", &job)?;
        stage = "destination export";
        let (destination, destination_baseline) = read_side(&destination_service, "destination", &job)?;
        stage = "capture alignment";
        if source_baseline != destination_baseline
            || get_field(&source, "observed_at") != get_field(&destination, "observed_at")
        {
            return Err(PubErr::Publication(
                "source and destination captures are not aligned".to_string(),
            ));
        }
        let mut combined: HashSet<(String, String)> = HashSet::new();
        for side in [&source, &destination] {
            if let Some(versions) = get_field(side, "versions").and_then(Value::as_array) {
                for row in versions {
                    let surface = get_str(row, "surface").unwrap_or_default();
                    let record_key = get_str(row, "record_key").unwrap_or_default();
                    combined.insert((surface, record_key));
                }
            }
        }
        if combined.len() > ROLLBACK_MAX_ROWS {
            return Err(PubErr::Publication(
                "the combined observation exceeds the record budget".to_string(),
            ));
        }
        stage = "source publication";
        publish_side(&source_service, &source)?;
        stage = "destination publication";
        publish_side(&destination_service, &destination)?;
        Ok(())
    })();
    match outcome {
        Ok(()) => {
            println!("Published matching source and destination rollback observations.");
            0
        }
        Err(PubErr::Publication(message)) => {
            eprintln!("{}: {}", stage, message);
            1
        }
        Err(PubErr::Input) => {
            eprintln!("{}: invalid input or unavailable PostgreSQL service", stage);
            1
        }
    }
}

// ---------------------------------------------------------------------------
// Subcommands for the shared modules and fixture.
// ---------------------------------------------------------------------------
fn objective_to_json(objective: &Objective) -> Value {
    json!({
        "id": objective.id.clone(),
        "service": objective.service.clone(),
        "endpoint": objective.endpoint.clone(),
        "probe": objective.probe.clone(),
        "healthy": objective.healthy.clone(),
        "degraded": objective.degraded.clone(),
        "rto_minutes": objective.rto_minutes,
        "rpo_minutes": objective.rpo_minutes,
        "rpo_policy": objective.rpo_policy.clone(),
        "runbook": objective.runbook.clone(),
        "rehearsal": objective.rehearsal.clone(),
        "tier": objective.tier,
    })
}

fn recovery_common_run(args: &[String]) -> i32 {
    let mut load_path: Option<String> = None;
    let mut self_test = args.is_empty();
    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--self-test" => self_test = true,
            "--load-objectives" | "--objectives" => {
                i += 1;
                match args.get(i) {
                    Some(v) => {
                        load_path = Some(v.clone());
                        self_test = false;
                    }
                    None => {
                        eprintln!("error: option needs a path");
                        return 2;
                    }
                }
            }
            other => {
                eprintln!("error: unrecognized arguments: {}", other);
                return 2;
            }
        }
        i += 1;
    }
    if let Some(path) = load_path {
        match load_objectives(Path::new(&path)) {
            Ok(objectives) => {
                let values: Vec<Value> = objectives.iter().map(objective_to_json).collect();
                println!("{}", serde_json::to_string_pretty(&values).unwrap_or_default());
                return 0;
            }
            Err(e) => {
                eprintln!("recovery_common: {}", e);
                return 2;
            }
        }
    }
    if self_test {
        let mut checks = 0i64;
        let mut failures: Vec<String> = Vec::new();
        let mut check = |cond: bool, label: &str| {
            checks += 1;
            if !cond {
                failures.push(label.to_string());
            }
        };
        let live = liveness_body("unavailable", Some("vault: sealed"));
        check(get_field(&live, "status").and_then(Value::as_str) == Some("unavailable"), "liveness status");
        check(get_field(&live, "reason").and_then(Value::as_str) == Some("vault: sealed"), "liveness reason");
        let ready = readiness_body(&["cache".to_string()], "ok");
        check(get_field(&ready, "status").and_then(Value::as_str) == Some("degraded"), "readiness degraded");
        check(
            probe_value(&ready, "dependencies.postgres.status") == "ok",
            "probe dependency status",
        );
        let ops = parse_ops_services(&ops_services_html(&["cache".to_string()]));
        check(ops.get("cache").map(String::as_str) == Some("unhealthy"), "ops rows unhealthy");
        check(ops.get("api").map(String::as_str) == Some("healthy"), "ops rows healthy");
        let headings_set = headings("## Mitigation — disk\n## Verification\n");
        check(headings_set.contains("mitigation") && headings_set.contains("verification"), "headings");
        let clock = FakeClock::new();
        clock.advance(15_000);
        check(clock.now() == 15_000, "fake clock advances");
        let objective = Objective {
            id: "check".to_string(),
            service: "botserver".to_string(),
            endpoint: "/api/ready".to_string(),
            probe: "status".to_string(),
            healthy: vec!["ok".to_string()],
            degraded: vec!["degraded".to_string()],
            rto_minutes: 5,
            rpo_minutes: 0,
            rpo_policy: "not_applicable".to_string(),
            runbook: String::new(),
            rehearsal: String::new(),
            tier: 2,
        };
        let verdict = classify(
            &objective,
            &Observation {
                path: "/api/ready".to_string(),
                status: 200,
                body: "{}".to_string(),
                elapsed_ms: 1.0,
                error: String::new(),
                json: json!({"status": "ok"}),
            },
        );
        check(verdict.state == HEALTHY, "classify healthy");
        if failures.is_empty() {
            println!("recovery_common self-test: ok ({} checks)", checks);
            0
        } else {
            for failure in failures.iter() {
                eprintln!("FAIL: {}", failure);
            }
            1
        }
    } else {
        0
    }
}

fn recovery_contract_run(args: &[String]) -> i32 {
    let mut objectives_path = default_objectives_path().display().to_string();
    let mut root = repo_root();
    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--objectives" => {
                i += 1;
                match args.get(i) {
                    Some(v) => objectives_path = v.clone(),
                    None => {
                        eprintln!("error: --objectives needs a path");
                        return 2;
                    }
                }
            }
            "--root" => {
                i += 1;
                match args.get(i) {
                    Some(v) => root = PathBuf::from(v),
                    None => {
                        eprintln!("error: --root needs a path");
                        return 2;
                    }
                }
            }
            other => {
                eprintln!("error: unrecognized arguments: {}", other);
                return 2;
            }
        }
        i += 1;
    }
    let objectives = match load_objectives(Path::new(&objectives_path)) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("recovery_contract: {}", e);
            return 2;
        }
    };
    let problems = validate_contract(&objectives, &root);
    if problems.is_empty() {
        println!("recovery contract: PASS");
        0
    } else {
        for problem in problems.iter() {
            eprintln!("DRIFT {}", problem);
        }
        println!("recovery contract: FAIL ({} problem(s))", problems.len());
        1
    }
}

fn parse_two_files(args: &[String], primary: &str, secondary: &str) -> Result<(String, String), i32> {
    let mut first: Option<String> = None;
    let mut second: Option<String> = None;
    let mut i = 0usize;
    while i < args.len() {
        let arg = args[i].as_str();
        if arg == primary || arg == secondary {
            i += 1;
            match args.get(i) {
                Some(v) => {
                    if arg == primary {
                        first = Some(v.clone());
                    } else {
                        second = Some(v.clone());
                    }
                }
                None => {
                    eprintln!("error: {} needs a path", arg);
                    return Err(2);
                }
            }
        } else {
            eprintln!("error: unrecognized arguments: {}", arg);
            return Err(2);
        }
        i += 1;
    }
    match (first, second) {
        (Some(a), Some(b)) => Ok((a, b)),
        _ => {
            eprintln!("error: --objectives and --exercise are required");
            Err(2)
        }
    }
}

fn recovery_exercise_eval_run(args: &[String]) -> i32 {
    if args.iter().any(|a| a == "--self-test") {
        return recovery_exercise_self_test();
    }
    let (objectives_path, exercise_path) = match parse_two_files(args, "--objectives", "--exercise") {
        Ok(v) => v,
        Err(code) => return code,
    };
    let objectives = match load_json_file(&objectives_path, "objectives") {
        Ok(v) => v,
        Err(e) => {
            eprintln!("error: {}", e);
            return 2;
        }
    };
    let exercise = match load_json_file(&exercise_path, "exercise") {
        Ok(v) => v,
        Err(e) => {
            eprintln!("error: {}", e);
            return 2;
        }
    };
    let result = evaluate(&objectives, &exercise);
    println!("{}", serde_json::to_string_pretty(&result).unwrap_or_default());
    if failures_contain(&result, "") && get_field(&result, "failures").and_then(Value::as_array).map_or(false, |a| !a.is_empty()) {
        1
    } else {
        0
    }
}

fn recovery_exercise_report_run(args: &[String]) -> i32 {
    let (objectives_path, exercise_path) = match parse_two_files(args, "--objectives", "--exercise") {
        Ok(v) => v,
        Err(code) => return code,
    };
    let objectives = match load_json_file(&objectives_path, "objectives") {
        Ok(v) => v,
        Err(e) => {
            eprintln!("error: {}", e);
            return 2;
        }
    };
    let exercise = match load_json_file(&exercise_path, "exercise") {
        Ok(v) => v,
        Err(e) => {
            eprintln!("error: {}", e);
            return 2;
        }
    };
    let result = evaluate(&objectives, &exercise);
    print!("{}", render_report(&objectives, &exercise, &result));
    if get_field(&result, "failures").and_then(Value::as_array).map_or(false, |a| !a.is_empty()) {
        1
    } else {
        0
    }
}

fn recovery_exercise_schema_run(args: &[String]) -> i32 {
    let mut template: Option<String> = None;
    let mut objectives_path: Option<String> = None;
    let mut self_test = false;
    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--template" => {
                i += 1;
                match args.get(i) {
                    Some(v) => template = Some(v.clone()),
                    None => {
                        eprintln!("error: --template needs a value");
                        return 2;
                    }
                }
            }
            "--objectives" => {
                i += 1;
                match args.get(i) {
                    Some(v) => objectives_path = Some(v.clone()),
                    None => {
                        eprintln!("error: --objectives needs a path");
                        return 2;
                    }
                }
            }
            "--self-test" => self_test = true,
            other => {
                eprintln!("error: unrecognized arguments: {}", other);
                return 2;
            }
        }
        i += 1;
    }
    if let Some(name) = template {
        match name.as_str() {
            "objectives" => {
                println!("{}", serde_json::to_string_pretty(&objectives_template()).unwrap_or_default());
                return 0;
            }
            "exercise" => {
                println!("{}", serde_json::to_string_pretty(&exercise_template()).unwrap_or_default());
                return 0;
            }
            _ => {
                eprintln!("error: argument --template: invalid choice: '{}'", name);
                return 2;
            }
        }
    }
    if self_test {
        let obj = objectives_template();
        let exercise = exercise_template();
        let serde_ok = serde_json::to_string(&obj).is_ok() && serde_json::to_string(&exercise).is_ok();
        println!(
            "recovery_exercise_schema self-test: {}",
            if serde_ok { "ok" } else { "FAIL" }
        );
        return if serde_ok { 0 } else { 1 };
    }
    if let Some(path) = objectives_path {
        let objectives = match load_json_file(&path, "objectives") {
            Ok(v) => v,
            Err(e) => {
                eprintln!("error: {}", e);
                return 2;
            }
        };
        let findings = objective_findings(&objectives);
        for finding in findings.iter() {
            eprintln!("MISMATCH: {}", finding);
        }
        println!(
            "recovery exercise objectives: {}",
            if findings.is_empty() {
                "PASS (approved, owned, measurable and dependencies named)".to_string()
            } else {
                format!("FAIL ({} finding(s))", findings.len())
            }
        );
        return if findings.is_empty() { 0 } else { 1 };
    }
    eprintln!("error: use --template, --objectives or --self-test");
    2
}

fn recovery_exercise_timeline_selftest_run(args: &[String]) -> i32 {
    if args.is_empty() {
        return recovery_exercise_self_test();
    }
    let (objectives_path, exercise_path) = match parse_two_files(args, "--objectives", "--exercise") {
        Ok(v) => v,
        Err(code) => return code,
    };
    let objectives = match load_json_file(&objectives_path, "objectives") {
        Ok(v) => v,
        Err(e) => {
            eprintln!("error: {}", e);
            return 2;
        }
    };
    let exercise = match load_json_file(&exercise_path, "exercise") {
        Ok(v) => v,
        Err(e) => {
            eprintln!("error: {}", e);
            return 2;
        }
    };
    let mut checks = 0i64;
    let mut failed = 0i64;
    let mut check = |condition: bool, label: &str| {
        checks += 1;
        if !condition {
            failed += 1;
            eprintln!("self-test FAIL: {}", label);
        }
    };
    timeline_self_test(&objectives, &exercise, &mut check);
    println!("timeline self-test: {}/{} checks passed", checks - failed, checks);
    if failed == 0 { 0 } else { 1 }
}

fn recovery_fixture_self_test() -> i32 {
    let fixture = match HealthFixture::new() {
        Ok(f) => f,
        Err(e) => {
            eprintln!("recovery_fixture self-test: cannot start fixture: {}", e);
            return 1;
        }
    };
    let mut checks = 0i64;
    let mut failures: Vec<String> = Vec::new();
    let mut check = |cond: bool, label: &str| {
        checks += 1;
        if !cond {
            failures.push(label.to_string());
        }
    };
    let liveness = http_get(&fixture.base_url(), "/api/health", None, 2.0);
    let readiness = http_get(&fixture.base_url(), "/api/ready", None, 2.0);
    let ops = http_get(&fixture.base_url(), "/api/ops/services/health", None, 2.0);
    check(liveness.status == 200, "liveness status");
    check(get_field(&liveness.json, "status").and_then(Value::as_str) == Some("ok"), "liveness json");
    check(readiness.status == 200, "readiness status");
    check(
        probe_value(&readiness.json, "dependencies.postgres.status") == "ok",
        "readiness dependency",
    );
    check(ops.status == 200 && ops.body.contains("data-service=\"database\""), "ops rows");
    fixture.fail_vault("sealed");
    let failed_live = http_get(&fixture.base_url(), "/api/health", None, 2.0);
    let failed_ready = http_get(&fixture.base_url(), "/api/ready", None, 2.0);
    check(failed_live.status == 503, "vault liveness 503");
    check(
        get_field(&failed_live.json, "reason").and_then(Value::as_str) == Some("vault: sealed"),
        "vault liveness reason",
    );
    let has_vault_failing = get_field(&failed_ready.json, "failing")
        .and_then(Value::as_array)
        .map_or(false, |a| a.iter().any(|v| v.as_str() == Some("vault")));
    check(has_vault_failing, "vault readiness failing");
    fixture.healthy();
    let not_found = http_get(&fixture.base_url(), "/missing", None, 2.0);
    check(not_found.status == 404, "unknown path 404");
    check(fixture.requests().iter().any(|r| r == "/api/ready"), "requests recorded");
    if failures.is_empty() {
        println!("recovery_fixture self-test: ok ({} checks)", checks);
        0
    } else {
        for failure in failures.iter() {
            eprintln!("FAIL: {}", failure);
        }
        1
    }
}

fn recovery_fixture_run(args: &[String]) -> i32 {
    for arg in args {
        if arg != "--self-test" {
            eprintln!("error: unrecognized arguments: {}", arg);
            return 2;
        }
    }
    recovery_fixture_self_test()
}

fn usage() {
    eprintln!("usage: recovery-tools <subcommand> [options]");
    eprintln!("subcommands: recovery_common, recovery_contract, recovery_exercise,");
    eprintln!("  recovery_exercise_eval, recovery_exercise_report, recovery_exercise_schema,");
    eprintln!("  recovery_exercise_timeline_selftest, recovery_fixture, recovery_objectives,");
    eprintln!("  restore_drill_checks, restore_drill_credentials, publish_rollback_ledgers");
}

fn run_cli() -> i32 {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        usage();
        return 2;
    }
    let command = args[0].replace('-', "_");
    let rest = &args[1..];
    match command.as_str() {
        "recovery_common" => recovery_common_run(rest),
        "recovery_contract" => recovery_contract_run(rest),
        "recovery_exercise" => {
            let mut out = std::io::stdout();
            let mut err = std::io::stderr();
            recovery_exercise_run(rest, &mut out, &mut err)
        }
        "recovery_exercise_eval" => recovery_exercise_eval_run(rest),
        "recovery_exercise_report" => recovery_exercise_report_run(rest),
        "recovery_exercise_schema" => recovery_exercise_schema_run(rest),
        "recovery_exercise_timeline_selftest" => recovery_exercise_timeline_selftest_run(rest),
        "recovery_fixture" => recovery_fixture_run(rest),
        "recovery_objectives" => recovery_objectives_run(rest),
        "restore_drill_checks" => restore_checks_run(rest),
        "restore_drill_credentials" => restore_credentials_run(rest),
        "publish_rollback_ledgers" => publish_rollback_run(rest),
        other => {
            eprintln!("error: unknown subcommand '{}'", other);
            usage();
            2
        }
    }
}

fn main() {
    let code = run_cli();
    std::process::exit(code);
}

// ---------------------------------------------------------------------------
// Rust tests ported from scripts/tests/test_recovery_checklists.py and
// scripts/tests/test_publish_rollback_ledgers.py (recovery portions; the
// incident_contract/incident_model tests belong to their own cluster).
// ---------------------------------------------------------------------------
#[cfg(test)]
mod tests {
    use super::*;

    fn objectives_map() -> HashMap<String, Objective> {
        let mut map = HashMap::new();
        if let Ok(objectives) = load_objectives(&default_objectives_path()) {
            for objective in objectives {
                map.insert(objective.id.clone(), objective);
            }
        }
        map
    }

    #[test]
    fn objectives_cover_every_dependency() {
        let objectives = objectives_map();
        assert!(objectives.len() >= 6);
        for name in ["database", "cache", "drive", "llm", "vault", "readiness"] {
            assert!(objectives.contains_key(name), "missing objective {}", name);
        }
    }

    #[test]
    fn contract_matches_the_rust_sources() {
        let objectives = match load_objectives(&default_objectives_path()) {
            Ok(list) => list,
            Err(e) => {
                assert!(false, "load objectives failed: {}", e);
                return;
            }
        };
        let problems = validate_contract(&objectives, &repo_root());
        assert_eq!(problems, Vec::<String>::new());
    }

    #[test]
    fn fixture_serves_the_production_shape() {
        let fixture = match HealthFixture::new() {
            Ok(f) => f,
            Err(e) => {
                assert!(false, "fixture failed to start: {}", e);
                return;
            }
        };
        let liveness = http_get(&fixture.base_url(), "/api/health", None, 2.0);
        let readiness = http_get(&fixture.base_url(), "/api/ready", None, 2.0);
        let ops = http_get(&fixture.base_url(), "/api/ops/services/health", None, 2.0);
        assert_eq!(liveness.status, 200);
        assert_eq!(get_field(&liveness.json, "status").and_then(Value::as_str), Some("ok"));
        assert_eq!(readiness.status, 200);
        assert_eq!(
            get_field(&readiness.json, "dependencies")
                .and_then(|d| get_field(d, "postgres"))
                .and_then(|p| get_field(p, "status"))
                .and_then(Value::as_str),
            Some("ok")
        );
        assert!(ops.body.contains("data-service=\"database\""));
    }

    #[test]
    fn sealed_vault_fails_the_objective() {
        let objectives = objectives_map();
        let fixture = match HealthFixture::new() {
            Ok(f) => f,
            Err(e) => {
                assert!(false, "fixture failed to start: {}", e);
                return;
            }
        };
        fixture.fail_vault("sealed");
        let liveness = http_get(&fixture.base_url(), "/api/health", None, 2.0);
        let readiness = http_get(&fixture.base_url(), "/api/ready", None, 2.0);
        assert_eq!(liveness.status, 503);
        assert_eq!(get_field(&liveness.json, "reason").and_then(Value::as_str), Some("vault: sealed"));
        let failing_has_vault = get_field(&readiness.json, "failing")
            .and_then(Value::as_array)
            .map_or(false, |a| a.iter().any(|v| v.as_str() == Some("vault")));
        assert!(failing_has_vault);
        if let Some(vault) = objectives.get("vault") {
            let verdict = classify(vault, &readiness);
            assert_eq!(verdict.state, FAILED);
        } else {
            assert!(false, "vault objective missing");
        }
    }

    #[test]
    fn healthy_readiness_passes() {
        let objectives = objectives_map();
        let fixture = match HealthFixture::new() {
            Ok(f) => f,
            Err(e) => {
                assert!(false, "fixture failed to start: {}", e);
                return;
            }
        };
        let readiness = http_get(&fixture.base_url(), "/api/ready", None, 2.0);
        if let Some(database) = objectives.get("database") {
            let verdict = classify(database, &readiness);
            assert_eq!(verdict.state, HEALTHY);
        } else {
            assert!(false, "database objective missing");
        }
    }

    #[test]
    fn recovery_exercise_self_test_passes() {
        assert_eq!(recovery_exercise_self_test(), 0);
    }

    fn rollback_fixture() -> (Value, Value) {
        let cutover = Moment { micros: now_utc().micros - 10_000_000 };
        let before = Moment { micros: cutover.micros - 2_000_000 };
        let after = Moment { micros: cutover.micros + 2_000_000 };
        let job = json!({
            "job_id": "job",
            "org_id": "organization",
            "branch_id": "branch",
            "cutover_revision": "approved-revision",
            "cutover_at": format_iso_utc(cutover, false),
            "baseline_id": "before",
            "observation_id": "after",
            "surfaces": ["contacts"],
        });
        let frames = json!({
            "headers": [
                {
                    "capture_id": "before",
                    "surface": "contacts",
                    "captured_at": format_iso_utc(before, false),
                    "expected_rows": 2,
                    "complete": true,
                },
                {
                    "capture_id": "after",
                    "surface": "contacts",
                    "captured_at": format_iso_utc(after, false),
                    "expected_rows": 2,
                    "complete": true,
                }
            ],
            "records": [
                {"capture_id": "before", "surface": "contacts", "record_key": "1".repeat(64), "digest": "a".repeat(64)},
                {"capture_id": "before", "surface": "contacts", "record_key": "2".repeat(64), "digest": "b".repeat(64)},
                {"capture_id": "after", "surface": "contacts", "record_key": "2".repeat(64), "digest": "c".repeat(64)},
                {"capture_id": "after", "surface": "contacts", "record_key": "3".repeat(64), "digest": "d".repeat(64)},
            ]
        });
        (job, frames)
    }

    #[test]
    fn rollback_versions_preserve_deleted_and_added_keys() {
        let (job, export) = rollback_fixture();
        let (payload, _) = match prepare_versions(&job, &export) {
            Ok(v) => v,
            Err(e) => {
                assert!(false, "prepare_versions failed: {}", e);
                return;
            }
        };
        let expected_surfaces = json!([{"surface": "contacts", "expected_rows": 3}]);
        assert_eq!(get_field(&payload, "surfaces"), Some(&expected_surfaces));
        let mut pairs: Vec<(Value, Value)> = Vec::new();
        if let Some(versions) = get_field(&payload, "versions").and_then(Value::as_array) {
            for row in versions {
                pairs.push((get_or_null(row, "baseline_digest"), get_or_null(row, "current_digest")));
            }
        }
        let expected = vec![
            (Value::String("a".repeat(64)), Value::Null),
            (Value::String("b".repeat(64)), Value::String("c".repeat(64))),
            (Value::Null, Value::String("d".repeat(64))),
        ];
        assert_eq!(pairs, expected);
    }

    #[test]
    fn rollback_incomplete_or_duplicate_export_cannot_be_published() {
        for change in ["missing row", "duplicate row", "incomplete surface"] {
            let (job, mut export) = rollback_fixture();
            match change {
                "missing row" => {
                    if let Some(records) = export.get_mut("records").and_then(Value::as_array_mut) {
                        records.pop();
                    }
                }
                "duplicate row" => {
                    if let Some(records) = export.get_mut("records").and_then(Value::as_array_mut) {
                        if records.len() >= 2 {
                            let last = records.len() - 1;
                            let previous = records.get(last - 1).cloned().unwrap_or(Value::Null);
                            if let Some(slot) = records.get_mut(last) {
                                *slot = previous;
                            }
                        }
                    }
                }
                _ => {
                    if let Some(headers) = export.get_mut("headers").and_then(Value::as_array_mut) {
                        if let Some(header) = headers.get_mut(1) {
                            set_key(header, "complete", json!(false));
                        }
                    }
                }
            }
            assert!(
                prepare_versions(&job, &export).is_err(),
                "change {} should have been rejected",
                change
            );
        }
    }

    #[test]
    fn rollback_capture_from_another_surface_is_rejected() {
        let (job, mut export) = rollback_fixture();
        if let Some(record) = export
            .get_mut("records")
            .and_then(Value::as_array_mut)
            .and_then(|a| a.get_mut(0))
        {
            set_key(record, "surface", json!("mail"));
        }
        assert!(prepare_versions(&job, &export).is_err());
    }

    #[test]
    fn restore_drill_self_test_passes() {
        assert_eq!(restore_fixture_self_test(), 0);
    }

    fn objective_pair() -> (Objective, Objective) {
        let map = objectives_map();
        let database = match map.get("database") {
            Some(objective) => objective.clone(),
            None => panic!("database objective missing"),
        };
        let drive = match map.get("drive") {
            Some(objective) => objective.clone(),
            None => panic!("drive objective missing"),
        };
        (database, drive)
    }

    fn evaluate_live_fixture(
        fixture: &HealthFixture,
        objectives: &[Objective],
        backups: &HashMap<String, BackupObservation>,
    ) -> (Vec<ObjectiveResult>, ReportSummary, Value, String, i32) {
        let clock = FakeClock::new();
        let results = run_drill(
            objectives,
            |objective| http_get(&fixture.base_url(), &objective.endpoint, None, 2.0),
            || clock.now(),
            || {},
            |_objective| {},
            backups,
            None,
        );
        let requested_ids: Vec<String> = objectives.iter().map(|o| o.id.clone()).collect();
        let problems: Vec<String> = Vec::new();
        let skipped: BTreeMap<String, String> = BTreeMap::new();
        let summary = build_report_summary(&requested_ids, &results, &skipped, &problems, false);
        let report = report_to_json(&summary, &results, &problems);
        let text = render_text_results(&results, &problems, &summary);
        let exit = objectives_exit_code(&problems, &summary);
        (results, summary, report, text, exit)
    }

    fn assert_text_json_exit_agree(
        summary: &ReportSummary,
        report: &Value,
        text: &str,
        exit: i32,
    ) {
        assert_eq!(report["assessment"].as_str(), Some(summary.assessment.as_str()));
        assert_eq!(report["complete"].as_bool(), Some(summary.complete));
        assert_eq!(
            report["all_objectives_passed"].as_bool(),
            Some(summary.all_objectives_passed)
        );
        assert_eq!(
            report["requested"]["count"].as_u64(),
            Some(summary.requested_ids.len() as u64)
        );
        assert_eq!(
            report["evaluated"]["count"].as_u64(),
            Some(summary.evaluated_ids.len() as u64)
        );
        assert_eq!(
            report["skipped"]["count"].as_u64(),
            Some(summary.skipped_ids.len() as u64)
        );
        assert_eq!(
            report["incomplete"]["count"].as_u64(),
            Some(summary.incomplete_ids.len() as u64)
        );
        if summary.contract_only {
            assert_eq!(exit, 0);
            assert!(text.contains("contract ok"));
        } else if summary.assessment == "ok" {
            assert_eq!(exit, 0);
            assert!(text.contains("RESULT: ok"));
        } else if summary.assessment == "incomplete" {
            assert_eq!(exit, 1);
            assert!(text.contains("RESULT: INCOMPLETE"));
        } else {
            assert_eq!(exit, 1);
            assert!(text.contains("RESULT: FAILED"));
        }
        assert!(text.contains(&format!("REQUESTED: {}", summary.requested_ids.len())));
        assert!(text.contains(&format!("EVALUATED: {}", summary.evaluated_ids.len())));
        assert!(text.contains(&format!("SKIPPED: {}", summary.skipped_ids.len())));
        assert!(text.contains(&format!("INCOMPLETE: {}", summary.incomplete_ids.len())));
    }

    #[test]
    fn recovery_objectives_missing_backup_evidence_is_incomplete_not_pass() {
        let fixture = match HealthFixture::new() {
            Ok(fixture) => fixture,
            Err(error) => {
                assert!(false, "fixture failed to start: {}", error);
                return;
            }
        };
        fixture.healthy();
        let (database, drive) = objective_pair();
        let (results, summary, report, text, exit) =
            evaluate_live_fixture(&fixture, &[database, drive], &HashMap::new());
        assert_eq!(summary.health_ok, Some(true));
        assert_eq!(summary.assessment, "incomplete");
        assert!(!summary.complete);
        assert!(!summary.all_objectives_passed);
        assert_eq!(
            summary.incomplete_ids,
            vec!["database".to_string(), "drive".to_string()]
        );
        assert_eq!(results.len(), 2);
        for result in &results {
            assert_eq!(result.health_status, "healthy");
            assert_eq!(result.recovery_time_status, "met");
            assert_eq!(result.backup_freshness_status, "missing");
            assert_eq!(result.rpo_ok, None);
            assert_eq!(result.completeness_status, "incomplete");
            assert!(!result.passes);
        }
        assert!(text.contains("HEALTH CHECK: PASS"));
        assert!(text.contains("backup_freshness=missing"));
        assert!(!text.contains("backup_freshness=n/a"));
        assert!(text.contains("RESULT: INCOMPLETE"));
        assert_eq!(report["health_ok"].as_bool(), Some(true));
        assert_eq!(report["incomplete"]["count"].as_u64(), Some(2));
        assert_eq!(report["all_objectives_passed"].as_bool(), Some(false));
        assert_eq!(report["results"][0]["backup_freshness"]["status"].as_str(), Some("missing"));
        assert_text_json_exit_agree(&summary, &report, &text, exit);
    }

    #[test]
    fn recovery_objectives_per_store_freshness_boundaries_and_breaches() {
        let fixture = match HealthFixture::new() {
            Ok(fixture) => fixture,
            Err(error) => {
                assert!(false, "fixture failed to start: {}", error);
                return;
            }
        };
        fixture.healthy();
        let (database, drive) = objective_pair();
        let cases: [(i64, i64, &str, &str, &str, Vec<&str>); 3] = [
            (5, 15, "met", "met", "ok", Vec::<&str>::new()),
            (6, 14, "breached", "met", "failed", vec!["database"]),
            (4, 16, "met", "breached", "failed", vec!["drive"]),
        ];
        for (database_age, drive_age, database_status, drive_status, assessment, failed_ids) in cases {
            let backups = synthetic_backup_map(&[("database", database_age), ("drive", drive_age)]);
            let (results, summary, report, text, exit) = evaluate_live_fixture(
                &fixture,
                &[database.clone(), drive.clone()],
                &backups,
            );
            let database_result = match results.iter().find(|result| result.objective == "database") {
                Some(result) => result,
                None => panic!("database result missing"),
            };
            let drive_result = match results.iter().find(|result| result.objective == "drive") {
                Some(result) => result,
                None => panic!("drive result missing"),
            };
            assert_eq!(database_result.backup_freshness_status, database_status);
            assert_eq!(drive_result.backup_freshness_status, drive_status);
            assert_eq!(summary.assessment, assessment);
            assert_eq!(summary.failed_ids.len(), failed_ids.len());
            for failed in failed_ids {
                assert!(summary.failed_ids.contains(&failed.to_string()));
                assert!(text.contains(failed));
            }
            if assessment == "ok" {
                assert!(summary.complete);
                assert!(summary.all_objectives_passed);
                assert!(database_result.passes && drive_result.passes);
                assert_eq!(summary.health_ok, Some(true));
            } else {
                assert!(!summary.all_objectives_passed);
            }
            assert_text_json_exit_agree(&summary, &report, &text, exit);
        }
    }

    #[test]
    fn recovery_objectives_never_borrow_one_store_age_for_another() {
        let fixture = match HealthFixture::new() {
            Ok(fixture) => fixture,
            Err(error) => {
                assert!(false, "fixture failed to start: {}", error);
                return;
            }
        };
        fixture.healthy();
        let (database, drive) = objective_pair();
        let backups = synthetic_backup_map(&[("drive", 1)]);
        let (results, summary, report, text, exit) =
            evaluate_live_fixture(&fixture, &[database, drive], &backups);
        let database_result = match results.iter().find(|result| result.objective == "database") {
            Some(result) => result,
            None => panic!("database result missing"),
        };
        let drive_result = match results.iter().find(|result| result.objective == "drive") {
            Some(result) => result,
            None => panic!("drive result missing"),
        };
        assert_eq!(database_result.backup_freshness_status, "missing");
        assert!(!database_result.passes);
        assert_eq!(drive_result.backup_freshness_status, "met");
        assert!(drive_result.passes);
        assert_eq!(summary.assessment, "incomplete");
        assert_eq!(summary.incomplete_ids, vec!["database".to_string()]);
        assert_eq!(report["incomplete"]["ids"][0].as_str(), Some("database"));
        assert_text_json_exit_agree(&summary, &report, &text, exit);
    }

    #[test]
    fn recovery_objectives_requested_skipped_is_counted_with_reason() {
        let fixture = match HealthFixture::new() {
            Ok(fixture) => fixture,
            Err(error) => {
                assert!(false, "fixture failed to start: {}", error);
                return;
            }
        };
        fixture.healthy();
        let database = objective_pair().0;
        let backups = synthetic_backup_map(&[("database", 5), ("drive", 1)]);
        let clock = FakeClock::new();
        let results = run_drill(
            &[database],
            |objective| http_get(&fixture.base_url(), &objective.endpoint, None, 2.0),
            || clock.now(),
            || {},
            |_objective| {},
            &backups,
            None,
        );
        let requested_ids = vec!["database".to_string(), "drive".to_string()];
        let mut skipped: BTreeMap<String, String> = BTreeMap::new();
        skipped.insert(
            "drive".to_string(),
            "no --token/GB_TOKEN; authenticated endpoint skipped".to_string(),
        );
        let problems: Vec<String> = Vec::new();
        let summary =
            build_report_summary(&requested_ids, &results, &skipped, &problems, false);
        let report = report_to_json(&summary, &results, &problems);
        let text = render_text_results(&results, &problems, &summary);
        let exit = objectives_exit_code(&problems, &summary);
        assert_eq!(summary.requested_ids.len(), 2);
        assert_eq!(summary.evaluated_ids, vec!["database".to_string()]);
        assert_eq!(summary.skipped_ids, vec!["drive".to_string()]);
        assert_eq!(summary.incomplete_ids, vec!["drive".to_string()]);
        assert_eq!(summary.assessment, "incomplete");
        assert!(text.contains("SKIPPED: 1 [drive]"));
        assert!(text.contains("no --token/GB_TOKEN; authenticated endpoint skipped"));
        assert!(text.contains("REQUESTED: 2 [database, drive]"));
        assert_eq!(report["requested"]["count"].as_u64(), Some(2));
        assert_eq!(report["evaluated"]["count"].as_u64(), Some(1));
        assert_eq!(report["skipped"]["count"].as_u64(), Some(1));
        assert!(report["skipped"]["reasons"]["drive"].is_string());
        assert_text_json_exit_agree(&summary, &report, &text, exit);
    }

    #[test]
    fn recovery_objectives_input_errors_are_deterministic() {
        let map = objectives_map();
        let objectives: Vec<Objective> = map.into_iter().map(|(_, objective)| objective).collect();
        let selected = vec!["database".to_string(), "drive".to_string()];
        let now = match parse_iso_ts("2026-12-16T12:00:00Z", true) {
            Ok(moment) => moment,
            Err(error) => {
                assert!(false, "fixed timestamp invalid: {}", error);
                return;
            }
        };
        let empty = || BackupInputs {
            scalar: None,
            ages: Vec::new(),
            observed: Vec::new(),
            metadata: None,
        };

        let mut scalar_multi = empty();
        scalar_multi.scalar = Some(5);
        assert!(resolve_backup_evidence(&objectives, &selected, &scalar_multi, now)
            .err()
            .map_or(false, |error| error.contains("ambiguous")));

        let database_only = vec!["database".to_string()];
        let scalar_single = match resolve_backup_evidence(&objectives, &database_only, &scalar_multi, now) {
            Ok(evidence) => evidence,
            Err(error) => {
                assert!(false, "single-target scalar should resolve: {}", error);
                return;
            }
        };
        assert_eq!(scalar_single.get("database").map(|obs| obs.age_minutes), Some(5));
        assert_eq!(
            scalar_single.get("database").map(|obs| obs.source.as_str()),
            Some("scalar")
        );

        for invalid in ["-1", "abc", "5.5", ""] {
            let mut inputs = empty();
            inputs.ages.push(("database".to_string(), invalid.to_string()));
            assert!(
                resolve_backup_evidence(&objectives, &selected, &inputs, now).is_err(),
                "invalid age {} must be rejected",
                invalid
            );
        }

        let mut duplicate = empty();
        duplicate.ages.push(("database".to_string(), "5".to_string()));
        duplicate.ages.push(("database".to_string(), "5".to_string()));
        assert!(resolve_backup_evidence(&objectives, &selected, &duplicate, now)
            .err()
            .map_or(false, |error| error.contains("duplicate")));

        let mut conflicting = empty();
        conflicting.ages.push(("database".to_string(), "5".to_string()));
        conflicting
            .observed
            .push(("database".to_string(), "2026-12-16T11:55:00Z".to_string()));
        assert!(resolve_backup_evidence(&objectives, &selected, &conflicting, now).is_err());

        let mut unknown = empty();
        unknown.metadata = Some(json!({"unknown_store": 5}));
        assert!(resolve_backup_evidence(&objectives, &selected, &unknown, now)
            .err()
            .map_or(false, |error| error.contains("unknown objective id")));

        let mut cache_evidence = empty();
        cache_evidence.metadata = Some(json!({"cache": 5}));
        assert!(resolve_backup_evidence(&objectives, &selected, &cache_evidence, now).is_err());

        let mut future = empty();
        future.observed.push((
            "database".to_string(),
            "2026-12-16T12:01:00Z".to_string(),
        ));
        assert!(resolve_backup_evidence(&objectives, &selected, &future, now)
            .err()
            .map_or(false, |error| error.contains("future")));

        let mut metadata_conflict = empty();
        metadata_conflict.metadata = Some(json!({
            "database": {"age_minutes": 5, "observed_at": "2026-12-16T11:55:00Z"}
        }));
        assert!(resolve_backup_evidence(&objectives, &selected, &metadata_conflict, now).is_err());

        let mut metadata_unknown_field = empty();
        metadata_unknown_field.metadata = Some(json!({
            "database": {"age_minutes": 5, "backup_path": "/private/dump"}
        }));
        assert!(resolve_backup_evidence(&objectives, &selected, &metadata_unknown_field, now).is_err());

        let mut metadata_bad_age = empty();
        metadata_bad_age.metadata = Some(json!({"database": {"age_minutes": -1}}));
        assert!(resolve_backup_evidence(&objectives, &selected, &metadata_bad_age, now).is_err());
        metadata_bad_age.metadata = Some(json!({"database": {"age_minutes": 5.5}}));
        assert!(resolve_backup_evidence(&objectives, &selected, &metadata_bad_age, now).is_err());

        let mut metadata_timestamp = empty();
        metadata_timestamp.metadata = Some(json!({
            "database": {"observed_at": "2026-12-16T11:55:00Z"},
            "drive": {"observed_at": "2026-12-16T11:45:00Z"}
        }));
        let resolved = match resolve_backup_evidence(&objectives, &selected, &metadata_timestamp, now) {
            Ok(evidence) => evidence,
            Err(error) => {
                assert!(false, "valid timestamp metadata should resolve: {}", error);
                return;
            }
        };
        assert_eq!(resolved.get("database").map(|obs| obs.age_minutes), Some(5));
        assert_eq!(resolved.get("drive").map(|obs| obs.age_minutes), Some(15));
        assert_eq!(
            resolved.get("database").map(|obs| obs.source.as_str()),
            Some("metadata_observed_at")
        );
    }

    #[test]
    fn recovery_objectives_zero_loss_and_not_applicable_policies_are_distinct() {
        let zero_loss = Objective {
            id: "zero_loss_store".to_string(),
            service: "vault".to_string(),
            endpoint: "/api/ready".to_string(),
            probe: "dependencies.vault.status".to_string(),
            healthy: vec!["ok".to_string()],
            degraded: vec!["not_configured".to_string()],
            rto_minutes: 10,
            rpo_minutes: 0,
            rpo_policy: "zero_loss".to_string(),
            runbook: String::new(),
            rehearsal: String::new(),
            tier: 1,
        };
        assert_eq!(
            evaluate_backup_freshness(&zero_loss, None).status,
            "missing"
        );
        let zero_age = BackupObservation {
            age_minutes: 0,
            source: "synthetic_age".to_string(),
            observed_at: None,
        };
        assert_eq!(
            evaluate_backup_freshness(&zero_loss, Some(&zero_age)).status,
            "met"
        );
        let one_minute = BackupObservation {
            age_minutes: 1,
            source: "synthetic_age".to_string(),
            observed_at: None,
        };
        assert_eq!(
            evaluate_backup_freshness(&zero_loss, Some(&one_minute)).status,
            "breached"
        );

        let map = objectives_map();
        let cache = match map.get("cache") {
            Some(objective) => objective,
            None => {
                assert!(false, "cache objective missing");
                return;
            }
        };
        assert_eq!(cache.rpo_policy, "not_applicable");
        assert_eq!(
            evaluate_backup_freshness(cache, None).status,
            "not_applicable"
        );
    }

    #[test]
    fn recovery_objectives_contract_only_remains_usable_without_service() {
        let objectives = match load_objectives(&default_objectives_path()) {
            Ok(list) => list,
            Err(error) => {
                assert!(false, "load objectives failed: {}", error);
                return;
            }
        };
        let requested_ids: Vec<String> = objectives.iter().map(|o| o.id.clone()).collect();
        let skipped: BTreeMap<String, String> = BTreeMap::new();
        let problems: Vec<String> = Vec::new();
        let summary = build_report_summary(&requested_ids, &[], &skipped, &problems, true);
        let report = report_to_json(&summary, &[], &problems);
        let text = render_text_results(&[], &problems, &summary);
        let exit = objectives_exit_code(&problems, &summary);
        assert_eq!(summary.assessment, "contract_ok");
        assert_eq!(report["contract_only"].as_bool(), Some(true));
        assert_eq!(report["requested"]["count"].as_u64(), Some(requested_ids.len() as u64));
        assert_eq!(report["evaluated"]["count"].as_u64(), Some(0));
        assert_eq!(report["health_check"]["status"].as_str(), Some("not_evaluated"));
        assert_text_json_exit_agree(&summary, &report, &text, exit);
    }
}
