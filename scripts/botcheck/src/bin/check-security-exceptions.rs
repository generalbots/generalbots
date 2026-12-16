//! #3579 — every automated security exception has an owner, scope and expiry.
//!
//! Port of `scripts/check_security_exceptions.py`, `security_exceptions.py` and
//! `security_exception_registers.py`.

use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicU64, Ordering};

const REQUIRED_FIELDS: [&str; 7] = [
    "scope",
    "owner",
    "category",
    "reviewed",
    "expires",
    "evidence",
    "ticket",
];
const OPTIONAL_FIELDS: [&str; 1] = ["decision"];
const CATEGORIES: [&str; 10] = [
    "accepted-risk",
    "build-time-only",
    "compensating-control",
    "dev-only",
    "false-positive",
    "not-shipped",
    "stale-history",
    "test-fixture",
    "unmaintained",
    "unsound",
];
const DECISIONS: [&str; 2] = ["renew", "remove"];
const PRIVATE_REGISTER: &str = "security/policy/security_exceptions_private.toml";
const WORKFLOWS: [&str; 2] = [
    ".github/workflows/security.yml",
    ".forgejo/workflows/security.yml",
];

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Date {
    year: i32,
    month: u32,
    day: u32,
}

fn is_leap(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: i32, month: u32) -> u32 {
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

fn parse_digits(bytes: &[u8]) -> Option<i32> {
    if bytes.is_empty() {
        return None;
    }
    let mut value: i32 = 0;
    for &byte in bytes {
        if !byte.is_ascii_digit() {
            return None;
        }
        value = value.checked_mul(10)?.checked_add(i32::from(byte - b'0'))?;
    }
    Some(value)
}

fn parse_date(text: &str) -> Option<Date> {
    let bytes = text.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let year = parse_digits(&bytes[0..4])?;
    let month = u32::try_from(parse_digits(&bytes[5..7])?).ok()?;
    let day = u32::try_from(parse_digits(&bytes[8..10])?).ok()?;
    if !(1..=9999).contains(&year) || !(1..=12).contains(&month) {
        return None;
    }
    let max_day = days_in_month(year, month);
    if day == 0 || day > max_day {
        return None;
    }
    Some(Date { year, month, day })
}

fn format_date(date: Date) -> String {
    format!("{:04}-{:02}-{:02}", date.year, date.month, date.day)
}

fn days_from_civil(date: Date) -> i64 {
    let mut year = i64::from(date.year);
    let month = i64::from(date.month);
    let day = i64::from(date.day);
    year -= if month <= 2 { 1 } else { 0 };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let yoe = year - era * 400;
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn civil_from_days(days: i64) -> Date {
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let mut year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = match u32::try_from(doy - (153 * mp + 2) / 5 + 1) {
        Ok(value) => value,
        Err(_) => 1,
    };
    let month = match u32::try_from(mp + if mp < 10 { 3 } else { -9 }) {
        Ok(value) => value,
        Err(_) => 1,
    };
    year += i64::from(month <= 2);
    let year = match i32::try_from(year) {
        Ok(value) => value,
        Err(_) => 1970,
    };
    Date { year, month, day }
}

fn today_utc() -> Date {
    let days = match std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
        Ok(duration) => (duration.as_secs() / 86_400) as i64,
        Err(_) => 0,
    };
    civil_from_days(days)
}

fn py_repr(text: &str) -> String {
    let use_double = text.contains('\'') && !text.contains('"');
    let quote = if use_double { '"' } else { '\'' };
    let mut out = String::new();
    out.push(quote);
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c => out.push(c),
        }
    }
    out.push(quote);
    out
}

#[derive(Clone)]
struct ExceptionRecord {
    source: String,
    check: String,
    identifier: String,
    owner: String,
    category: String,
    reviewed: Date,
    expires: Date,
    evidence: String,
    ticket: String,
    justification: String,
    decision: String,
}

#[derive(Clone)]
struct Upcoming {
    check: String,
    identifier: String,
    owner: String,
    expires: Date,
    days_left: i64,
    decision: String,
}

#[derive(Clone)]
struct ReviewAction {
    source: String,
    check: String,
    identifier: String,
    owner: String,
    expires: Date,
}

impl ReviewAction {
    fn render(&self) -> String {
        format!(
            "{}: {} expired on {} (owner {}); review action: re-triage, explicitly renew the date, or remove the exception",
            self.source,
            self.identifier,
            format_date(self.expires),
            self.owner
        )
    }

    fn as_json(&self) -> Value {
        json!({
            "source": self.source,
            "check": self.check,
            "id": self.identifier,
            "owner": self.owner,
            "expires": format_date(self.expires),
            "action": "renew-or-remove",
        })
    }
}

fn token_match(part: &str) -> Option<(String, String)> {
    let (key, value) = part.split_once('=')?;
    if key.is_empty()
        || !key
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte == b'_')
        || value.is_empty()
        || value.chars().any(char::is_whitespace)
    {
        return None;
    }
    Some((key.to_string(), value.to_string()))
}

fn ticket_ok(ticket: &str) -> bool {
    fn base_ok(value: &str) -> bool {
        if let Some(rest) = value.strip_prefix('#') {
            return !rest.is_empty() && rest.bytes().all(|byte| byte.is_ascii_digit());
        }
        for scheme in ["http://", "https://"] {
            if let Some(rest) = value.strip_prefix(scheme) {
                return !rest.is_empty() && !rest.chars().any(char::is_whitespace);
            }
        }
        false
    }
    if base_ok(ticket) {
        return true;
    }
    match ticket.chars().last() {
        Some(last) if ".,;:".contains(last) => {
            let trimmed = &ticket[..ticket.len() - last.len_utf8()];
            base_ok(trimmed)
        }
        _ => false,
    }
}

fn split_metadata(text: &str) -> (BTreeMap<String, String>, String) {
    let mut fields = BTreeMap::new();
    let mut words: Vec<&str> = Vec::new();
    for part in text.split_whitespace() {
        match token_match(part) {
            Some((key, value)) => {
                fields.insert(key, value);
            }
            None => words.push(part),
        }
    }
    (fields, words.join(" ").trim().to_string())
}

fn parse_fields(
    source: &str,
    identifier: &str,
    parts: &[&str],
    errors: &mut Vec<String>,
) -> BTreeMap<String, String> {
    let mut fields = BTreeMap::new();
    for part in parts {
        let Some((key, value)) = token_match(part) else {
            errors.push(format!(
                "{source}: {identifier}: unrecognised field {}",
                py_repr(part)
            ));
            continue;
        };
        if !REQUIRED_FIELDS.contains(&key.as_str()) && !OPTIONAL_FIELDS.contains(&key.as_str()) {
            errors.push(format!("{source}: {identifier}: unknown field {key}="));
            continue;
        }
        if fields.contains_key(&key) {
            errors.push(format!("{source}: {identifier}: duplicate field {key}="));
            continue;
        }
        fields.insert(key, value);
    }
    fields
}

fn get_field(fields: &BTreeMap<String, String>, key: &str) -> String {
    match fields.get(key) {
        Some(value) => value.clone(),
        None => String::new(),
    }
}

fn build_record(
    source: &str,
    check: &str,
    identifier: &str,
    fields: &BTreeMap<String, String>,
    justification: String,
    errors: &mut Vec<String>,
) -> Option<ExceptionRecord> {
    if identifier.is_empty() {
        errors.push(format!("{source}: an exception needs an identifier"));
        return None;
    }
    let missing: Vec<String> = REQUIRED_FIELDS
        .iter()
        .filter(|field| get_field(fields, field).is_empty())
        .map(|field| format!("{field}="))
        .collect();
    if !missing.is_empty() {
        errors.push(format!(
            "{source}: {identifier} missing {}",
            missing.join(", ")
        ));
        return None;
    }
    let scope = get_field(fields, "scope");
    if scope != check {
        errors.push(format!(
            "{source}: {identifier} declares scope={scope} but is registered under {check}; an exception applies only to its declared check"
        ));
        return None;
    }
    let reviewed = parse_date(&get_field(fields, "reviewed"));
    let expires = parse_date(&get_field(fields, "expires"));
    let (Some(reviewed), Some(expires)) = (reviewed, expires) else {
        errors.push(format!(
            "{source}: {identifier} needs ISO reviewed/expires dates (YYYY-MM-DD)"
        ));
        return None;
    };
    Some(ExceptionRecord {
        source: source.to_string(),
        check: check.to_string(),
        identifier: identifier.to_string(),
        owner: get_field(fields, "owner"),
        category: get_field(fields, "category"),
        reviewed,
        expires,
        evidence: get_field(fields, "evidence"),
        ticket: get_field(fields, "ticket"),
        justification,
        decision: get_field(fields, "decision"),
    })
}

fn validate(record: &ExceptionRecord, today: Date, max_review_age_days: i64) -> Vec<String> {
    let mut errors = Vec::new();
    if !CATEGORIES.contains(&record.category.as_str()) {
        errors.push(format!(
            "{}: {} has unknown category {}; use one of {}",
            record.source,
            record.identifier,
            py_repr(&record.category),
            CATEGORIES.join(", ")
        ));
    }
    if record.justification.is_empty() {
        errors.push(format!(
            "{}: {} has no justification (public comment/reason or private register)",
            record.source, record.identifier
        ));
    }
    if record.evidence.is_empty() {
        errors.push(format!(
            "{}: {} has no evidence=",
            record.source, record.identifier
        ));
    }
    if !ticket_ok(&record.ticket) {
        errors.push(format!(
            "{}: {} ticket={} must be #issue or an issue URL",
            record.source, record.identifier, record.ticket
        ));
    }
    if !record.decision.is_empty() && !DECISIONS.contains(&record.decision.as_str()) {
        errors.push(format!(
            "{}: {} decision={} must be renew or remove",
            record.source, record.identifier, record.decision
        ));
    }
    if record.reviewed > today {
        errors.push(format!(
            "{}: {} has reviewed date {} in the future",
            record.source,
            record.identifier,
            format_date(record.reviewed)
        ));
    } else if days_from_civil(today) - days_from_civil(record.reviewed) > max_review_age_days {
        errors.push(format!(
            "{}: {} review is stale: last reviewed {} (maximum {} days)",
            record.source,
            record.identifier,
            format_date(record.reviewed),
            max_review_age_days
        ));
    }
    if record.reviewed >= record.expires {
        errors.push(format!(
            "{}: {} must be reviewed before it expires",
            record.source, record.identifier
        ));
    }
    errors
}

fn upcoming_for(record: &ExceptionRecord, today: Date, upcoming_days: i64) -> Option<Upcoming> {
    let days_left = days_from_civil(record.expires) - days_from_civil(today);
    if record.expires <= today || days_left > upcoming_days {
        return None;
    }
    Some(Upcoming {
        check: record.check.clone(),
        identifier: record.identifier.clone(),
        owner: record.owner.clone(),
        expires: record.expires,
        days_left,
        decision: record.decision.clone(),
    })
}

fn summary(
    records: &[ExceptionRecord],
    errors: &[String],
    expiring: &[Upcoming],
    upcoming_days: i64,
) -> String {
    let checks: BTreeSet<&str> = records.iter().map(|record| record.check.as_str()).collect();
    let status = if errors.is_empty() { "ok" } else { "FAILED" };
    format!(
        "security exceptions: {} active across {} check(s); {} expiring within {} day(s); review status: {}",
        records.len(),
        checks.len(),
        expiring.len(),
        upcoming_days,
        status
    )
}

fn report(
    today: Date,
    records: &[ExceptionRecord],
    errors: &[String],
    expiring: &[Upcoming],
    actions: &[ReviewAction],
    upcoming_days: i64,
) -> Value {
    let checks: Vec<&str> = records
        .iter()
        .map(|record| record.check.as_str())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let review_status = if errors.is_empty() { "ok" } else { "failed" };
    let upcoming_rows: Vec<Value> = expiring
        .iter()
        .map(|entry| {
            let decision = if entry.decision.is_empty() {
                "undecided"
            } else {
                entry.decision.as_str()
            };
            json!({
                "check": entry.check,
                "id": entry.identifier,
                "owner": entry.owner,
                "expires": format_date(entry.expires),
                "days_left": entry.days_left,
                "decision": decision,
            })
        })
        .collect();
    let review_actions: Vec<Value> = actions.iter().map(ReviewAction::as_json).collect();
    json!({
        "as_of": format_date(today),
        "summary": {
            "active": records.len(),
            "checks": checks,
            "upcoming": expiring.len(),
            "upcoming_days": upcoming_days,
            "errors": errors.len(),
            "review_status": review_status,
        },
        "upcoming": upcoming_rows,
        "review_actions": review_actions,
    })
}

fn split_comment(raw: &str) -> (String, String) {
    let mut positions = raw.char_indices().peekable();
    while let Some((index, ch)) = positions.next() {
        if !ch.is_whitespace() {
            continue;
        }
        let mut run_end = index + ch.len_utf8();
        while let Some(&(_, next)) = positions.peek() {
            if next.is_whitespace() {
                positions.next();
                run_end += next.len_utf8();
            } else {
                break;
            }
        }
        if let Some(&(_, '#')) = positions.peek() {
            let end = run_end + 1;
            return (
                raw[..index].trim().to_string(),
                raw[end..].trim().to_string(),
            );
        }
    }
    (raw.trim().to_string(), String::new())
}

fn toml_truthy(value: &toml::Value) -> bool {
    match value {
        toml::Value::String(text) => !text.is_empty(),
        toml::Value::Integer(number) => *number != 0,
        toml::Value::Float(number) => *number != 0.0,
        toml::Value::Boolean(flag) => *flag,
        toml::Value::Datetime(_) => true,
        toml::Value::Array(items) => !items.is_empty(),
        toml::Value::Table(table) => !table.is_empty(),
    }
}

fn toml_py_str(value: &toml::Value) -> String {
    match value {
        toml::Value::String(text) => text.clone(),
        toml::Value::Integer(number) => number.to_string(),
        toml::Value::Float(number) => number.to_string(),
        toml::Value::Boolean(flag) => {
            if *flag {
                "True".to_string()
            } else {
                "False".to_string()
            }
        }
        toml::Value::Datetime(datetime) => datetime.to_string(),
        toml::Value::Array(items) => {
            let parts: Vec<String> = items.iter().map(toml_py_str).collect();
            format!("[{}]", parts.join(", "))
        }
        toml::Value::Table(_) => "{}".to_string(),
    }
}

fn toml_get<'a>(value: &'a toml::Value, key: &str) -> Option<&'a toml::Value> {
    value.as_table().and_then(|table| table.get(key))
}

fn toml_or_empty(value: Option<&toml::Value>) -> String {
    match value {
        Some(item) if toml_truthy(item) => toml_py_str(item),
        _ => String::new(),
    }
}

fn toml_display(value: Option<&toml::Value>) -> String {
    match value {
        Some(item) => toml_py_str(item),
        None => String::new(),
    }
}

fn json_truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::Number(number) => {
            if let Some(integer) = number.as_i64() {
                integer != 0
            } else if let Some(unsigned) = number.as_u64() {
                unsigned != 0
            } else {
                match number.as_f64() {
                    Some(float) => float != 0.0,
                    None => true,
                }
            }
        }
        Value::String(text) => !text.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Object(map) => !map.is_empty(),
    }
}

fn json_py_str(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        Value::Bool(flag) => {
            if *flag {
                "True".to_string()
            } else {
                "False".to_string()
            }
        }
        other => other.to_string(),
    }
}

fn json_or_empty(value: Option<&Value>) -> String {
    match value {
        Some(item) if json_truthy(item) => json_py_str(item),
        _ => String::new(),
    }
}

fn toml_array(value: Option<&toml::Value>) -> Vec<toml::Value> {
    match value.and_then(toml::Value::as_array) {
        Some(items) => items.clone(),
        None => Vec::new(),
    }
}

fn json_array(value: Option<&Value>) -> Vec<Value> {
    match value.and_then(Value::as_array) {
        Some(items) => items.clone(),
        None => Vec::new(),
    }
}

fn source_of(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

type ParseResult = Result<(Vec<ExceptionRecord>, Vec<String>), String>;

fn parse_allowlist(path: &Path, check: &str) -> ParseResult {
    let source = source_of(path);
    if !path.is_file() {
        return Ok((Vec::new(), vec![format!("{source}: file is missing")]));
    }
    let text = fs::read_to_string(path).map_err(|error| error.to_string())?;
    let mut records = Vec::new();
    let mut errors = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for (offset, raw) in text.lines().enumerate() {
        let lineno = offset + 1;
        if raw.trim_start().starts_with('#') {
            continue;
        }
        let (line, comment) = split_comment(raw);
        if line.is_empty() {
            continue;
        }
        let parts: Vec<&str> = line.split_whitespace().collect();
        let Some(identifier) = parts.first().copied() else {
            continue;
        };
        if !seen.insert(identifier.to_string()) {
            errors.push(format!(
                "{source}:{lineno}: duplicate advisory id {identifier}"
            ));
            continue;
        }
        let fields = parse_fields(&source, identifier, &parts[1..], &mut errors);
        if let Some(record) =
            build_record(&source, check, identifier, &fields, comment, &mut errors)
        {
            records.push(record);
        }
    }
    Ok((records, errors))
}

fn toml_record(
    source: &str,
    check: &str,
    identifier: &str,
    index: usize,
    raw: &toml::Value,
    errors: &mut Vec<String>,
) -> Option<ExceptionRecord> {
    let mut fields = BTreeMap::new();
    for key in REQUIRED_FIELDS.iter().chain(OPTIONAL_FIELDS.iter()) {
        if *key == "owner" {
            continue;
        }
        fields.insert(
            (*key).to_string(),
            toml_or_empty(toml_get(raw, key)).trim().to_string(),
        );
    }
    fields.insert(
        "owner".to_string(),
        toml_or_empty(toml_get(raw, "approver")).trim().to_string(),
    );
    let justification = toml_or_empty(toml_get(raw, "reason")).trim().to_string();
    let display_id = if identifier.is_empty() {
        format!("waiver #{index}")
    } else {
        identifier.to_string()
    };
    build_record(source, check, &display_id, &fields, justification, errors)
}

fn parse_toml_waivers(path: &Path, check: &str) -> ParseResult {
    let source = source_of(path);
    if !path.is_file() {
        return Ok((Vec::new(), vec![format!("{source}: file is missing")]));
    }
    let text = match fs::read_to_string(path) {
        Ok(content) => content,
        Err(error) => {
            return Ok((
                Vec::new(),
                vec![format!("{source}: cannot parse: {error}")],
            ));
        }
    };
    let data: toml::Value = match toml::from_str(&text) {
        Ok(value) => value,
        Err(error) => {
            return Ok((
                Vec::new(),
                vec![format!("{source}: cannot parse: {error}")],
            ));
        }
    };
    let mut records = Vec::new();
    let mut errors = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let entries = toml_array(data.get("waiver"));
    for (offset, raw) in entries.iter().enumerate() {
        let index = offset + 1;
        let identifier = toml_or_empty(toml_get(raw, "id")).trim().to_string();
        if !seen.insert(identifier.clone()) {
            errors.push(format!("{source}: duplicate waiver id {identifier}"));
            continue;
        }
        if let Some(record) =
            toml_record(&source, check, &identifier, index, raw, &mut errors)
        {
            records.push(record);
        }
    }
    Ok((records, errors))
}

fn parse_json_waivers(path: &Path, check: &str) -> ParseResult {
    let source = source_of(path);
    if !path.is_file() {
        return Ok((Vec::new(), vec![format!("{source}: file is missing")]));
    }
    let text = match fs::read_to_string(path) {
        Ok(content) => content,
        Err(error) => {
            return Ok((
                Vec::new(),
                vec![format!("{source}: cannot parse: {error}")],
            ));
        }
    };
    let data: Value = match serde_json::from_str(&text) {
        Ok(value) => value,
        Err(error) => {
            return Ok((
                Vec::new(),
                vec![format!("{source}: cannot parse: {error}")],
            ));
        }
    };
    let mut records = Vec::new();
    let mut errors = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let entries: Vec<Value> = json_array(data.get("waivers"));
    for (offset, raw) in entries.iter().enumerate() {
        let index = offset + 1;
        let identifier = json_or_empty(raw.get("advisory")).trim().to_string();
        if !seen.insert(identifier.clone()) {
            errors.push(format!("{source}: duplicate waiver id {identifier}"));
            continue;
        }
        let mut fields = BTreeMap::new();
        for key in REQUIRED_FIELDS.iter().chain(OPTIONAL_FIELDS.iter()) {
            if *key == "owner" {
                continue;
            }
            fields.insert(
                (*key).to_string(),
                json_or_empty(raw.get(key)).trim().to_string(),
            );
        }
        fields.insert(
            "owner".to_string(),
            json_or_empty(raw.get("approver")).trim().to_string(),
        );
        let justification = json_or_empty(raw.get("reason")).trim().to_string();
        let display_id = if identifier.is_empty() {
            format!("waiver #{index}")
        } else {
            identifier
        };
        if let Some(record) = build_record(
            &source,
            check,
            &display_id,
            &fields,
            justification,
            &mut errors,
        ) {
            records.push(record);
        }
    }
    Ok((records, errors))
}

fn parse_deny(path: &Path, check: &str) -> ParseResult {
    let source = source_of(path);
    if !path.is_file() {
        return Ok((Vec::new(), vec![format!("{source}: file is missing")]));
    }
    let text = match fs::read_to_string(path) {
        Ok(content) => content,
        Err(error) => {
            return Ok((
                Vec::new(),
                vec![format!("{source}: cannot parse: {error}")],
            ));
        }
    };
    let data: toml::Value = match toml::from_str(&text) {
        Ok(value) => value,
        Err(error) => {
            return Ok((
                Vec::new(),
                vec![format!("{source}: cannot parse: {error}")],
            ));
        }
    };
    let mut records = Vec::new();
    let mut errors = Vec::new();
    let ignore = data
        .get("advisories")
        .and_then(toml::Value::as_table)
        .and_then(|table| table.get("ignore"));
    let entries = toml_array(ignore);
    for (offset, raw) in entries.iter().enumerate() {
        let index = offset + 1;
        if raw.as_table().is_none() {
            errors.push(format!("{source}: ignore #{index} is not a table"));
            continue;
        }
        let identifier = toml_or_empty(toml_get(raw, "id")).trim().to_string();
        let reason = toml_or_empty(toml_get(raw, "reason"));
        let (fields, justification) = split_metadata(&reason);
        let display_id = if identifier.is_empty() {
            format!("ignore #{index}")
        } else {
            identifier
        };
        if let Some(record) = build_record(
            &source,
            check,
            &display_id,
            &fields,
            justification,
            &mut errors,
        ) {
            records.push(record);
        }
    }
    Ok((records, errors))
}

fn parse_directives(path: &Path, check: &str) -> ParseResult {
    let source = source_of(path);
    if !path.is_file() {
        return Ok((Vec::new(), vec![format!("{source}: file is missing")]));
    }
    let text = match fs::read_to_string(path) {
        Ok(content) => content,
        Err(error) => {
            return Ok((
                Vec::new(),
                vec![format!("{source}: cannot parse: {error}")],
            ));
        }
    };
    let data: toml::Value = match toml::from_str(&text) {
        Ok(value) => value,
        Err(error) => {
            return Ok((
                Vec::new(),
                vec![format!("{source}: cannot parse: {error}")],
            ));
        }
    };
    let mut records = Vec::new();
    let mut errors = Vec::new();
    let entries: Vec<toml::Value> = toml_array(data.get("exemption"));
    for (offset, raw) in entries.iter().enumerate() {
        let index = offset + 1;
        let directive = toml_display(toml_get(raw, "directive"));
        let file = toml_display(toml_get(raw, "file"));
        let identifier = format!("{directive}:{file}").trim_matches(':').to_string();
        let mut fields = BTreeMap::new();
        for key in REQUIRED_FIELDS.iter().chain(OPTIONAL_FIELDS.iter()) {
            fields.insert(
                (*key).to_string(),
                toml_or_empty(toml_get(raw, key)).trim().to_string(),
            );
        }
        let justification = toml_or_empty(toml_get(raw, "reason")).trim().to_string();
        let display_id = if identifier.is_empty() {
            format!("exemption #{index}")
        } else {
            identifier
        };
        if let Some(record) = build_record(
            &source,
            check,
            &display_id,
            &fields,
            justification,
            &mut errors,
        ) {
            records.push(record);
        }
    }
    Ok((records, errors))
}

fn parse_headers(path: &Path, check: &str) -> ParseResult {
    let source = source_of(path);
    if !path.is_file() {
        return Ok((Vec::new(), vec![format!("{source}: file is missing")]));
    }
    let text = fs::read_to_string(path).map_err(|error| error.to_string())?;
    let mut records = Vec::new();
    let mut errors = Vec::new();
    for (offset, raw) in text.lines().enumerate() {
        let lineno = offset + 1;
        if raw.trim().is_empty() || raw.trim_start().starts_with('#') {
            continue;
        }
        let (entry, comment) = split_comment(raw);
        if comment.is_empty() {
            errors.push(format!(
                "{source}:{lineno}: allowlist entry has no justification"
            ));
            continue;
        }
        let (fields, justification) = split_metadata(&comment);
        if let Some(record) = build_record(
            &source,
            check,
            &entry,
            &fields,
            justification,
            &mut errors,
        ) {
            records.push(record);
        }
    }
    Ok((records, errors))
}

fn parse_private(path: &Path) -> (HashMap<(String, String), String>, Vec<String>) {
    if !path.is_file() {
        return (HashMap::new(), Vec::new());
    }
    let source = source_of(path);
    let text = match fs::read_to_string(path) {
        Ok(content) => content,
        Err(error) => {
            return (
                HashMap::new(),
                vec![format!("{source}: cannot parse: {error}")],
            );
        }
    };
    let data: toml::Value = match toml::from_str(&text) {
        Ok(value) => value,
        Err(error) => {
            return (
                HashMap::new(),
                vec![format!("{source}: cannot parse: {error}")],
            );
        }
    };
    let mut justifications: HashMap<(String, String), String> = HashMap::new();
    let mut errors = Vec::new();
    let entries: Vec<toml::Value> = toml_array(data.get("exception"));
    for (offset, raw) in entries.iter().enumerate() {
        let index = offset + 1;
        let check = toml_or_empty(toml_get(raw, "check")).trim().to_string();
        let identifier = toml_or_empty(toml_get(raw, "id")).trim().to_string();
        let justification = toml_or_empty(toml_get(raw, "justification"))
            .trim()
            .to_string();
        if check.is_empty() || identifier.is_empty() || justification.is_empty() {
            errors.push(format!(
                "{source}: private exception #{index} needs check, id and justification"
            ));
            continue;
        }
        let key = (check, identifier);
        if justifications.contains_key(&key) {
            errors.push(format!(
                "{source}: duplicate private exception {}:{}",
                key.0, key.1
            ));
            continue;
        }
        justifications.insert(key, justification);
    }
    (justifications, errors)
}

fn ignore_vuln_ids(text: &str) -> Vec<String> {
    let needle = "--ignore-vuln";
    let mut found = Vec::new();
    let mut start = 0usize;
    while let Some(relative) = text[start..].find(needle) {
        let occurrence = start + relative;
        let mut cursor = occurrence + needle.len();
        let mut saw_space = false;
        loop {
            let Some(ch) = text[cursor..].chars().next() else {
                break;
            };
            if ch.is_whitespace() {
                saw_space = true;
                cursor += ch.len_utf8();
            } else {
                break;
            }
        }
        if saw_space {
            let capture_start = cursor;
            loop {
                let Some(ch) = text[cursor..].chars().next() else {
                    break;
                };
                if ch.is_ascii_alphanumeric() || ch == '_' || ch == '.' || ch == '-' {
                    cursor += ch.len_utf8();
                } else {
                    break;
                }
            }
            if cursor > capture_start {
                found.push(text[capture_start..cursor].to_string());
                start = cursor;
                continue;
            }
        }
        start = occurrence + 1;
    }
    found
}

fn workflow_suppressions(root: &Path) -> (HashSet<String>, Vec<String>) {
    let mut found = HashSet::new();
    let mut errors = Vec::new();
    for relative in WORKFLOWS {
        let path = root.join(relative);
        if !path.is_file() {
            continue;
        }
        match fs::read_to_string(&path) {
            Ok(text) => {
                for identifier in ignore_vuln_ids(&text) {
                    found.insert(identifier);
                }
            }
            Err(error) => errors.push(format!("{relative}: cannot read: {error}")),
        }
    }
    (found, errors)
}

struct Collected {
    records: Vec<ExceptionRecord>,
    errors: Vec<String>,
    expiring: Vec<Upcoming>,
    actions: Vec<ReviewAction>,
}

fn collect(
    root: &Path,
    today: Date,
    private_path: Option<&Path>,
    max_review_age_days: i64,
    upcoming_days: i64,
) -> Result<Collected, String> {
    let mut records: Vec<ExceptionRecord> = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    let parsers: [(&str, &str, fn(&Path, &str) -> ParseResult); 7] = [
        ("scripts/osv_allowlist.txt", "osv-rust", parse_allowlist),
        ("scripts/osv_allowlist_npm.txt", "osv-npm", parse_allowlist),
        (
            "scripts/advisory_waivers.toml",
            "advisory-drafter",
            parse_toml_waivers,
        ),
        (
            "security/policy/waivers.json",
            "advisory-drafter",
            parse_json_waivers,
        ),
        ("deny.toml", "cargo-deny", parse_deny),
        (
            "scripts/security_directives_exemptions.toml",
            "security-directives",
            parse_directives,
        ),
        (
            "scripts/security_headers_allowlist.txt",
            "security-headers",
            parse_headers,
        ),
    ];
    for (relative, check, parser) in parsers {
        let (parsed, problems) = parser(&root.join(relative), check)?;
        records.extend(parsed);
        errors.extend(problems);
    }
    let private_relative = match private_path {
        Some(path) => path,
        None => Path::new(PRIVATE_REGISTER),
    };
    let (private, private_errors) = parse_private(&root.join(private_relative));
    for record in &mut records {
        let key = (record.check.clone(), record.identifier.clone());
        if let Some(value) = private.get(&key) {
            record.justification = value.clone();
        }
    }
    errors.extend(private_errors);

    let mut actions: Vec<ReviewAction> = Vec::new();
    let mut expiring: Vec<Upcoming> = Vec::new();
    for record in &records {
        errors.extend(validate(record, today, max_review_age_days));
        if record.expires <= today {
            let action = ReviewAction {
                source: record.source.clone(),
                check: record.check.clone(),
                identifier: record.identifier.clone(),
                owner: record.owner.clone(),
                expires: record.expires,
            };
            errors.push(action.render());
            actions.push(action);
            continue;
        }
        if let Some(candidate) = upcoming_for(record, today, upcoming_days) {
            expiring.push(candidate);
        }
    }

    let (suppressions, workflow_errors) = workflow_suppressions(root);
    errors.extend(workflow_errors);
    let known: HashSet<String> = records
        .iter()
        .map(|record| record.identifier.clone())
        .collect();
    let unknown: BTreeSet<String> = suppressions
        .into_iter()
        .filter(|identifier| !known.contains(identifier))
        .collect();
    for identifier in unknown {
        errors.push(format!(
            "CI --ignore-vuln {identifier} has no owned, dated waiver record"
        ));
    }
    expiring.sort_by(|left, right| {
        left.expires
            .cmp(&right.expires)
            .then_with(|| left.check.cmp(&right.check))
            .then_with(|| left.identifier.cmp(&right.identifier))
    });
    Ok(Collected {
        records,
        errors,
        expiring,
        actions,
    })
}

fn create_temp_dir(prefix: &str) -> Result<PathBuf, String> {
    let base = env::temp_dir();
    let pid = std::process::id();
    let nanos = match std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
        Ok(duration) => duration.as_nanos(),
        Err(_) => 0,
    };
    for _ in 0..100 {
        let count = TEMP_COUNTER.fetch_add(1, Ordering::SeqCst);
        let path = base.join(format!("{prefix}{pid}-{nanos}-{count}"));
        match fs::create_dir(&path) {
            Ok(()) => return Ok(path),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => {
                return Err(format!("cannot create temp dir {}: {error}", path.display()));
            }
        }
    }
    Err(format!("cannot create temp dir under {}", base.display()))
}

fn write_file(root: &Path, relative: &str, body: &str) -> Result<(), String> {
    let path = root.join(relative);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| format!("{}: {error}", parent.display()))?;
    }
    fs::write(&path, body).map_err(|error| format!("{}: {error}", path.display()))
}

struct AllowLine<'a> {
    identifier: &'a str,
    scope: &'a str,
    reviewed: &'a str,
    expires: &'a str,
    decision: &'a str,
    comment: &'a str,
    owner: &'a str,
}

impl<'a> Default for AllowLine<'a> {
    fn default() -> Self {
        Self {
            identifier: "RUSTSEC-2026-0001",
            scope: "osv-rust",
            reviewed: "2026-11-19",
            expires: "2027-11-19",
            decision: "",
            comment: "reachability reviewed",
            owner: "@security-team",
        }
    }
}

impl<'a> AllowLine<'a> {
    fn render(&self) -> String {
        let mut tokens: Vec<String> = Vec::new();
        if !self.scope.is_empty() {
            tokens.push(format!("scope={}", self.scope));
        }
        if !self.owner.is_empty() {
            tokens.push(format!("owner={}", self.owner));
        }
        tokens.push("category=unmaintained".to_string());
        if !self.reviewed.is_empty() {
            tokens.push(format!("reviewed={}", self.reviewed));
        }
        if !self.expires.is_empty() {
            tokens.push(format!("expires={}", self.expires));
        }
        tokens.push("evidence=SECURITY.md".to_string());
        tokens.push("ticket=https://github.com/generalbots/generalbots/issues/2553".to_string());
        if !self.decision.is_empty() {
            tokens.push(format!("decision={}", self.decision));
        }
        format!("{} {}  # {}\n", self.identifier, tokens.join(" "), self.comment)
    }
}

fn write_baseline(root: &Path) -> Result<(), String> {
    write_file(
        root,
        "scripts/osv_allowlist.txt",
        &AllowLine::default().render(),
    )?;
    write_file(root, "scripts/osv_allowlist_npm.txt", "")?;
    write_file(
        root,
        "scripts/advisory_waivers.toml",
        r##"[[waiver]]
id = "RUSTSEC-2026-0002"
package = "pkg"
reason = "unmaintained, build time only"
scope = "advisory-drafter"
owner = "@security-team"
category = "build-time-only"
reviewed = "2026-11-19"
expires = "2027-11-19"
evidence = "SECURITY.md#accepted-residual-risk"
ticket = "#2553"
approver = "@security-team"
"##,
    )?;
    write_file(
        root,
        "security/policy/waivers.json",
        r##"{"waivers": [{"advisory": "CVE-2026-0001", "reason": "example only", "scope": "advisory-drafter", "category": "false-positive", "reviewed": "2026-12-13", "expires": "2027-11-19", "evidence": "SECURITY.md#accepted-residual-risk", "ticket": "#3579", "approver": "security-owner"}]}"##,
    )?;
    write_file(
        root,
        "deny.toml",
        r##"[advisories]
ignore = [{id = "RUSTSEC-2026-0003", reason = "unmaintained, build time only. scope=cargo-deny owner=@security-team category=unmaintained reviewed=2026-11-19 expires=2027-11-19 evidence=SECURITY.md#accepted-residual-risk ticket=https://github.com/generalbots/generalbots/issues/2553"}]
"##,
    )?;
    write_file(
        root,
        "scripts/security_directives_exemptions.toml",
        r##"max_entries = 1

[[exemption]]
file = "botserver/src/gateway.rs"
directive = "csrf"
reason = """Machine caller authenticated by header secret."""
evidence = "fn validate_deploy_key"
scope = "security-directives"
owner = "@security-team"
category = "compensating-control"
reviewed = "2026-12-13"
expires = "2027-12-13"
ticket = "#2031"
routes = ["/deploy"]
"##,
    )?;
    write_file(
        root,
        "scripts/security_headers_allowlist.txt",
        "botserver/src/listen_impl.rs # router arrives already layered; scope=security-headers owner=@security-team category=compensating-control reviewed=2026-12-13 expires=2027-12-13 evidence=run_axum_server::run_axum_server ticket=#1720\n",
    )?;
    write_file(root, ".github/workflows/security.yml", "run: pip-audit\n")?;
    write_file(root, ".forgejo/workflows/security.yml", "run: pip-audit\n")?;
    Ok(())
}

fn errors_after(
    root: &Path,
    today: Date,
    needle: Option<&str>,
    label: &str,
) -> Result<(), String> {
    let collected = collect(root, today, None, 365, 90)?;
    match needle {
        None => {
            if !collected.errors.is_empty() {
                return Err(format!("{label} should pass: {:?}", collected.errors));
            }
            if collected.records.is_empty() {
                return Err(format!("{label} parsed no records"));
            }
            Ok(())
        }
        Some(needle) => {
            if !collected
                .errors
                .iter()
                .any(|error| error.contains(needle))
            {
                return Err(format!(
                    "{label} should fail with {needle:?}: {:?}",
                    collected.errors
                ));
            }
            Ok(())
        }
    }
}

fn empty_osv_allowlist_fails(root: &Path) -> bool {
    let path = root.join("scripts/osv_allowlist.txt");
    let text = match fs::read_to_string(&path) {
        Ok(content) => content,
        Err(_) => return false,
    };
    let mut any = false;
    for raw in text.lines() {
        let line = match raw.split_once('#') {
            Some((head, _)) => head,
            None => raw,
        };
        let line = line.trim();
        if !line.is_empty() && line.split_whitespace().next().is_some() {
            any = true;
            break;
        }
    }
    !any
}

fn run_self_test_cases(root: &Path) -> Result<(), String> {
    let today = parse_date("2026-12-13").ok_or_else(|| "bad test date".to_string())?;
    write_baseline(root)?;
    errors_after(root, today, None, "owned, scoped and dated exceptions")?;

    write_file(
        root,
        "scripts/osv_allowlist.txt",
        &AllowLine {
            owner: "",
            ..Default::default()
        }
        .render(),
    )?;
    errors_after(root, today, Some("missing owner="), "missing owner")?;

    write_file(
        root,
        "scripts/osv_allowlist.txt",
        &AllowLine {
            comment: "",
            ..Default::default()
        }
        .render(),
    )?;
    errors_after(root, today, Some("no justification"), "missing justification")?;

    write_file(
        root,
        "scripts/osv_allowlist.txt",
        &AllowLine {
            scope: "",
            ..Default::default()
        }
        .render(),
    )?;
    errors_after(root, today, Some("missing scope="), "missing scope")?;

    write_file(
        root,
        "scripts/osv_allowlist.txt",
        &AllowLine {
            scope: "osv-npm",
            ..Default::default()
        }
        .render(),
    )?;
    errors_after(
        root,
        today,
        Some("applies only to its declared check"),
        "wrong scope",
    )?;

    write_file(
        root,
        "scripts/osv_allowlist.txt",
        &AllowLine {
            reviewed: "",
            ..Default::default()
        }
        .render(),
    )?;
    errors_after(
        root,
        today,
        Some("missing reviewed="),
        "missing review date",
    )?;

    write_file(
        root,
        "scripts/osv_allowlist.txt",
        &AllowLine {
            reviewed: "2020-01-01",
            ..Default::default()
        }
        .render(),
    )?;
    errors_after(root, today, Some("review is stale"), "stale review")?;

    write_file(
        root,
        "scripts/osv_allowlist.txt",
        &AllowLine {
            expires: "2026-12-12",
            ..Default::default()
        }
        .render(),
    )?;
    let expired = collect(root, today, None, 365, 90)?;
    if !expired
        .errors
        .iter()
        .any(|error| error.contains("expired on 2026-12-12"))
    {
        return Err(format!(
            "expired exception should fail: {:?}",
            expired.errors
        ));
    }
    if expired.actions.len() != 1 {
        return Err("expired exception should raise one review action".to_string());
    }

    write_file(
        root,
        "scripts/osv_allowlist.txt",
        &AllowLine {
            expires: "2027-01-01",
            ..Default::default()
        }
        .render(),
    )?;
    let upcoming = collect(root, today, None, 365, 90)?;
    if !upcoming.errors.is_empty() {
        return Err(format!(
            "upcoming exception should not fail: {:?}",
            upcoming.errors
        ));
    }
    if upcoming.expiring.len() != 1 || !upcoming.expiring[0].decision.is_empty() {
        return Err("upcoming row/decision wrong".to_string());
    }

    write_file(
        root,
        "scripts/osv_allowlist.txt",
        &AllowLine {
            expires: "2027-01-01",
            decision: "renew",
            ..Default::default()
        }
        .render(),
    )?;
    let renewed = collect(root, today, None, 365, 90)?;
    if !renewed.errors.is_empty()
        || renewed.expiring.len() != 1
        || renewed.expiring[0].decision != "renew"
    {
        return Err("explicit renewal decision was not honoured".to_string());
    }

    write_file(
        root,
        "scripts/osv_allowlist.txt",
        &AllowLine {
            expires: "2027-01-01",
            decision: "remove",
            ..Default::default()
        }
        .render(),
    )?;
    let removed = collect(root, today, None, 365, 90)?;
    if !removed.errors.is_empty()
        || removed.expiring.len() != 1
        || removed.expiring[0].decision != "remove"
    {
        return Err("explicit removal decision was not honoured".to_string());
    }

    write_file(
        root,
        "scripts/osv_allowlist.txt",
        &AllowLine {
            expires: "2027-01-01",
            decision: "maybe",
            ..Default::default()
        }
        .render(),
    )?;
    errors_after(
        root,
        today,
        Some("decision=maybe"),
        "invalid renewal decision",
    )?;

    write_file(
        root,
        "scripts/osv_allowlist.txt",
        &AllowLine {
            comment: "",
            ..Default::default()
        }
        .render(),
    )?;
    write_file(
        root,
        "security/policy/security_exceptions_private.toml",
        r##"[[exception]]
check = "osv-rust"
id = "RUSTSEC-2026-0001"
justification = "private-secret-justification"
"##,
    )?;
    let private = collect(root, today, None, 365, 90)?;
    if !private.errors.is_empty() {
        return Err(format!(
            "private justification should pass: {:?}",
            private.errors
        ));
    }
    let summary_text = summary(
        &private.records,
        &private.errors,
        &private.expiring,
        90,
    );
    let report_value = report(
        today,
        &private.records,
        &private.errors,
        &private.expiring,
        &private.actions,
        90,
    );
    let rendered = serde_json::to_string(&report_value).map_err(|error| error.to_string())?;
    if format!("{summary_text}{rendered}").contains("private-secret-justification") {
        return Err("private justification leaked into a public summary".to_string());
    }

    write_baseline(root)?;
    write_file(root, "scripts/osv_allowlist.txt", "")?;
    write_file(
        root,
        ".github/workflows/security.yml",
        "run: pip-audit --ignore-vuln RUSTSEC-2026-0001\n",
    )?;
    errors_after(
        root,
        today,
        Some("no owned, dated waiver record"),
        "workflow suppression without waiver",
    )?;
    if !empty_osv_allowlist_fails(root) {
        return Err("empty OSV allowlist must fail closed after removal".to_string());
    }
    Ok(())
}

fn self_test() -> ExitCode {
    let result = match create_temp_dir("gb-security-exceptions-") {
        Ok(root) => {
            let outcome = run_self_test_cases(&root);
            let cleanup = fs::remove_dir_all(&root);
            drop(cleanup);
            outcome
        }
        Err(error) => Err(error),
    };
    match result {
        Ok(()) => {
            println!("check_security_exceptions: self-test ok");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("check_security_exceptions: self-test failed: {error}");
            ExitCode::FAILURE
        }
    }
}

struct Args {
    root: PathBuf,
    today: Option<String>,
    private_register: PathBuf,
    max_review_age_days: i64,
    upcoming_days: i64,
    require_decisions: bool,
    report: Option<PathBuf>,
    verbose: bool,
    self_test: bool,
}

impl Default for Args {
    fn default() -> Self {
        Self {
            root: PathBuf::new(),
            today: None,
            private_register: PathBuf::from(PRIVATE_REGISTER),
            max_review_age_days: 365,
            upcoming_days: 90,
            require_decisions: false,
            report: None,
            verbose: false,
            self_test: false,
        }
    }
}

fn take_value(
    args: &[String],
    index: &mut usize,
    inline: Option<String>,
    option: &str,
) -> Result<String, i32> {
    if let Some(value) = inline {
        return Ok(value);
    }
    *index += 1;
    match args.get(*index) {
        Some(value) => Ok(value.clone()),
        None => {
            eprintln!("error: argument {option}: expected one argument");
            Err(2)
        }
    }
}

fn parse_int(value: String, option: &str) -> Result<i64, i32> {
    match value.parse::<i64>() {
        Ok(parsed) => Ok(parsed),
        Err(_) => {
            eprintln!("error: argument {option}: invalid int value: {value}");
            Err(2)
        }
    }
}

fn parse_args(args: &[String]) -> Result<Args, i32> {
    let default_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let canonical_default = match fs::canonicalize(&default_root) {
        Ok(resolved) => resolved,
        Err(_) => default_root,
    };
    let mut parsed = Args {
        root: canonical_default,
        ..Default::default()
    };
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        let (name, inline) = match arg.split_once('=') {
            Some((head, tail)) => (head, Some(tail.to_string())),
            None => (arg.as_str(), None),
        };
        match name {
            "--root" => {
                parsed.root = PathBuf::from(take_value(args, &mut index, inline, "--root")?);
            }
            "--today" => {
                parsed.today = Some(take_value(args, &mut index, inline, "--today")?);
            }
            "--private-register" => {
                parsed.private_register = PathBuf::from(take_value(
                    args,
                    &mut index,
                    inline,
                    "--private-register",
                )?);
            }
            "--max-review-age-days" => {
                let value = take_value(args, &mut index, inline, "--max-review-age-days")?;
                parsed.max_review_age_days = parse_int(value, "--max-review-age-days")?;
            }
            "--upcoming-days" => {
                let value = take_value(args, &mut index, inline, "--upcoming-days")?;
                parsed.upcoming_days = parse_int(value, "--upcoming-days")?;
            }
            "--require-decisions" | "--verbose" | "--self-test" if inline.is_some() => {
                eprintln!("error: argument {name}: ignored explicit argument");
                return Err(2);
            }
            "--require-decisions" => parsed.require_decisions = true,
            "--report" => {
                parsed.report = Some(PathBuf::from(take_value(
                    args,
                    &mut index,
                    inline,
                    "--report",
                )?));
            }
            "--verbose" => parsed.verbose = true,
            "--self-test" => parsed.self_test = true,
            "-h" | "--help" => {
                println!(
                    "usage: check-security-exceptions [--root ROOT] [--today TODAY] [--private-register PATH] [--max-review-age-days N] [--upcoming-days N] [--require-decisions] [--report PATH] [--verbose] [--self-test]"
                );
                return Err(0);
            }
            _ => {
                eprintln!("error: unrecognized arguments: {arg}");
                return Err(2);
            }
        }
        index += 1;
    }
    Ok(parsed)
}

fn run() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let parsed = match parse_args(&args) {
        Ok(value) => value,
        Err(0) => return ExitCode::SUCCESS,
        Err(code) => return ExitCode::from(code as u8),
    };
    if parsed.self_test {
        return self_test();
    }
    let today = match &parsed.today {
        Some(text) => match parse_date(text) {
            Some(date) => date,
            None => {
                eprintln!(
                    "error: --today must be YYYY-MM-DD, got {}",
                    py_repr(text)
                );
                return ExitCode::from(2);
            }
        },
        None => today_utc(),
    };
    let collected = match collect(
        &parsed.root,
        today,
        Some(parsed.private_register.as_path()),
        parsed.max_review_age_days,
        parsed.upcoming_days,
    ) {
        Ok(value) => value,
        Err(error) => {
            eprintln!("error: {error}");
            return ExitCode::from(2);
        }
    };
    let Collected {
        records,
        mut errors,
        expiring,
        actions,
    } = collected;
    let action_renders: HashSet<String> =
        actions.iter().map(ReviewAction::render).collect();
    for action in &actions {
        eprintln!(
            "::error title=Expired security exception::{}",
            action.render()
        );
    }
    for error in &errors {
        if !action_renders.contains(error) {
            eprintln!("::error::{error}");
        }
    }
    if parsed.require_decisions {
        for entry in &expiring {
            if entry.decision.is_empty() {
                eprintln!(
                    "::error title=Missing renewal decision::{}: {} expires {} without decision=renew|remove",
                    entry.check,
                    entry.identifier,
                    format_date(entry.expires)
                );
                errors.push("missing renewal decision".to_string());
            }
        }
    }
    if let Some(report_path) = &parsed.report {
        let payload = report(
            today,
            &records,
            &errors,
            &expiring,
            &actions,
            parsed.upcoming_days,
        );
        let mut body = match serde_json::to_string_pretty(&payload) {
            Ok(text) => text,
            Err(error) => {
                eprintln!("error: cannot write {}: {error}", report_path.display());
                return ExitCode::from(2);
            }
        };
        body.push('\n');
        if let Some(parent) = report_path.parent() {
            if !parent.as_os_str().is_empty() {
                if let Err(error) = fs::create_dir_all(parent) {
                    eprintln!("error: cannot write {}: {error}", report_path.display());
                    return ExitCode::from(2);
                }
            }
        }
        if let Err(error) = fs::write(report_path, &body) {
            eprintln!("error: cannot write {}: {error}", report_path.display());
            return ExitCode::from(2);
        }
    }
    if parsed.verbose {
        for entry in &expiring {
            let decision = if entry.decision.is_empty() {
                "undecided"
            } else {
                entry.decision.as_str()
            };
            println!(
                "upcoming: {}: {} expires {} ({} days, {})",
                entry.check,
                entry.identifier,
                format_date(entry.expires),
                entry.days_left,
                decision
            );
        }
    }
    println!(
        "{}",
        summary(&records, &errors, &expiring, parsed.upcoming_days)
    );
    if !errors.is_empty() {
        eprintln!(
            "\n{} invalid security exception(s); every suppression needs a scope, owner, justification, review date and future expiry",
            errors.len()
        );
        return ExitCode::FAILURE;
    }
    println!(
        "ok: {} exception(s) have a scope, owner, justification and future expiry as of {}; {} expiring soon",
        records.len(),
        format_date(today),
        expiring.len()
    );
    ExitCode::SUCCESS
}

fn main() -> ExitCode {
    run()
}
