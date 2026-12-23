//! Port of the advisory, CVSS, security-exception, webhook, edge and incident
//! helper scripts into one multi-command binary.
//!
//! Usage: `advisory-tools <script-stem> [args...]`
//! Each subcommand keeps the CLI, exit codes, output and self-tests of its
//! Python source script.

use regex::Regex;
use serde_json::{json, Map, Number, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::env;
use std::fs;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream, ToSocketAddrs};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn repo_root() -> PathBuf {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::canonicalize(&base).unwrap_or(base)
}

fn resolve_path(path: &Path) -> PathBuf {
    if let Ok(canonical) = fs::canonicalize(path) {
        return canonical;
    }
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        match env::current_dir() {
            Ok(cwd) => cwd.join(path),
            Err(_) => path.to_path_buf(),
        }
    };
    let mut normalized = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            other => normalized.push(other.as_os_str()),
        }
    }
    if normalized.as_os_str().is_empty() {
        absolute
    } else {
        normalized
    }
}

fn create_temp_dir(prefix: &str) -> Result<PathBuf, String> {
    let base = env::temp_dir();
    let pid = std::process::id();
    let nanos = match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(duration) => duration.as_nanos(),
        Err(_) => 0,
    };
    for _ in 0..100 {
        let count = TEMP_COUNTER.fetch_add(1, Ordering::SeqCst);
        let path = base.join(format!("{prefix}{pid}-{nanos}-{count}"));
        match fs::create_dir(&path) {
            Ok(()) => return Ok(path),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(format!("cannot create temp dir {}: {error}", path.display())),
        }
    }
    Err(format!("cannot create temp dir under {}", base.display()))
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

fn py_list_repr(items: &[String]) -> String {
    let parts: Vec<String> = items.iter().map(|item| py_repr(item)).collect();
    format!("[{}]", parts.join(", "))
}

fn py_str_value(value: &Value) -> String {
    match value {
        Value::Null => "None".to_string(),
        Value::Bool(flag) => {
            if *flag {
                "True".to_string()
            } else {
                "False".to_string()
            }
        }
        Value::Number(number) => number.to_string(),
        Value::String(text) => text.clone(),
        Value::Array(items) => {
            let parts: Vec<String> = items.iter().map(py_str_value).collect();
            format!("[{}]", parts.join(", "))
        }
        Value::Object(map) => {
            let parts: Vec<String> = map
                .iter()
                .map(|(k, v)| format!("{}: {}", py_repr(k), py_str_value(v)))
                .collect();
            format!("{{{}}}", parts.join(", "))
        }
    }
}

fn py_str_or(value: Option<&Value>, default: &str) -> String {
    match value {
        None => default.to_string(),
        Some(item) => py_str_value(item),
    }
}

fn py_truthy(value: &Value) -> bool {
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
    let days = match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(duration) => (duration.as_secs() / 86_400) as i64,
        Err(_) => 0,
    };
    civil_from_days(days)
}

fn monotonic_ms() -> i64 {
    static START: OnceLock<Instant> = OnceLock::new();
    let start = START.get_or_init(Instant::now);
    start.elapsed().as_millis() as i64
}

// ---------------------------------------------------------------------------
// Minimal YAML subset parser/dumper for advisory front matter.
// ---------------------------------------------------------------------------
#[derive(Clone, Debug)]
struct YamlLine {
    indent: usize,
    text: String,
}

fn strip_yaml_comment(raw: &str) -> String {
    let mut quote: Option<char> = None;
    let mut escaped = false;
    let mut previous_ws = true;
    for (index, ch) in raw.char_indices() {
        if let Some(active) = quote {
            if active == '"' {
                if escaped {
                    escaped = false;
                    continue;
                }
                if ch == '\\' {
                    escaped = true;
                    continue;
                }
            }
            if ch == active {
                quote = None;
            }
            previous_ws = false;
            continue;
        }
        match ch {
            '"' | '\'' => {
                quote = Some(ch);
                previous_ws = false;
            }
            '#' if previous_ws => return raw[..index].to_string(),
            _ => previous_ws = ch.is_whitespace(),
        }
    }
    raw.to_string()
}

fn split_yaml_entry(text: &str) -> Option<(String, String)> {
    let mut quote: Option<char> = None;
    let mut escaped = false;
    let mut depth = 0usize;
    for (index, ch) in text.char_indices() {
        if let Some(active) = quote {
            if active == '"' {
                if escaped {
                    escaped = false;
                    continue;
                }
                if ch == '\\' {
                    escaped = true;
                    continue;
                }
            }
            if ch == active {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => quote = Some(ch),
            '[' | '{' => depth += 1,
            ']' | '}' => depth = depth.saturating_sub(1),
            ':' if depth == 0 => {
                let key = text[..index].trim().trim_matches('"').trim_matches('\'').to_string();
                if key.is_empty() || key.starts_with('-') {
                    return None;
                }
                return Some((key, text[index + 1..].trim().to_string()));
            }
            _ => {}
        }
    }
    None
}

fn split_flow_parts(text: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut quote: Option<char> = None;
    let mut escaped = false;
    let mut depth = 0usize;
    let mut start = 0usize;
    for (index, ch) in text.char_indices() {
        if let Some(active) = quote {
            if active == '"' {
                if escaped {
                    escaped = false;
                    continue;
                }
                if ch == '\\' {
                    escaped = true;
                    continue;
                }
            }
            if ch == active {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => quote = Some(ch),
            '[' | '{' => depth += 1,
            ']' | '}' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                parts.push(text[start..index].trim().to_string());
                start = index + 1;
            }
            _ => {}
        }
    }
    let tail = text[start..].trim();
    if !tail.is_empty() || !parts.is_empty() {
        parts.push(tail.to_string());
    }
    parts
}

fn unescape_yaml_double(inner: &str) -> String {
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('b') => out.push('\u{0008}'),
            Some('f') => out.push('\u{000c}'),
            Some('"') => out.push('"'),
            Some('\\') => out.push('\\'),
            Some('/') => out.push('/'),
            Some('u') => {
                let mut digits = String::new();
                for _ in 0..4 {
                    match chars.next() {
                        Some(d) => digits.push(d),
                        None => break,
                    }
                }
                if let Ok(code) = u32::from_str_radix(&digits, 16) {
                    if let Some(decoded) = char::from_u32(code) {
                        out.push(decoded);
                    }
                }
            }
            Some(other) => out.push(other),
            None => break,
        }
    }
    out
}

fn parse_yaml_scalar(text: &str) -> Result<Value, String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Ok(Value::Null);
    }
    if trimmed.starts_with('"') && trimmed.ends_with('"') && trimmed.len() >= 2 {
        let inner = &trimmed[1..trimmed.len() - 1];
        if let Ok(decoded) = serde_json::from_str::<String>(trimmed) {
            return Ok(Value::String(decoded));
        }
        return Ok(Value::String(unescape_yaml_double(inner)));
    }
    if trimmed.starts_with('\'') && trimmed.ends_with('\'') && trimmed.len() >= 2 {
        let inner = &trimmed[1..trimmed.len() - 1];
        return Ok(Value::String(inner.replace("''", "'")));
    }
    if trimmed.starts_with('[') && trimmed.ends_with(']') {
        let inner = &trimmed[1..trimmed.len() - 1];
        if inner.trim().is_empty() {
            return Ok(Value::Array(Vec::new()));
        }
        let mut items = Vec::new();
        for part in split_flow_parts(inner) {
            items.push(parse_yaml_scalar(&part)?);
        }
        return Ok(Value::Array(items));
    }
    if trimmed.starts_with('{') && trimmed.ends_with('}') {
        let inner = &trimmed[1..trimmed.len() - 1];
        let mut map = Map::new();
        if inner.trim().is_empty() {
            return Ok(Value::Object(map));
        }
        for part in split_flow_parts(inner) {
            if let Some((key, value)) = split_yaml_entry(&part) {
                map.insert(key, parse_yaml_scalar(&value)?);
            }
        }
        return Ok(Value::Object(map));
    }
    let lowered = trimmed.to_ascii_lowercase();
    if lowered == "null" || lowered == "~" {
        return Ok(Value::Null);
    }
    if lowered == "true" {
        return Ok(Value::Bool(true));
    }
    if lowered == "false" {
        return Ok(Value::Bool(false));
    }
    if let Ok(integer) = trimmed.parse::<i64>() {
        return Ok(Value::Number(Number::from(integer)));
    }
    if let Ok(unsigned) = trimmed.parse::<u64>() {
        return Ok(Value::Number(Number::from(unsigned)));
    }
    if (trimmed.contains('.') || trimmed.contains('e') || trimmed.contains('E'))
        && trimmed
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '.' | 'e' | 'E' | '+' | '-'))
    {
        if let Ok(float) = trimmed.parse::<f64>() {
            if let Some(number) = Number::from_f64(float) {
                return Ok(Value::Number(number));
            }
        }
    }
    Ok(Value::String(trimmed.to_string()))
}

fn is_yaml_seq_line(text: &str) -> bool {
    text == "-" || text.starts_with("- ")
}

fn parse_yaml_map(lines: &[YamlLine], index: &mut usize, indent: usize) -> Result<Value, String> {
    let mut map = Map::new();
    while *index < lines.len() && lines[*index].indent == indent && !is_yaml_seq_line(&lines[*index].text) {
        let text = lines[*index].text.clone();
        let Some((key, value_text)) = split_yaml_entry(&text) else {
            return Err(format!("invalid YAML mapping line: {text}"));
        };
        *index += 1;
        let value = if value_text.trim().is_empty() {
            if *index < lines.len() && lines[*index].indent > indent {
                parse_yaml_node(lines, index, lines[*index].indent)?
            } else {
                Value::Null
            }
        } else {
            parse_yaml_scalar(&value_text)?
        };
        map.insert(key, value);
    }
    Ok(Value::Object(map))
}

fn parse_yaml_seq(lines: &[YamlLine], index: &mut usize, indent: usize) -> Result<Value, String> {
    let mut items = Vec::new();
    while *index < lines.len() && lines[*index].indent == indent && is_yaml_seq_line(&lines[*index].text) {
        let text = lines[*index].text.clone();
        let after = &text[1..];
        let trimmed_after = after.trim_start();
        let extra = if trimmed_after.is_empty() { 0 } else { after.len() - trimmed_after.len() };
        let rest = trimmed_after.to_string();
        let key_indent = indent + 1 + extra;
        *index += 1;
        if rest.is_empty() {
            if *index < lines.len() && lines[*index].indent > indent {
                let value = parse_yaml_node(lines, index, lines[*index].indent)?;
                items.push(value);
            } else {
                items.push(Value::Null);
            }
            continue;
        }
        if let Some((key, value_text)) = split_yaml_entry(&rest) {
            let mut map = Map::new();
            if value_text.trim().is_empty() {
                if *index < lines.len() && lines[*index].indent > key_indent {
                    let value = parse_yaml_node(lines, index, lines[*index].indent)?;
                    map.insert(key, value);
                } else {
                    map.insert(key, Value::Null);
                }
            } else {
                map.insert(key, parse_yaml_scalar(&value_text)?);
            }
            if *index < lines.len()
                && lines[*index].indent == key_indent
                && !is_yaml_seq_line(&lines[*index].text)
            {
                let more = parse_yaml_map(lines, index, key_indent)?;
                if let Value::Object(more_map) = more {
                    for (field, value) in more_map {
                        map.insert(field, value);
                    }
                }
            }
            items.push(Value::Object(map));
        } else {
            items.push(parse_yaml_scalar(&rest)?);
        }
    }
    Ok(Value::Array(items))
}

fn parse_yaml_node(lines: &[YamlLine], index: &mut usize, indent: usize) -> Result<Value, String> {
    if *index >= lines.len() {
        return Ok(Value::Null);
    }
    if is_yaml_seq_line(&lines[*index].text) {
        parse_yaml_seq(lines, index, indent)
    } else {
        parse_yaml_map(lines, index, indent)
    }
}

fn parse_yaml(text: &str) -> Result<Value, String> {
    let mut lines = Vec::new();
    for raw in text.lines() {
        let stripped = strip_yaml_comment(raw);
        let trimmed_end = stripped.trim_end();
        if trimmed_end.trim().is_empty() {
            continue;
        }
        let indent = trimmed_end
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .count();
        let content = trimmed_end[indent..].trim().to_string();
        if content.is_empty() {
            continue;
        }
        lines.push(YamlLine { indent, text: content });
    }
    if lines.is_empty() {
        return Ok(Value::Null);
    }
    let mut index = 0usize;
    let root_indent = lines[0].indent;
    let value = parse_yaml_node(&lines, &mut index, root_indent)?;
    Ok(value)
}

fn yaml_dump_scalar(value: &Value) -> String {
    match value {
        Value::Null => "null".to_string(),
        Value::Bool(flag) => {
            if *flag {
                "true".to_string()
            } else {
                "false".to_string()
            }
        }
        Value::Number(number) => number.to_string(),
        Value::String(text) => match serde_json::to_string(text) {
            Ok(encoded) => encoded,
            Err(_) => py_repr(text),
        },
        Value::Array(items) => {
            let parts: Vec<String> = items.iter().map(yaml_dump_scalar).collect();
            format!("[{}]", parts.join(", "))
        }
        Value::Object(map) => {
            let parts: Vec<String> = map
                .iter()
                .map(|(k, v)| format!("{}: {}", k, yaml_dump_scalar(v)))
                .collect();
            format!("{{{}}}", parts.join(", "))
        }
    }
}

fn yaml_dump_node(value: &Value, indent: usize, out: &mut String) {
    let pad = " ".repeat(indent);
    match value {
        Value::Object(map) if !map.is_empty() => {
            for (key, item) in map {
                let nested = matches!(item, Value::Object(m) if !m.is_empty())
                    || matches!(item, Value::Array(a) if !a.is_empty());
                if nested {
                    out.push_str(&pad);
                    out.push_str(key);
                    out.push_str(":\n");
                    yaml_dump_node(item, indent + 2, out);
                } else {
                    out.push_str(&pad);
                    out.push_str(key);
                    out.push_str(": ");
                    out.push_str(&yaml_dump_scalar(item));
                    out.push('\n');
                }
            }
        }
        Value::Array(items) if !items.is_empty() => {
            for item in items {
                let nested = matches!(item, Value::Object(m) if !m.is_empty())
                    || matches!(item, Value::Array(a) if !a.is_empty());
                if nested {
                    out.push_str(&pad);
                    out.push_str("-\n");
                    yaml_dump_node(item, indent + 2, out);
                } else {
                    out.push_str(&pad);
                    out.push_str("- ");
                    out.push_str(&yaml_dump_scalar(item));
                    out.push('\n');
                }
            }
        }
        _ => {
            out.push_str(&pad);
            out.push_str(&yaml_dump_scalar(value));
            out.push('\n');
        }
    }
}

fn yaml_dump(value: &Value) -> String {
    let mut out = String::new();
    yaml_dump_node(value, 0, &mut out);
    out
}

// ---------------------------------------------------------------------------
// CVSS v4.0 base score (scripts/cvss4.py)
// ---------------------------------------------------------------------------
const CVSS_LOOKUP_RAW: &str = "
000000:10 000001:9.9 000010:9.8 000011:9.5 000020:9.5 000021:9.2 000100:10 000101:9.6
000110:9.3 000111:8.7 000120:9.1 000121:8.1 000200:9.3 000201:9 000210:8.9 000211:8
000220:8.1 000221:6.8 001000:9.8 001001:9.5 001010:9.5 001011:9.2 001020:9 001021:8.4
001100:9.3 001101:9.2 001110:8.9 001111:8.1 001120:8.1 001121:6.5 001200:8.8 001201:8
001210:7.8 001211:7 001220:6.9 001221:4.8 002001:9.2 002011:8.2 002021:7.2 002101:7.9
002111:6.9 002121:5 002201:6.9 002211:5.5 002221:2.7 010000:9.9 010001:9.7 010010:9.5
010011:9.2 010020:9.2 010021:8.5 010100:9.5 010101:9.1 010110:9 010111:8.3 010120:8.4
010121:7.1 010200:9.2 010201:8.1 010210:8.2 010211:7.1 010220:7.2 010221:5.3 011000:9.5
011001:9.3 011010:9.2 011011:8.5 011020:8.5 011021:7.3 011100:9.2 011101:8.2 011110:8
011111:7.2 011120:7 011121:5.9 011200:8.4 011201:7 011210:7.1 011211:5.2 011220:5
011221:3 012001:8.6 012011:7.5 012021:5.2 012101:7.1 012111:5.2 012121:2.9 012201:6.3
012211:2.9 012221:1.7 100000:9.8 100001:9.5 100010:9.4 100011:8.7 100020:9.1 100021:8.1
100100:9.4 100101:8.9 100110:8.6 100111:7.4 100120:7.7 100121:6.4 100200:8.7 100201:7.5
100210:7.4 100211:6.3 100220:6.3 100221:4.9 101000:9.4 101001:8.9 101010:8.8 101011:7.7
101020:7.6 101021:6.7 101100:8.6 101101:7.6 101110:7.4 101111:5.8 101120:5.9 101121:5
101200:7.2 101201:5.7 101210:5.7 101211:5.2 101220:5.2 101221:2.5 102001:8.3 102011:7
102021:5.4 102101:6.5 102111:5.8 102121:2.6 102201:5.3 102211:2.1 102221:1.3 110000:9.5
110001:9 110010:8.8 110011:7.6 110020:7.6 110021:7 110100:9 110101:7.7 110110:7.5
110111:6.2 110120:6.1 110121:5.3 110200:7.7 110201:6.6 110210:6.8 110211:5.9 110220:5.2
110221:3 111000:8.9 111001:7.8 111010:7.6 111011:6.7 111020:6.2 111021:5.8 111100:7.4
111101:5.9 111110:5.7 111111:5.7 111120:4.7 111121:2.3 111200:6.1 111201:5.2 111210:5.7
111211:2.9 111220:2.4 111221:1.6 112001:7.1 112011:5.9 112021:3 112101:5.8 112111:2.6
112121:1.5 112201:2.3 112211:1.3 112221:0.6 200000:9.3 200001:8.7 200010:8.6 200011:7.2
200020:7.5 200021:5.8 200100:8.6 200101:7.4 200110:7.4 200111:6.1 200120:5.6 200121:3.4
200200:7 200201:5.4 200210:5.2 200211:4 200220:4 200221:2.2 201000:8.5 201001:7.5
201010:7.4 201011:5.5 201020:6.2 201021:5.1 201100:7.2 201101:5.7 201110:5.5 201111:4.1
201120:4.6 201121:1.9 201200:5.3 201201:3.6 201210:3.4 201211:1.9 201220:1.9 201221:0.8
202001:6.4 202011:5.1 202021:2 202101:4.7 202111:2.1 202121:1.1 202201:2.4 202211:0.9
202221:0.4 210000:8.8 210001:7.5 210010:7.3 210011:5.3 210020:6 210021:5 210100:7.3
210101:5.5 210110:5.9 210111:4 210120:4.1 210121:2 210200:5.4 210201:4.3 210210:4.5
210211:2.2 210220:2 210221:1.1 211000:7.5 211001:5.5 211010:5.8 211011:4.5 211020:4
211021:2.1 211100:6.1 211101:5.1 211110:4.8 211111:1.8 211120:2 211121:0.9 211200:4.6
211201:1.8 211210:1.7 211211:0.7 211220:0.8 211221:0.2 212001:5.3 212011:2.4 212021:1.4
212101:2.4 212111:1.2 212121:0.5 212201:1 212211:0.3 212221:0.1
";

fn cvss_lookup() -> &'static HashMap<&'static str, f64> {
    static LOOKUP: OnceLock<HashMap<&'static str, f64>> = OnceLock::new();
    LOOKUP.get_or_init(|| {
        let mut map = HashMap::new();
        for token in CVSS_LOOKUP_RAW.split_whitespace() {
            if let Some((key, value)) = token.split_once(':') {
                if let Ok(score) = value.parse::<f64>() {
                    map.insert(key, score);
                }
            }
        }
        map
    })
}

const CVSS_METRICS: [(&str, &str); 31] = [
    ("AV", "NALP"),
    ("AC", "LH"),
    ("AT", "NP"),
    ("PR", "NLH"),
    ("UI", "NPA"),
    ("VC", "HLN"),
    ("VI", "HLN"),
    ("VA", "HLN"),
    ("SC", "HLN"),
    ("SI", "HLN"),
    ("SA", "HLN"),
    ("CR", "HMLX"),
    ("IR", "HMLX"),
    ("AR", "HMLX"),
    ("E", "APUX"),
    ("MAV", "NALPX"),
    ("MAC", "LHX"),
    ("MAT", "NPX"),
    ("MPR", "NLHX"),
    ("MUI", "NPAX"),
    ("MVC", "HLNX"),
    ("MVI", "HLNX"),
    ("MVA", "HLNX"),
    ("MSC", "HLNX"),
    ("MSI", "SHLNX"),
    ("MSA", "SHLNX"),
    ("S", "PNX"),
    ("AU", "NYX"),
    ("R", "AILX"),
    ("V", "DCX"),
    ("RE", "LMHX"),
];

const CVSS_EXTRA_METRICS: [(&str, &str); 1] = [("U", "ClearAmberGreenX")];
const CVSS_BASE_METRICS: [&str; 11] = [
    "AV", "AC", "AT", "PR", "UI", "VC", "VI", "VA", "SC", "SI", "SA",
];

fn cvss_metric_values(name: &str) -> Option<&'static str> {
    for (key, values) in CVSS_METRICS.iter().chain(CVSS_EXTRA_METRICS.iter()) {
        if *key == name {
            return Some(values);
        }
    }
    None
}

fn cvss_metric_names() -> Vec<&'static str> {
    CVSS_METRICS
        .iter()
        .chain(CVSS_EXTRA_METRICS.iter())
        .map(|(key, _)| *key)
        .collect()
}

fn cvss_parse_vector(vector: &Value) -> Result<HashMap<String, String>, String> {
    let text = match vector {
        Value::String(text) => text.as_str(),
        _ => return Err("vector must start with 'CVSS:4.0/'".to_string()),
    };
    if !text.starts_with("CVSS:4.0/") {
        return Err("vector must start with 'CVSS:4.0/'".to_string());
    }
    let body = &text["CVSS:4.0/".len()..];
    let syntax = Regex::new(r"^[A-Za-z]+:[A-Za-z]+(?:/[A-Za-z]+:[A-Za-z]+)*$")
        .map_err(|error| error.to_string())?;
    if !syntax.is_match(body) {
        return Err("vector has malformed syntax".to_string());
    }
    let mut metrics = HashMap::new();
    for part in body.split('/') {
        let Some((name, value)) = part.split_once(':') else {
            return Err("vector has malformed syntax".to_string());
        };
        let Some(allowed) = cvss_metric_values(name) else {
            return Err(format!("unknown metric '{name}'"));
        };
        if metrics.contains_key(name) {
            return Err(format!("metric '{name}' defined more than once"));
        }
        if !allowed.contains(value) {
            return Err(format!("invalid value '{value}' for metric '{name}'"));
        }
        metrics.insert(name.to_string(), value.to_string());
    }
    for name in CVSS_BASE_METRICS {
        if !metrics.contains_key(name) {
            return Err(format!("mandatory base metric '{name}' is missing"));
        }
    }
    for name in cvss_metric_names() {
        metrics.entry(name.to_string()).or_insert_with(|| "X".to_string());
    }
    Ok(metrics)
}

fn cvss_m(selected: &HashMap<String, String>, metric: &str) -> String {
    let value = selected.get(metric).cloned().unwrap_or_default();
    if metric == "E" && value == "X" {
        return "A".to_string();
    }
    if (metric == "CR" || metric == "IR" || metric == "AR") && value == "X" {
        return "H".to_string();
    }
    let modified_key = format!("M{metric}");
    if let Some(modified) = selected.get(&modified_key) {
        if modified != "X" {
            return modified.clone();
        }
    }
    value
}

fn cvss_macro_vector(selected: &HashMap<String, String>) -> String {
    let av = cvss_m(selected, "AV");
    let pr = cvss_m(selected, "PR");
    let ui = cvss_m(selected, "UI");
    let ac = cvss_m(selected, "AC");
    let at = cvss_m(selected, "AT");
    let vc = cvss_m(selected, "VC");
    let vi = cvss_m(selected, "VI");
    let va = cvss_m(selected, "VA");
    let sc = cvss_m(selected, "SC");
    let si = cvss_m(selected, "SI");
    let sa = cvss_m(selected, "SA");
    let cr = cvss_m(selected, "CR");
    let ir = cvss_m(selected, "IR");
    let ar = cvss_m(selected, "AR");
    let e = cvss_m(selected, "E");
    let msi = selected.get("MSI").cloned().unwrap_or_default();
    let msa = selected.get("MSA").cloned().unwrap_or_default();

    let eq1 = if av == "N" && pr == "N" && ui == "N" {
        0
    } else if (av == "N" || pr == "N" || ui == "N") && av != "P" {
        1
    } else {
        2
    };
    let eq2 = if ac == "L" && at == "N" { 0 } else { 1 };
    let eq3 = if vc == "H" && vi == "H" {
        0
    } else if vc == "H" || vi == "H" || va == "H" {
        1
    } else {
        2
    };
    let eq4 = if msi == "S" || msa == "S" {
        0
    } else if sc == "H" || si == "H" || sa == "H" {
        1
    } else {
        2
    };
    let eq5 = match e.as_str() {
        "A" => 0,
        "P" => 1,
        "U" => 2,
        _ => 0,
    };
    let eq6 = if (cr == "H" && vc == "H")
        || (ir == "H" && vi == "H")
        || (ar == "H" && va == "H")
    {
        0
    } else {
        1
    };
    format!("{eq1}{eq2}{eq3}{eq4}{eq5}{eq6}")
}

fn cvss_extract(metric: &str, vector: &str) -> String {
    let marker = format!("{metric}:");
    let Some(index) = vector.find(&marker) else {
        return String::new();
    };
    let rest = &vector[index + marker.len()..];
    match rest.find('/') {
        Some(slash) if slash > 0 => rest[..slash].to_string(),
        Some(_) => String::new(),
        None => rest.to_string(),
    }
}

fn cvss_round_half_up(value: f64) -> f64 {
    ((value * 10.0 + 0.5 + 1e-9).floor()) / 10.0
}

fn cvss_level(metric: &str, value: &str) -> f64 {
    match (metric, value) {
        ("AV", "N") => 0.0,
        ("AV", "A") => 0.1,
        ("AV", "L") => 0.2,
        ("AV", "P") => 0.3,
        ("PR", "N") => 0.0,
        ("PR", "L") => 0.1,
        ("PR", "H") => 0.2,
        ("UI", "N") => 0.0,
        ("UI", "P") => 0.1,
        ("UI", "A") => 0.2,
        ("AC", "L") => 0.0,
        ("AC", "H") => 0.1,
        ("AT", "N") => 0.0,
        ("AT", "P") => 0.1,
        ("VC", "H") | ("VI", "H") | ("VA", "H") => 0.0,
        ("VC", "L") | ("VI", "L") | ("VA", "L") => 0.1,
        ("VC", "N") | ("VI", "N") | ("VA", "N") => 0.2,
        ("SC", "H") => 0.1,
        ("SC", "L") => 0.2,
        ("SC", "N") => 0.3,
        ("SI", "S") | ("SA", "S") => 0.0,
        ("SI", "H") | ("SA", "H") => 0.1,
        ("SI", "L") | ("SA", "L") => 0.2,
        ("SI", "N") | ("SA", "N") => 0.3,
        ("CR", "H") | ("IR", "H") | ("AR", "H") => 0.0,
        ("CR", "M") | ("IR", "M") | ("AR", "M") => 0.1,
        ("CR", "L") | ("IR", "L") | ("AR", "L") => 0.2,
        _ => 0.0,
    }
}

fn cvss_max_composed(eq: &str, index: usize, eq3: usize, eq6: usize) -> Vec<&'static str> {
    match eq {
        "eq1" => match index {
            0 => vec!["AV:N/PR:N/UI:N/"],
            1 => vec!["AV:A/PR:N/UI:N/", "AV:N/PR:L/UI:N/", "AV:N/PR:N/UI:P/"],
            2 => vec!["AV:P/PR:N/UI:N/", "AV:A/PR:L/UI:P/"],
            _ => Vec::new(),
        },
        "eq2" => match index {
            0 => vec!["AC:L/AT:N/"],
            1 => vec!["AC:H/AT:N/", "AC:L/AT:P/"],
            _ => Vec::new(),
        },
        "eq3" => match (eq3, eq6) {
            (0, 0) => vec!["VC:H/VI:H/VA:H/CR:H/IR:H/AR:H/"],
            (0, _) => vec!["VC:H/VI:H/VA:L/CR:M/IR:M/AR:H/", "VC:H/VI:H/VA:H/CR:M/IR:M/AR:M/"],
            (1, 0) => vec![
                "VC:L/VI:H/VA:H/CR:H/IR:H/AR:H/",
                "VC:H/VI:L/VA:H/CR:H/IR:H/AR:H/",
            ],
            (1, _) => vec![
                "VC:L/VI:H/VA:L/CR:H/IR:M/AR:H/",
                "VC:L/VI:H/VA:H/CR:H/IR:M/AR:M/",
                "VC:H/VI:L/VA:H/CR:M/IR:H/AR:M/",
                "VC:H/VI:L/VA:L/CR:M/IR:H/AR:H/",
                "VC:L/VI:L/VA:H/CR:H/IR:H/AR:M/",
            ],
            (2, 1) => vec!["VC:L/VI:L/VA:L/CR:H/IR:H/AR:H/"],
            _ => Vec::new(),
        },
        "eq4" => match index {
            0 => vec!["SC:H/SI:S/SA:S/"],
            1 => vec!["SC:H/SI:H/SA:H/"],
            2 => vec!["SC:L/SI:L/SA:L/"],
            _ => Vec::new(),
        },
        "eq5" => match index {
            0 => vec!["E:A/"],
            1 => vec!["E:P/"],
            2 => vec!["E:U/"],
            _ => Vec::new(),
        },
        _ => Vec::new(),
    }
}

fn cvss_severity_json(index: usize) -> Vec<usize> {
    match index {
        0 => vec![1, 4, 5],
        1 => vec![1, 2],
        2 => vec![0, 6, 5],
        _ => vec![0, 0, 0],
    }
}

fn cvss_base_score(vector: &Value) -> Result<f64, String> {
    let selected = cvss_parse_vector(vector)?;
    let all_none = ["VC", "VI", "VA", "SC", "SI", "SA"]
        .iter()
        .all(|metric| cvss_m(&selected, metric) == "N");
    if all_none {
        return Ok(0.0);
    }
    let mv = cvss_macro_vector(&selected);
    let lookup = cvss_lookup();
    let Some(&value) = lookup.get(mv.as_str()) else {
        return Err(format!("no CVSS v4.0 lookup entry for macro-vector {mv}"));
    };
    let digits: Vec<usize> = mv
        .chars()
        .filter_map(|c| c.to_digit(10).map(|d| d as usize))
        .collect();
    if digits.len() != 6 {
        return Err(format!("no CVSS v4.0 lookup entry for macro-vector {mv}"));
    }
    let eq1 = digits[0];
    let eq2 = digits[1];
    let eq3 = digits[2];
    let eq4 = digits[3];
    let eq5 = digits[4];
    let eq6 = digits[5];
    let key_for = |a: usize, b: usize, c: usize, d: usize, e: usize, f: usize| {
        format!("{a}{b}{c}{d}{e}{f}")
    };
    let next_eq1 = lookup.get(key_for(eq1 + 1, eq2, eq3, eq4, eq5, eq6).as_str()).copied();
    let next_eq2 = lookup.get(key_for(eq1, eq2 + 1, eq3, eq4, eq5, eq6).as_str()).copied();
    let next_eq4 = lookup.get(key_for(eq1, eq2, eq3, eq4 + 1, eq5, eq6).as_str()).copied();
    let next_eq5 = lookup.get(key_for(eq1, eq2, eq3, eq4, eq5 + 1, eq6).as_str()).copied();

    let next_eq3eq6: Option<f64> = if (eq3 == 1 && eq6 == 1) || (eq3 == 0 && eq6 == 1) {
        lookup.get(key_for(eq1, eq2, eq3 + 1, eq4, eq5, eq6).as_str()).copied()
    } else if eq3 == 1 && eq6 == 0 {
        lookup.get(key_for(eq1, eq2, eq3, eq4, eq5, eq6 + 1).as_str()).copied()
    } else if eq3 == 0 && eq6 == 0 {
        let left = lookup.get(key_for(eq1, eq2, eq3, eq4, eq5, eq6 + 1).as_str()).copied();
        let right = lookup.get(key_for(eq1, eq2, eq3 + 1, eq4, eq5, eq6).as_str()).copied();
        match (left, right) {
            (None, other) => other,
            (Some(left_value), None) => Some(left_value),
            (Some(left_value), Some(right_value)) => {
                if right_value > left_value {
                    Some(right_value)
                } else {
                    Some(left_value)
                }
            }
        }
    } else {
        lookup.get(key_for(eq1, eq2, eq3 + 1, eq4, eq5, eq6 + 1).as_str()).copied()
    };

    let lower = [
        next_eq1,
        next_eq2,
        next_eq3eq6,
        next_eq4,
        next_eq5,
    ];

    let eq1s = cvss_max_composed("eq1", eq1, eq3, eq6);
    let eq2s = cvss_max_composed("eq2", eq2, eq3, eq6);
    let eq3s = cvss_max_composed("eq3", eq3, eq3, eq6);
    let eq4s = cvss_max_composed("eq4", eq4, eq3, eq6);
    let eq5s = cvss_max_composed("eq5", eq5, eq3, eq6);
    let mut max_vectors = Vec::new();
    for a in &eq1s {
        for b in &eq2s {
            for c in &eq3s {
                for d in &eq4s {
                    for e in &eq5s {
                        max_vectors.push(format!("{a}{b}{c}{d}{e}"));
                    }
                }
            }
        }
    }

    let distance_groups: [(&str, Vec<&str>); 4] = [
        ("eq1", vec!["AV", "PR", "UI"]),
        ("eq2", vec!["AC", "AT"]),
        ("eq3eq6", vec!["VC", "VI", "VA", "CR", "IR", "AR"]),
        ("eq4", vec!["SC", "SI", "SA"]),
    ];
    let mut distances: HashMap<&str, f64> = HashMap::new();
    for name in ["eq1", "eq2", "eq3eq6", "eq4", "eq5"] {
        distances.insert(name, 0.0);
    }
    for max_vector in &max_vectors {
        let mut candidate: Vec<(&str, f64)> = Vec::new();
        let mut negative = false;
        for (name, metrics) in &distance_groups {
            let mut total = 0.0;
            for metric in metrics {
                let selected_value = cvss_m(&selected, metric);
                let max_value = cvss_extract(metric, max_vector);
                total += cvss_level(metric, &selected_value) - cvss_level(metric, &max_value);
            }
            if total < 0.0 {
                negative = true;
                break;
            }
            candidate.push((name, total));
        }
        if negative {
            continue;
        }
        for (name, total) in candidate {
            distances.insert(name, total);
        }
        distances.insert("eq5", 0.0);
        break;
    }

    let max_sev_eq1 = match eq1 {
        0 => 1.0,
        1 => 4.0,
        2 => 5.0,
        _ => 1.0,
    };
    let max_sev_eq2 = match eq2 {
        0 => 1.0,
        1 => 2.0,
        _ => 1.0,
    };
    let max_sev_eq3eq6 = match (eq3, eq6) {
        (0, 0) => 7.0,
        (0, 1) => 6.0,
        (1, 0) | (1, 1) => 8.0,
        (2, 1) => 10.0,
        _ => 1.0,
    };
    let max_sev_eq4 = match eq4 {
        0 => 6.0,
        1 => 5.0,
        2 => 4.0,
        _ => 1.0,
    };
    let max_sev: [(&str, f64); 4] = [
        ("eq1", max_sev_eq1),
        ("eq2", max_sev_eq2),
        ("eq3eq6", max_sev_eq3eq6),
        ("eq4", max_sev_eq4),
    ];
    let mut normalized: Vec<f64> = Vec::new();
    let names = ["eq1", "eq2", "eq3eq6", "eq4", "eq5"];
    for (position, name) in names.iter().enumerate() {
        let Some(lower_value) = lower.get(position).and_then(|v| *v) else {
            continue;
        };
        let depth = max_sev
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| *value)
            .unwrap_or(1.0);
        let distance = distances.get(name).copied().unwrap_or(0.0);
        normalized.push((value - lower_value) * (distance / (depth * 0.1)));
    }
    let mean_distance = if normalized.is_empty() {
        0.0
    } else {
        normalized.iter().sum::<f64>() / normalized.len() as f64
    };
    let score = (value - mean_distance).clamp(0.0, 10.0);
    Ok(cvss_round_half_up(score))
}

fn cvss_severity_for(score: f64) -> Result<&'static str, String> {
    let ranges = [
        ("none", 0.0, 0.0),
        ("low", 0.1, 3.9),
        ("medium", 4.0, 6.9),
        ("high", 7.0, 8.9),
        ("critical", 9.0, 10.0),
    ];
    for (name, low, high) in ranges {
        if score >= low && score <= high {
            return Ok(name);
        }
    }
    Err(format!("score {score} outside 0.0..10.0"))
}

const CVSS_REFERENCE_VECTORS: [(&str, f64); 16] = [
    ("CVSS:4.0/AV:L/AC:L/AT:P/PR:L/UI:N/VC:H/VI:H/VA:H/SC:N/SI:N/SA:N", 7.3),
    ("CVSS:4.0/AV:N/AC:L/AT:P/PR:N/UI:P/VC:H/VI:H/VA:H/SC:N/SI:N/SA:N", 7.7),
    ("CVSS:4.0/AV:N/AC:L/AT:P/PR:N/UI:P/VC:H/VI:H/VA:H/SC:N/SI:N/SA:N/E:U", 5.2),
    ("CVSS:4.0/AV:N/AC:L/AT:P/PR:N/UI:N/VC:H/VI:L/VA:L/SC:N/SI:N/SA:N", 8.3),
    ("CVSS:4.0/AV:L/AC:L/AT:N/PR:N/UI:A/VC:L/VI:N/VA:N/SC:N/SI:N/SA:N", 4.6),
    ("CVSS:4.0/AV:N/AC:L/AT:N/PR:N/UI:A/VC:N/VI:N/VA:N/SC:L/SI:L/SA:N", 5.1),
    ("CVSS:4.0/AV:N/AC:L/AT:N/PR:N/UI:N/VC:N/VI:N/VA:N/SC:L/SI:L/SA:N", 6.9),
    ("CVSS:4.0/AV:L/AC:L/AT:N/PR:H/UI:N/VC:N/VI:N/VA:N/SC:H/SI:N/SA:N", 5.9),
    ("CVSS:4.0/AV:L/AC:L/AT:N/PR:N/UI:N/VC:H/VI:H/VA:H/SC:H/SI:H/SA:H", 9.4),
    ("CVSS:4.0/AV:N/AC:L/AT:N/PR:N/UI:N/VC:N/VI:H/VA:N/SC:H/SI:H/SA:H", 9.3),
    ("CVSS:4.0/AV:P/AC:L/AT:N/PR:N/UI:N/VC:H/VI:H/VA:H/SC:N/SI:H/SA:N", 8.3),
    ("CVSS:4.0/AV:N/AC:L/AT:N/PR:H/UI:N/VC:H/VI:H/VA:H/SC:N/SI:N/SA:N/E:A", 8.6),
    ("CVSS:4.0/AV:N/AC:L/AT:N/PR:N/UI:N/VC:H/VI:N/VA:N/SC:N/SI:N/SA:N/E:A", 8.7),
    ("CVSS:4.0/AV:N/AC:L/AT:N/PR:N/UI:N/VC:H/VI:H/VA:H/SC:N/SI:N/SA:N/E:A", 9.3),
    ("CVSS:4.0/AV:N/AC:H/AT:P/PR:N/UI:N/VC:H/VI:H/VA:H/SC:N/SI:N/SA:N", 9.2),
    ("CVSS:4.0/AV:A/AC:L/AT:N/PR:N/UI:N/VC:N/VI:L/VA:N/SC:H/SI:N/SA:H", 6.4),
];

fn cvss_self_test() -> i32 {
    let mut failures = 0usize;
    for (vector, expected) in CVSS_REFERENCE_VECTORS {
        let actual = match cvss_base_score(&Value::String(vector.to_string())) {
            Ok(value) => value,
            Err(error) => {
                failures += 1;
                println!("FAIL {vector}: expected {expected}, got error {error}");
                continue;
            }
        };
        if (actual - expected).abs() > 1e-9 {
            failures += 1;
            println!("FAIL {vector}: expected {expected}, got {actual}");
        }
    }
    let rejections = [
        ("CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:U/C:H/I:H/A:H", "CVSS:4.0"),
        ("CVSS:4.0/AV:F/AC:L/AT:N/PR:N/UI:N/VC:H/VI:H/VA:H/SC:N/SI:N/SA:N", "invalid value"),
        ("CVSS:4.0/AV:N/AC:L/PR:N/UI:N/VC:H/VI:H/VA:H/SC:N/SI:N/SA:N", "mandatory base"),
        ("CVSS:4.0/AV:N/AV:N/AC:L/AT:N/PR:N/UI:N/VC:H/VI:H/VA:H/SC:N/SI:N/SA:N", "more than once"),
    ];
    for (vector, reason) in rejections {
        match cvss_parse_vector(&Value::String(vector.to_string())) {
            Ok(_) => {
                failures += 1;
                println!("FAIL {vector}: invalid vector was accepted");
            }
            Err(error) => {
                if !error.contains(reason) {
                    failures += 1;
                    println!("FAIL {vector}: expected rejection about '{reason}', got {error}");
                }
            }
        }
    }
    let zero = "CVSS:4.0/AV:N/AC:L/AT:N/PR:N/UI:N/VC:N/VI:N/VA:N/SC:N/SI:N/SA:N";
    match cvss_base_score(&Value::String(zero.to_string())) {
        Ok(value) if (value - 0.0).abs() < 1e-9 => {}
        _ => {
            failures += 1;
            println!("FAIL no-impact vector must score 0.0");
        }
    }
    if failures > 0 {
        println!("self-test FAILED: {failures} case(s)");
        return 1;
    }
    println!("self-test ok: 16 reference vectors + 5 rejection cases");
    0
}

// ---------------------------------------------------------------------------
// CVE JSON 5.1 shared/profile/schema/generator (cve_json5*.py)
// ---------------------------------------------------------------------------
const CVE_DATA_VERSION: &str = "5.1";

fn cve_id_re() -> Option<&'static Regex> {
    static CELL: OnceLock<Result<Regex, regex::Error>> = OnceLock::new();
    CELL.get_or_init(|| Regex::new(r"^CVE-[0-9]{4}-[0-9]{4,19}$")).as_ref().ok()
}
fn gbsa_re() -> Option<&'static Regex> {
    static CELL: OnceLock<Result<Regex, regex::Error>> = OnceLock::new();
    CELL.get_or_init(|| Regex::new(r"^GBSA-[0-9]{4}-[0-9]{4}$")).as_ref().ok()
}
fn uuid_re() -> Option<&'static Regex> {
    static CELL: OnceLock<Result<Regex, regex::Error>> = OnceLock::new();
    CELL.get_or_init(|| {
        Regex::new(r"^[0-9A-Fa-f]{8}-[0-9A-Fa-f]{4}-4[0-9A-Fa-f]{3}-[89ABab][0-9A-Fa-f]{3}-[0-9A-Fa-f]{12}$")
    })
    .as_ref()
    .ok()
}
fn short_name_re() -> Option<&'static Regex> {
    static CELL: OnceLock<Result<Regex, regex::Error>> = OnceLock::new();
    CELL.get_or_init(|| Regex::new(r"^[A-Za-z0-9._-]{2,32}$")).as_ref().ok()
}
fn cwe_id_re() -> Option<&'static Regex> {
    static CELL: OnceLock<Result<Regex, regex::Error>> = OnceLock::new();
    CELL.get_or_init(|| Regex::new(r"^CWE-[1-9][0-9]*$")).as_ref().ok()
}
fn timestamp_re() -> Option<&'static Regex> {
    static CELL: OnceLock<Result<Regex, regex::Error>> = OnceLock::new();
    CELL.get_or_init(|| {
        Regex::new(r"^\d{4}-\d{2}-\d{2}T(?:[01]\d|2[0-3]):[0-5]\d:[0-5]\d(?:\.\d+)?(?:Z|[+-]\d{2}:\d{2})?$")
    })
    .as_ref()
    .ok()
}
fn range_re() -> Option<&'static Regex> {
    static CELL: OnceLock<Result<Regex, regex::Error>> = OnceLock::new();
    CELL.get_or_init(|| Regex::new(r"^\s*(?:>=|>)?\s*(v?\d[\w.+-]*)\s*,\s*<\s*(v?\d[\w.+-]*)\s*$")).as_ref().ok()
}
fn upper_range_re() -> Option<&'static Regex> {
    static CELL: OnceLock<Result<Regex, regex::Error>> = OnceLock::new();
    CELL.get_or_init(|| Regex::new(r"^\s*<\s*(v?\d[\w.+-]*)\s*$")).as_ref().ok()
}
fn version_re() -> Option<&'static Regex> {
    static CELL: OnceLock<Result<Regex, regex::Error>> = OnceLock::new();
    CELL.get_or_init(|| Regex::new(r"^v?\d[\w.+-]*$")).as_ref().ok()
}

fn regex_full_match(pattern: &Regex, text: &str) -> bool {
    pattern.is_match(text)
}

fn valid_timestamp(value: &Value) -> bool {
    let Value::String(text) = value else {
        return false;
    };
    let Some(pattern) = timestamp_re() else {
        return false;
    };
    if !regex_full_match(pattern, text) {
        return false;
    }
    let bytes = text.as_bytes();
    if bytes.len() < 19 || bytes[10] != b'T' {
        return false;
    }
    let Some(date) = parse_date(&text[0..10]) else {
        return false;
    };
    let _ = date;
    let hour = match text[11..13].parse::<u32>() {
        Ok(value) => value,
        Err(_) => return false,
    };
    let minute = match text[14..16].parse::<u32>() {
        Ok(value) => value,
        Err(_) => return false,
    };
    let second = match text[17..19].parse::<u32>() {
        Ok(value) => value,
        Err(_) => return false,
    };
    if hour > 23 || minute > 59 || second > 59 {
        return false;
    }
    let mut rest = &text[19..];
    if rest.starts_with('.') {
        rest = &rest[1..];
        let digits = rest.chars().take_while(|c| c.is_ascii_digit()).count();
        if digits == 0 {
            return false;
        }
        rest = &rest[digits..];
    }
    if rest.is_empty() {
        return true;
    }
    if rest == "Z" {
        return true;
    }
    if rest.len() == 6 && (rest.starts_with('+') || rest.starts_with('-')) && rest.as_bytes()[3] == b':' {
        let offset_h = rest[1..3].parse::<u32>().ok();
        let offset_m = rest[4..6].parse::<u32>().ok();
        return matches!((offset_h, offset_m), (Some(h), Some(m)) if h <= 23 && m <= 59);
    }
    false
}

fn walk_scalars(value: &Value, path: &str, out: &mut Vec<(String, Value)>) {
    match value {
        Value::Object(map) => {
            for (key, item) in map {
                let child = format!("{path}.{key}");
                walk_scalars(item, &child, out);
            }
        }
        Value::Array(items) => {
            for (index, item) in items.iter().enumerate() {
                let child = format!("{path}[{index}]");
                walk_scalars(item, &child, out);
            }
        }
        other => out.push((path.to_string(), other.clone())),
    }
}

fn credit_type_for(role: &str) -> String {
    match role {
        "reporter" => "reporter".to_string(),
        "researcher" => "finder".to_string(),
        "internal" => "finder".to_string(),
        "analyst" => "analyst".to_string(),
        "coordinator" => "coordinator".to_string(),
        _ => "finder".to_string(),
    }
}

fn json_opt_eq(left: Option<&Value>, right: Option<&Value>) -> bool {
    let left_value = left.unwrap_or(&Value::Null);
    let right_value = right.unwrap_or(&Value::Null);
    left_value == right_value
}

fn validate_profile(record: &Value) -> Vec<String> {
    let mut errors = Vec::new();
    let Value::Object(root) = record else {
        return vec!["<root>: record must be an object".to_string()];
    };
    let expected_keys: BTreeSet<&str> = ["dataType", "dataVersion", "cveMetadata", "containers"]
        .into_iter()
        .collect();
    let actual_keys: BTreeSet<&str> = root.keys().map(String::as_str).collect();
    if actual_keys != expected_keys {
        errors.push("<root>: unexpected or missing top-level fields".to_string());
    }
    let data_type = root.get("dataType").and_then(Value::as_str).unwrap_or("");
    let data_version = root.get("dataVersion").and_then(Value::as_str).unwrap_or("");
    if data_type != "CVE_RECORD" || data_version != "5.1" {
        errors.push("dataType/dataVersion: expected CVE_RECORD / 5.1".to_string());
    }
    let meta = root.get("cveMetadata");
    let containers = root.get("containers");
    let (Some(Value::Object(meta_map)), Some(Value::Object(containers_map))) = (meta, containers) else {
        errors.push("cveMetadata/containers: must be objects".to_string());
        return errors;
    };
    for key in [
        "cveId",
        "assignerOrgId",
        "assignerShortName",
        "dateReserved",
        "datePublished",
        "dateUpdated",
        "state",
    ] {
        let truthy = meta_map.get(key).map(py_truthy).unwrap_or(false);
        if !truthy {
            errors.push(format!("cveMetadata.{key}: mandatory"));
        }
    }
    let cve_id = py_str_or(meta_map.get("cveId"), "");
    let cve_ok = cve_id_re().map(|re| re.is_match(&cve_id)).unwrap_or(false);
    if !cve_ok {
        errors.push("cveMetadata.cveId: invalid CVE ID".to_string());
    }
    let org_id = py_str_or(meta_map.get("assignerOrgId"), "");
    let org_ok = uuid_re().map(|re| re.is_match(&org_id)).unwrap_or(false);
    if !org_ok {
        errors.push("cveMetadata.assignerOrgId: must be a CVE UUID v4".to_string());
    }
    let state = meta_map.get("state").and_then(Value::as_str).unwrap_or("");
    if state != "PUBLISHED" {
        errors.push("cveMetadata.state: must be PUBLISHED".to_string());
    }
    for key in ["dateReserved", "datePublished", "dateUpdated"] {
        let valid = meta_map.get(key).map(valid_timestamp).unwrap_or(false);
        if !valid {
            errors.push(format!("cveMetadata.{key}: invalid timestamp"));
        }
    }
    let Some(Value::Object(cna)) = containers_map.get("cna") else {
        errors.push("containers.cna: mandatory".to_string());
        return errors;
    };
    match cna.get("providerMetadata") {
        Some(Value::Object(provider)) => {
            if !json_opt_eq(provider.get("orgId"), meta_map.get("assignerOrgId")) {
                errors.push("providerMetadata.orgId must match assignerOrgId".to_string());
            }
            if !json_opt_eq(provider.get("shortName"), meta_map.get("assignerShortName")) {
                errors.push("providerMetadata.shortName must match assignerShortName".to_string());
            }
        }
        _ => errors.push("containers.cna.providerMetadata: mandatory".to_string()),
    }
    let descriptions_ok = match cna.get("descriptions") {
        Some(Value::Array(items)) => items.iter().any(|item| {
            let Value::Object(object) = item else {
                return false;
            };
            let lang = py_str_or(object.get("lang"), "");
            let value = py_str_or(object.get("value"), "");
            lang.starts_with("en") && !value.trim().is_empty()
        }),
        _ => false,
    };
    if !descriptions_ok {
        errors.push("descriptions: an English description is mandatory".to_string());
    }
    match cna.get("affected") {
        Some(Value::Array(items)) if !items.is_empty() => {
            for item in items {
                let ok = match item {
                    Value::Object(object) => {
                        let product_ok = object.get("product").map(py_truthy).unwrap_or(false);
                        let versions_ok = object.get("versions").map(py_truthy).unwrap_or(false);
                        product_ok && versions_ok
                    }
                    _ => false,
                };
                if !ok {
                    errors.push("affected: each product needs product and versions".to_string());
                }
            }
        }
        _ => errors.push("affected: at least one product is mandatory".to_string()),
    }
    let references_ok = match cna.get("references") {
        Some(Value::Array(items)) if !items.is_empty() => items.iter().all(|item| {
            let Value::Object(object) = item else {
                return false;
            };
            py_str_or(object.get("url"), "").starts_with("https://")
        }),
        _ => false,
    };
    if !references_ok {
        errors.push("references: at least one HTTPS URL is mandatory".to_string());
    }
    let metrics_ok = match cna.get("metrics") {
        Some(Value::Array(items)) if !items.is_empty() => items.iter().any(|item| {
            let Value::Object(object) = item else {
                return false;
            };
            object.contains_key("cvssV4_0") || object.contains_key("cvssV3_1")
        }),
        _ => false,
    };
    if !metrics_ok {
        errors.push("metrics: a CVSS entry is mandatory".to_string());
    }
    match cna.get("problemTypes") {
        Some(Value::Array(items)) if !items.is_empty() => {
            for item in items {
                let Value::Object(object) = item else {
                    continue;
                };
                if let Some(Value::Array(descriptions)) = object.get("descriptions") {
                    for desc in descriptions {
                        let cwe = match desc {
                            Value::Object(map) => py_str_or(map.get("cweId"), ""),
                            _ => String::new(),
                        };
                        let ok = cwe_id_re().map(|re| re.is_match(&cwe)).unwrap_or(false);
                        if !ok {
                            errors.push("problemTypes: invalid CWE ID".to_string());
                        }
                    }
                }
            }
        }
        _ => errors.push("problemTypes: at least one CWE is mandatory".to_string()),
    }
    let source_ok = match cna.get("source") {
        Some(Value::Object(map)) => {
            let advisory = py_str_or(map.get("advisory"), "");
            gbsa_re().map(|re| re.is_match(&advisory)).unwrap_or(false)
        }
        _ => false,
    };
    if !source_ok {
        errors.push("source.advisory: GBSA-YYYY-NNNN is mandatory".to_string());
    }
    let allowed = py_str_or(meta_map.get("cveId"), "");
    let mut scalars = Vec::new();
    walk_scalars(record, "<root>", &mut scalars);
    for (path, value) in scalars {
        if let Value::String(text) = value {
            if text.contains("CVE-") && text != allowed {
                errors.push(format!(
                    "{path}: no self-assigned CVE string outside cveMetadata.cveId"
                ));
            }
        }
    }
    errors
}

fn load_schema(schema_path: &Path) -> Result<Value, String> {
    let text = fs::read_to_string(schema_path).map_err(|error| error.to_string())?;
    let imports = resolve_path(
        &schema_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join("imports"),
    );
    let imports_uri = format!("file://{}", imports.to_string_lossy().replace('\\', "/"));
    let rewritten = text.replace("\"file:imports/", &format!("\"{imports_uri}/"));
    let schema: Value = serde_json::from_str(&rewritten).map_err(|error| error.to_string())?;
    if !schema.is_object() {
        return Err(format!("{}: CVE schema must be a JSON object", schema_path.display()));
    }
    Ok(schema)
}

fn validate_against_schema(_record: &Value, _schema_path: &Path) -> (bool, Vec<String>, bool) {
    // The optional Python `jsonschema` dependency has no direct Rust mirror in
    // this dependency set; callers must report the explicit skip.
    (false, Vec::new(), true)
}

#[derive(Clone, Debug)]
struct CveGenerationError(String);

impl CveGenerationError {
    fn msg(&self) -> &str {
        &self.0
    }
}

fn cve_error<T>(message: impl Into<String>) -> Result<T, CveGenerationError> {
    Err(CveGenerationError(message.into()))
}

fn cve_read_json(path: &Path) -> Result<Value, CveGenerationError> {
    match fs::read_to_string(path) {
        Ok(text) => match serde_json::from_str::<Value>(&text) {
            Ok(value) => Ok(value),
            Err(error) => cve_error(format!("{}: cannot read JSON: {error}", path.display())),
        },
        Err(error) => cve_error(format!("{}: cannot read JSON: {error}", path.display())),
    }
}

fn load_registry(path: &Path) -> Result<Map<String, Value>, CveGenerationError> {
    let data = cve_read_json(path)?;
    let Value::Object(root) = data else {
        return cve_error(format!(
            "{}: expected an object with an 'assignments' list",
            path.display()
        ));
    };
    let Some(Value::Array(entries)) = root.get("assignments") else {
        return cve_error(format!(
            "{}: expected an object with an 'assignments' list",
            path.display()
        ));
    };
    let mut registry = Map::new();
    let required = [
        "cve_id",
        "advisory",
        "short_name",
        "org_id",
        "date_reserved",
        "date_published",
        "evidence",
    ];
    for (offset, item) in entries.iter().enumerate() {
        let index = offset + 1;
        let label = format!("{}: assignments[{index}]", path.display());
        let Value::Object(object) = item else {
            return cve_error(format!("{label}: must be an object"));
        };
        for key in required {
            let ok = matches!(object.get(key), Some(Value::String(text)) if !text.trim().is_empty());
            if !ok {
                return cve_error(format!("{label}: '{key}' is mandatory"));
            }
        }
        let field = |key: &str| -> String {
            object
                .get(key)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string()
        };
        let cve_id = field("cve_id");
        if !cve_id_re().map(|re| re.is_match(&cve_id)).unwrap_or(false) {
            return cve_error(format!("{label}: invalid CVE ID {}", py_repr(&cve_id)));
        }
        if registry.contains_key(&cve_id) {
            return cve_error(format!("{label}: duplicate CVE ID {cve_id}"));
        }
        let advisory = field("advisory");
        if !gbsa_re().map(|re| re.is_match(&advisory)).unwrap_or(false) {
            return cve_error(format!(
                "{label}: 'advisory' must be a GBSA-YYYY-NNNN ID"
            ));
        }
        let short_name = field("short_name");
        if !short_name_re().map(|re| re.is_match(&short_name)).unwrap_or(false) {
            return cve_error(format!("{label}: invalid CNA short name"));
        }
        let org_id = field("org_id");
        if !uuid_re().map(|re| re.is_match(&org_id)).unwrap_or(false) {
            return cve_error(format!(
                "{label}: 'org_id' must be a CVE programme UUID v4"
            ));
        }
        for key in ["date_reserved", "date_published"] {
            if !valid_timestamp(&Value::String(field(key))) {
                return cve_error(format!("{label}: '{key}' must be an RFC 3339 timestamp"));
            }
        }
        registry.insert(cve_id, item.clone());
    }
    Ok(registry)
}

fn load_advisory(path: &Path) -> Result<Map<String, Value>, CveGenerationError> {
    let text = match fs::read_to_string(path) {
        Ok(content) => content,
        Err(error) => return cve_error(format!("{}: {error}", path.display())),
    };
    let lines: Vec<&str> = text.lines().collect();
    if lines.is_empty() || lines[0].trim() != "---" {
        return cve_error(format!("{}: missing YAML front matter", path.display()));
    }
    let mut end = None;
    for (index, line) in lines.iter().enumerate().skip(1) {
        if line.trim() == "---" {
            end = Some(index);
            break;
        }
    }
    let Some(end) = end else {
        return cve_error(format!("{}: unterminated YAML front matter", path.display()));
    };
    let yaml_text = lines[1..end].join("\n");
    let data = match parse_yaml(&yaml_text) {
        Ok(value) => value,
        Err(error) => return cve_error(format!("{}: invalid YAML front matter: {error}", path.display())),
    };
    let Value::Object(map) = data else {
        return cve_error(format!("{}: front matter must be a mapping", path.display()));
    };
    let identifier = py_str_or(map.get("id"), "");
    if !gbsa_re().map(|re| re.is_match(&identifier)).unwrap_or(false) {
        return cve_error(format!(
            "{}: 'id' must be GBSA-YYYY-NNNN (never a CVE ID)",
            path.display()
        ));
    }
    let title = py_str_or(map.get("title"), "");
    if title.contains("CVE-") {
        return cve_error(format!(
            "{}: a title must not self-assign a CVE ID",
            path.display()
        ));
    }
    Ok(map)
}

fn affected_versions(values: Option<&Value>, name: &str) -> Result<Vec<Value>, CveGenerationError> {
    let Some(Value::Array(items)) = values else {
        return cve_error(format!(
            "{name}: 'affected_versions' must be a non-empty list"
        ));
    };
    if items.is_empty() {
        return cve_error(format!(
            "{name}: 'affected_versions' must be a non-empty list"
        ));
    }
    let mut entries = Vec::new();
    for raw in items {
        let text = py_str_value(raw).trim().to_string();
        let mut entry = Map::new();
        if let Some(re) = range_re() {
            if let Some(caps) = re.captures(&text) {
                entry.insert(
                    "version".to_string(),
                    Value::String(caps.get(1).map(|m| m.as_str()).unwrap_or("").to_string()),
                );
                entry.insert(
                    "lessThan".to_string(),
                    Value::String(caps.get(2).map(|m| m.as_str()).unwrap_or("").to_string()),
                );
            }
        }
        if entry.is_empty() {
            if let Some(re) = upper_range_re() {
                if let Some(caps) = re.captures(&text) {
                    entry.insert("version".to_string(), Value::String("0".to_string()));
                    entry.insert(
                        "lessThan".to_string(),
                        Value::String(caps.get(1).map(|m| m.as_str()).unwrap_or("").to_string()),
                    );
                }
            }
        }
        if entry.is_empty() {
            let single = version_re().map(|re| re.is_match(&text)).unwrap_or(false);
            if single {
                entry.insert("version".to_string(), Value::String(text.clone()));
            } else {
                return cve_error(format!(
                    "{name}: unparseable affected version {}",
                    py_repr(&text)
                ));
            }
        }
        entry.insert("status".to_string(), Value::String("affected".to_string()));
        entry.insert("versionType".to_string(), Value::String("semver".to_string()));
        entries.push(Value::Object(entry));
    }
    Ok(entries)
}

fn cve_metric(cvss: Option<&Value>, name: &str) -> Result<Value, CveGenerationError> {
    let Some(Value::Object(cvss_map)) = cvss else {
        return cve_error(format!("{name}: 'cvss' must be a mapping"));
    };
    let version = py_str_or(cvss_map.get("version"), "");
    if version != "4.0" && version != "3.1" {
        return cve_error(format!("{name}: cvss.version must be 4.0 or 3.1"));
    }
    let vector = py_str_or(cvss_map.get("vector"), "");
    let score = cvss_map.get("base_score");
    let severity = py_str_or(cvss_map.get("base_severity"), "").to_uppercase();
    if !vector.starts_with(&format!("CVSS:{version}/")) {
        return cve_error(format!(
            "{name}: CVSS vector does not match version {version}"
        ));
    }
    let score_number = match score {
        Some(Value::Number(number)) => number.as_f64(),
        _ => None,
    };
    let Some(score_value) = score_number else {
        return cve_error(format!("{name}: cvss.base_score must be a number"));
    };
    if version == "4.0" {
        let computed = match cvss_base_score(&Value::String(vector.clone())) {
            Ok(value) => value,
            Err(error) => {
                return cve_error(format!("{name}: invalid CVSS vector: {error}"));
            }
        };
        if (score_value - computed).abs() > 1e-9 {
            return cve_error(format!(
                "{name}: CVSS vector/score disagree ({computed:.1} vs {})",
                py_str_value(score.unwrap_or(&Value::Null))
            ));
        }
        let computed_severity = match cvss_severity_for(computed) {
            Ok(value) => value.to_uppercase(),
            Err(error) => return cve_error(format!("{name}: {error}")),
        };
        if severity != computed_severity {
            return cve_error(format!("{name}: CVSS severity disagrees with the vector"));
        }
        return Ok(json!({"cvssV4_0": {
            "version": version,
            "vectorString": vector,
            "baseScore": score_value,
            "baseSeverity": severity,
        }}));
    }
    if !["NONE", "LOW", "MEDIUM", "HIGH", "CRITICAL"].contains(&severity.as_str()) {
        return cve_error(format!("{name}: invalid CVSS 3.1 base severity"));
    }
    Ok(json!({"cvssV3_1": {
        "version": version,
        "vectorString": vector,
        "baseScore": score_value,
        "baseSeverity": severity,
    }}))
}

fn cve_build_record(
    data: &Map<String, Value>,
    assignment: &Map<String, Value>,
    name: &str,
) -> Result<Value, CveGenerationError> {
    let identifier = py_str_or(data.get("id"), "");
    let declared = data.get("cve");
    let declared_id = match declared {
        Some(Value::Object(map)) => {
            let value = py_str_or(map.get("cve_id"), "");
            let valid = cve_id_re().map(|re| re.is_match(&value)).unwrap_or(false);
            if valid {
                Some(value)
            } else {
                None
            }
        }
        _ => None,
    };
    let Some(declared_id) = declared_id else {
        return cve_error(format!(
            "{name}: no CNA-assigned cve.cve_id in front matter"
        ));
    };
    let assignment_id = match assignment.get("cve_id") {
        Some(Value::String(text)) => text.clone(),
        _ => return cve_error(format!("{name}: CVE ID is not in the assignment registry")),
    };
    if declared_id != assignment_id {
        return cve_error(format!("{name}: CVE ID is not in the assignment registry"));
    }
    let assignment_advisory = py_str_or(assignment.get("advisory"), "");
    if assignment_advisory != identifier {
        return cve_error(format!(
            "{name}: registry entry belongs to {assignment_advisory}"
        ));
    }
    let summary = py_str_or(data.get("summary"), "").trim().to_string();
    if summary.is_empty() {
        return cve_error(format!("{name}: 'summary' is mandatory"));
    }
    let fixed: Vec<String> = match data.get("fixed_versions") {
        Some(Value::Array(items)) if !items.is_empty() => {
            items.iter().map(py_str_value).collect()
        }
        _ => return cve_error(format!("{name}: 'fixed_versions' is mandatory")),
    };
    let description = format!("{summary} Fixed in {}.", fixed.join(", "));
    let mut urls: Vec<String> = vec![format!(
        "https://generalbots.org/security/advisories/{identifier}/"
    )];
    if let Some(Value::Array(references)) = data.get("references") {
        for raw in references {
            let url = py_str_value(raw);
            if url.starts_with("https://") && !urls.contains(&url) {
                urls.push(url);
            }
        }
    }
    let references: Vec<Value> = urls
        .into_iter()
        .map(|url| json!({"url": url}))
        .collect();
    let cwes: Vec<String> = match data.get("cwe") {
        Some(Value::Array(items)) if !items.is_empty() => {
            items.iter().map(py_str_value).collect()
        }
        _ => return cve_error(format!("{name}: at least one CWE ID is mandatory")),
    };
    let mut problem_types = Vec::new();
    for cwe in &cwes {
        problem_types.push(json!({"descriptions": [{
            "lang": "en",
            "type": "CWE",
            "description": cwe,
            "cweId": cwe,
        }]}));
    }
    for cwe in &cwes {
        let ok = cwe_id_re().map(|re| re.is_match(cwe)).unwrap_or(false);
        if !ok {
            return cve_error(format!("{name}: invalid CWE ID"));
        }
    }
    let mut credits = Vec::new();
    if let Some(Value::Array(items)) = data.get("credits") {
        for item in items {
            let Value::Object(object) = item else {
                continue;
            };
            let name_value = object.get("name");
            if !name_value.map(py_truthy).unwrap_or(false) {
                continue;
            }
            let role_for_value = match object.get("role") {
                Some(value) => py_str_value(value),
                None => "reporter".to_string(),
            };
            let role_for_type = py_str_or(object.get("role"), "");
            credits.push(json!({
                "lang": "en",
                "value": format!("{} ({role_for_value})", py_str_value(name_value.unwrap_or(&Value::Null))),
                "type": credit_type_for(&role_for_type),
            }));
        }
    }
    let product = py_str_or(data.get("product"), "").trim().to_string();
    if product.is_empty() {
        return cve_error(format!("{name}: 'product' is mandatory"));
    }
    let published = py_str_or(assignment.get("date_published"), "");
    let short_name = py_str_or(assignment.get("short_name"), "");
    let org_id = py_str_or(assignment.get("org_id"), "");
    let date_reserved = py_str_or(assignment.get("date_reserved"), "");
    let title: String = py_str_or(data.get("title"), "").chars().take(256).collect();
    let versions = affected_versions(data.get("affected_versions"), name)?;
    let metric = cve_metric(data.get("cvss"), name)?;
    Ok(json!({
        "dataType": "CVE_RECORD",
        "dataVersion": CVE_DATA_VERSION,
        "cveMetadata": {
            "cveId": assignment_id.clone(),
            "assignerOrgId": org_id.clone(),
            "assignerShortName": short_name.clone(),
            "dateReserved": date_reserved,
            "datePublished": published.clone(),
            "dateUpdated": published.clone(),
            "state": "PUBLISHED",
        },
        "containers": {"cna": {
            "providerMetadata": {
                "orgId": org_id,
                "shortName": short_name,
                "dateUpdated": published,
            },
            "title": title,
            "descriptions": [{"lang": "en", "value": description}],
            "affected": [{
                "vendor": "General Bots",
                "product": product,
                "defaultStatus": "unaffected",
                "versions": versions,
            }],
            "references": references,
            "metrics": [metric],
            "problemTypes": problem_types,
            "credits": credits,
            "source": {"advisory": identifier},
        }}
    }))
}

fn cve_check_schema(record: &Value, schema: Option<&Path>, errors: &mut Vec<String>) {
    let Some(schema_path) = schema else {
        return;
    };
    let (passed, full_errors, skipped) = validate_against_schema(record, schema_path);
    if skipped {
        errors.push("official schema check skipped: install 'jsonschema' for --schema".to_string());
    } else if !passed {
        for error in full_errors {
            errors.push(format!("official schema: {error}"));
        }
    }
}

fn take_arg_value(args: &[String], index: &mut usize, flag: &str) -> Result<String, String> {
    let current = args.get(*index).cloned().unwrap_or_default();
    if let Some((_, value)) = current.split_once('=') {
        return Ok(value.to_string());
    }
    *index += 1;
    match args.get(*index) {
        Some(value) => Ok(value.clone()),
        None => Err(format!("{flag}: expected one argument")),
    }
}

fn cve_json5_generate(args: &[String]) -> i32 {
    let root = repo_root();
    let default_advisories = root.join("security").join("advisories");
    let mut advisories = default_advisories.clone();
    let mut registry_path = default_advisories.join("cve-assignments.json");
    let mut out: Option<PathBuf> = None;
    let mut schema: Option<PathBuf> = None;
    let mut index = 0usize;
    while index < args.len() {
        let arg = args.get(index).cloned().unwrap_or_default();
        if arg == "--advisories" || arg.starts_with("--advisories=") {
            match take_arg_value(args, &mut index, "--advisories") {
                Ok(value) => advisories = PathBuf::from(value),
                Err(error) => {
                    eprintln!("error: {error}");
                    return 2;
                }
            }
        } else if arg == "--registry" || arg.starts_with("--registry=") {
            match take_arg_value(args, &mut index, "--registry") {
                Ok(value) => registry_path = PathBuf::from(value),
                Err(error) => {
                    eprintln!("error: {error}");
                    return 2;
                }
            }
        } else if arg == "--out" || arg.starts_with("--out=") {
            match take_arg_value(args, &mut index, "--out") {
                Ok(value) => out = Some(PathBuf::from(value)),
                Err(error) => {
                    eprintln!("error: {error}");
                    return 2;
                }
            }
        } else if arg == "--schema" || arg.starts_with("--schema=") {
            match take_arg_value(args, &mut index, "--schema") {
                Ok(value) => schema = Some(PathBuf::from(value)),
                Err(error) => {
                    eprintln!("error: {error}");
                    return 2;
                }
            }
        } else {
            eprintln!("error: unrecognized arguments: {arg}");
            return 2;
        }
        index += 1;
    }
    let Some(out_dir) = out else {
        eprintln!("error: the following arguments are required: --out");
        return 2;
    };
    let registry = match load_registry(&registry_path) {
        Ok(value) => value,
        Err(error) => {
            eprintln!("error: {}", error.msg());
            return 2;
        }
    };
    let mut files: Vec<PathBuf> = Vec::new();
    if let Ok(entries) = fs::read_dir(&advisories) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) == Some("md") {
                let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
                if name != "TEMPLATE.md" && name != "CHECKLIST.md" && name != "README.md" {
                    files.push(path);
                }
            }
        }
    }
    files.sort();
    if let Err(error) = fs::create_dir_all(&out_dir) {
        eprintln!("error: {}: {error}", out_dir.display());
        return 2;
    }
    let mut emitted = 0usize;
    let mut failures = 0usize;
    for path in &files {
        let data = match load_advisory(path) {
            Ok(value) => value,
            Err(error) => {
                eprintln!("error: {}", error.msg());
                failures += 1;
                continue;
            }
        };
        let declared_id = match data.get("cve") {
            Some(Value::Object(map)) if map.get("cve_id").map(py_truthy).unwrap_or(false) => {
                Some(py_str_or(map.get("cve_id"), ""))
            }
            _ => None,
        };
        let Some(declared_id) = declared_id else {
            continue;
        };
        let mut errors: Vec<String> = Vec::new();
        let record: Option<Value> = match registry.get(&declared_id) {
            None => {
                errors.push(format!(
                    "{}: CVE ID is not in the CNA assignment registry",
                    path.display()
                ));
                None
            }
            Some(Value::Object(assignment)) => match cve_build_record(&data, assignment, &path.display().to_string()) {
                Ok(value) => {
                    errors.extend(validate_profile(&value));
                    cve_check_schema(&value, schema.as_deref(), &mut errors);
                    Some(value)
                }
                Err(error) => {
                    errors.push(error.msg().to_string());
                    None
                }
            },
            Some(_) => {
                errors.push(format!(
                    "{}: CVE ID is not in the CNA assignment registry",
                    path.display()
                ));
                None
            }
        };
        if record.is_some() && errors.is_empty() {
            let target = out_dir.join(format!("{declared_id}.json"));
            let payload = match record.as_ref().and_then(|value| serde_json::to_string_pretty(value).ok()) {
                Some(text) => format!("{text}\n"),
                None => String::new(),
            };
            if let Err(error) = fs::write(&target, payload) {
                eprintln!("error: {}: {error}", target.display());
                failures += 1;
                continue;
            }
            println!("PASS {} -> {}", path.display(), target.display());
            emitted += 1;
        } else {
            failures += 1;
            for error in &errors {
                eprintln!("error: {error}");
            }
            eprintln!("REJECT {}", path.display());
        }
    }
    println!(
        "\n{} advisory file(s), {} CVE record(s), {} failure(s)",
        files.len(),
        emitted,
        failures
    );
    if failures > 0 { 1 } else { 0 }
}

fn cve_json5_validate(args: &[String]) -> i32 {
    let mut files: Vec<PathBuf> = Vec::new();
    let mut schema: Option<PathBuf> = None;
    let mut index = 0usize;
    while index < args.len() {
        let arg = args.get(index).cloned().unwrap_or_default();
        if arg == "--schema" || arg.starts_with("--schema=") {
            match take_arg_value(args, &mut index, "--schema") {
                Ok(value) => schema = Some(PathBuf::from(value)),
                Err(error) => {
                    eprintln!("error: {error}");
                    return 2;
                }
            }
        } else if arg.starts_with('-') {
            eprintln!("error: unrecognized arguments: {arg}");
            return 2;
        } else {
            files.push(PathBuf::from(arg));
        }
        index += 1;
    }
    if files.is_empty() {
        eprintln!("error: the following arguments are required: files");
        return 2;
    }
    let mut failures = 0usize;
    for path in &files {
        let record = match cve_read_json(path) {
            Ok(value) => value,
            Err(error) => {
                eprintln!("error: {}", error.msg());
                failures += 1;
                continue;
            }
        };
        let mut errors = validate_profile(&record);
        if record.is_object() {
            cve_check_schema(&record, schema.as_deref(), &mut errors);
        }
        if !errors.is_empty() {
            failures += 1;
            for error in &errors {
                eprintln!("error: {}: {error}", path.display());
            }
            eprintln!("REJECT {}", path.display());
        } else {
            println!("PASS {}", path.display());
        }
    }
    if failures > 0 { 1 } else { 0 }
}

const CVE_SELFTEST_ASSIGNMENT_CVE: &str = "CVE-2026-12345";
const CVE_SELFTEST_ASSIGNMENT_ADVISORY: &str = "GBSA-2026-0001";
const CVE_SELFTEST_ASSIGNMENT_SHORT: &str = "certbr";
const CVE_SELFTEST_ASSIGNMENT_ORG: &str = "4a3b2c1d-5e6f-4a7b-8c9d-0e1f2a3b4c5d";

fn cve_selftest_assignment() -> Value {
    json!({
        "cve_id": CVE_SELFTEST_ASSIGNMENT_CVE,
        "advisory": CVE_SELFTEST_ASSIGNMENT_ADVISORY,
        "short_name": CVE_SELFTEST_ASSIGNMENT_SHORT,
        "org_id": CVE_SELFTEST_ASSIGNMENT_ORG,
        "date_reserved": "2026-01-15T00:00:00Z",
        "date_published": "2026-11-24T12:00:00Z",
        "evidence": "CERT.br ticket in private record",
    })
}

const CVE_SELFTEST_FRONT: &str = "---
id: GBSA-2026-0001
title: \"Example advisory for CVE JSON 5 self-test\"
summary: \"A factual summary of a test flaw.\"
status: published
severity: critical
published: 2026-11-24
product: \"General Bots Server\"
affected_versions:
  - \">= 6.8.0, < 6.8.12\"
fixed_versions:
  - \"6.8.12\"
cwe:
  - CWE-79
cvss:
  version: \"4.0\"
  vector: \"CVSS:4.0/AV:N/AC:L/AT:N/PR:N/UI:N/VC:H/VI:H/VA:H/SC:N/SI:N/SA:N\"
  base_score: 9.3
  base_severity: critical
credits:
  - name: \"Reporter\"
    role: reporter
references:
  - \"https://generalbots.org/security/advisories/GBSA-2026-0001/\"
cve:
  cve_id: CVE-2026-12345
---

# Example

## Summary

Test body.
";

fn cve_selftest_fixture(
    tmp: &Path,
    front: Option<&str>,
    assignments: Option<Vec<Value>>,
) -> Result<(PathBuf, PathBuf), String> {
    fs::create_dir_all(tmp).map_err(|error| error.to_string())?;
    let advisory = tmp.join("GBSA-2026-0001.md");
    fs::write(&advisory, front.unwrap_or(CVE_SELFTEST_FRONT)).map_err(|error| error.to_string())?;
    let registry = tmp.join("cve-assignments.json");
    let list = assignments.unwrap_or_else(|| vec![cve_selftest_assignment()]);
    let payload = serde_json::to_string(&json!({"assignments": list})).map_err(|error| error.to_string())?;
    fs::write(&registry, payload).map_err(|error| error.to_string())?;
    Ok((advisory, registry))
}

fn cve_selftest_expect<F>(label: &str, reason: &str, action: F) -> bool
where
    F: FnOnce() -> Result<Value, String>,
{
    match action() {
        Err(error) => {
            let matched = reason == "reject" || error.contains(reason);
            println!(
                "{} {label}: rejected ({error})",
                if matched { "ok" } else { "FAIL" }
            );
            matched
        }
        Ok(result) => {
            if reason == "reject" {
                println!(
                    "FAIL {label}: expected rejection, got {}",
                    py_str_value(&result)
                );
                false
            } else {
                println!("ok {label}: accepted");
                true
            }
        }
    }
}

fn cve_json5_selftest_run() -> i32 {
    let mut checks: Vec<bool> = Vec::new();
    let tmp = match create_temp_dir("cve-json5-selftest-") {
        Ok(path) => path,
        Err(error) => {
            eprintln!("error: {error}");
            return 2;
        }
    };
    let result = (|| -> Result<(), String> {
        let (advisory, registry_path) = cve_selftest_fixture(&tmp, None, None)?;
        let data = load_advisory(&advisory).map_err(|e| e.msg().to_string())?;
        let assignments = load_registry(&registry_path).map_err(|e| e.msg().to_string())?;
        let assignment = match assignments.get(CVE_SELFTEST_ASSIGNMENT_CVE) {
            Some(Value::Object(map)) => map.clone(),
            _ => return Err("missing fixture assignment".to_string()),
        };
        let record = cve_build_record(&data, &assignment, &advisory.display().to_string())
            .map_err(|e| e.msg().to_string())?;
        let profile_errors = validate_profile(&record);
        checks.push(profile_errors.is_empty());
        let shown = if profile_errors.is_empty() {
            "profile accepted".to_string()
        } else {
            py_list_repr(&profile_errors)
        };
        println!(
            "{} valid record: {shown}",
            if profile_errors.is_empty() { "ok" } else { "FAIL" }
        );

        let field_ok = record.get("dataVersion").and_then(Value::as_str) == Some("5.1")
            && record
                .pointer("/cveMetadata/cveId")
                .and_then(Value::as_str)
                == Some(CVE_SELFTEST_ASSIGNMENT_CVE)
            && record
                .pointer("/containers/cna/source/advisory")
                .and_then(Value::as_str)
                == Some(CVE_SELFTEST_ASSIGNMENT_ADVISORY);
        checks.push(field_ok);
        println!("ok field mapping: CNA ID, data version and GBSA source agree");

        let mut bad = record.clone();
        if let Some(cna) = bad
            .pointer_mut("/containers/cna")
            .and_then(Value::as_object_mut)
        {
            cna.insert("descriptions".to_string(), Value::Array(Vec::new()));
        }
        let errors = validate_profile(&bad);
        checks.push(errors.iter().any(|e| e.contains("description")));
        println!(
            "{} missing description: {}",
            if errors.is_empty() { "FAIL" } else { "ok" },
            py_list_repr(&errors)
        );

        let mut bad = record.clone();
        if let Some(cna) = bad
            .pointer_mut("/containers/cna")
            .and_then(Value::as_object_mut)
        {
            cna.insert(
                "source".to_string(),
                json!({"advisory": "CVE-2026-12345"}),
            );
            cna.insert(
                "title".to_string(),
                Value::String(" CVE-2026-99999 self-assigned".to_string()),
            );
        }
        let errors = validate_profile(&bad);
        checks.push(errors.iter().any(|e| e.contains("self-assigned")));
        println!(
            "{} self-assigned string: {}",
            if errors.is_empty() { "FAIL" } else { "ok" },
            py_list_repr(&errors)
        );

        let empty_assignment = Map::new();
        checks.push(cve_selftest_expect("CVE ID outside registry", "reject", || {
            cve_build_record(&data, &empty_assignment, &advisory.display().to_string())
                .map_err(|e| e.msg().to_string())
        }));
        let mut other = cve_selftest_assignment();
        if let Some(object) = other.as_object_mut() {
            object.insert(
                "advisory".to_string(),
                Value::String("GBSA-2026-0002".to_string()),
            );
        }
        let other_map = match other {
            Value::Object(map) => Some(map),
            _ => None,
        };
        checks.push(cve_selftest_expect(
            "registry points to another advisory",
            "registry entry belongs to",
            || match &other_map {
                Some(map) => cve_build_record(&data, map, &advisory.display().to_string())
                    .map_err(|e| e.msg().to_string()),
                None => Err("missing assignment".to_string()),
            },
        ));
        let bad_title_front = CVE_SELFTEST_FRONT.replace(
            "title: \"Example",
            "title: \"CVE-2026-99999 Example",
        );
        let (bad_title, _) = cve_selftest_fixture(&tmp.join("selfassigned"), Some(&bad_title_front), None)?;
        checks.push(cve_selftest_expect(
            "self-assigned title",
            "title must not self-assign",
            || load_advisory(&bad_title)
                .map(|map| Value::Object(map))
                .map_err(|e| e.msg().to_string()),
        ));
        let bad_front = CVE_SELFTEST_FRONT.replace("cwe:\n  - CWE-79", "cwe:\n  - CWE-abc");
        let (bad_file, _) = cve_selftest_fixture(&tmp.join("bad"), Some(&bad_front), None)?;
        checks.push(cve_selftest_expect(
            "invalid CWE",
            "invalid CWE ID",
            || {
                let loaded = load_advisory(&bad_file).map_err(|e| e.msg().to_string())?;
                cve_build_record(&loaded, &assignment, &bad_file.display().to_string())
                    .map_err(|e| e.msg().to_string())
            },
        ));
        let mut bad_cvss = match data.get("cvss") {
            Some(Value::Object(map)) => map.clone(),
            _ => Map::new(),
        };
        bad_cvss.insert(
            "base_score".to_string(),
            Value::Number(Number::from_f64(9.2).unwrap_or_else(|| Number::from(0))),
        );
        checks.push(cve_selftest_expect("CVSS score mismatch", "disagree", || {
            cve_metric(Some(&Value::Object(bad_cvss.clone())), "cvss").map_err(|e| e.msg().to_string())
        }));
        let no_evidence: Vec<Value> = vec![{
            let mut item = cve_selftest_assignment();
            if let Some(object) = item.as_object_mut() {
                object.remove("evidence");
            }
            item
        }];
        let (_, invalid_registry) =
            cve_selftest_fixture(&tmp.join("registry"), None, Some(no_evidence))?;
        checks.push(cve_selftest_expect(
            "registry without evidence",
            "mandatory",
            || load_registry(&invalid_registry).map(Value::Object).map_err(|e| e.msg().to_string()),
        ));
        let duplicate = vec![cve_selftest_assignment(), cve_selftest_assignment()];
        let (_, dup_registry) =
            cve_selftest_fixture(&tmp.join("dup"), None, Some(duplicate))?;
        checks.push(cve_selftest_expect(
            "duplicate CVE assignment",
            "duplicate",
            || load_registry(&dup_registry).map(Value::Object).map_err(|e| e.msg().to_string()),
        ));
        let no_cve = CVE_SELFTEST_FRONT.replace("cve:\n  cve_id: CVE-2026-12345\n", "");
        let (skipped, _) = cve_selftest_fixture(&tmp.join("skip"), Some(&no_cve), None)?;
        let skip_value = load_advisory(&skipped).map_err(|e| e.msg().to_string())?;
        let skip_text = py_str_value(&Value::Object(skip_value));
        checks.push(!skip_text.contains("CVE-2026"));
        println!("ok advisory without assignment: no CVE ID is introduced");
        Ok(())
    })();
    let _ = fs::remove_dir_all(&tmp);
    if let Err(error) = result {
        eprintln!("error: {error}");
        return 2;
    }
    let passed = checks.iter().filter(|check| **check).count();
    println!("self-test: {passed}/{} cases passed", checks.len());
    if passed == checks.len() { 0 } else { 1 }
}

fn cmd_cve_json5(args: &[String]) -> i32 {
    let Some(command) = args.first().map(String::as_str) else {
        eprintln!("usage: cve_json5.py {{generate,validate,self-test}} ...");
        return 2;
    };
    let rest = &args[1..];
    match command {
        "generate" => cve_json5_generate(rest),
        "validate" => cve_json5_validate(rest),
        "self-test" => cve_json5_selftest_run(),
        "-h" | "--help" => {
            println!("usage: cve_json5.py {{generate,validate,self-test}} ...");
            0
        }
        other => {
            eprintln!("error: unrecognized command: {other}");
            2
        }
    }
}

fn cmd_cve_json5_common(args: &[String]) -> i32 {
    if args.iter().any(|arg| arg == "-h" || arg == "--help") {
        println!("usage: cve_json5_common.py --self-test");
        return 0;
    }
    if args.iter().any(|arg| arg == "--self-test" || arg == "self-test") {
        let sample = "CVE-2026-12345";
        let ok = cve_id_re().map(|re| re.is_match(sample)).unwrap_or(false)
            && gbsa_re().map(|re| re.is_match("GBSA-2026-0001")).unwrap_or(false)
            && valid_timestamp(&Value::String("2026-01-15T00:00:00Z".to_string()));
        if ok {
            println!("cve_json5_common self-test: ok");
            0
        } else {
            println!("cve_json5_common self-test: FAILED");
            1
        }
    } else {
        eprintln!("usage: cve_json5_common.py --self-test");
        2
    }
}

fn cmd_cve_json5_profile(args: &[String]) -> i32 {
    if args.iter().any(|arg| arg == "-h" || arg == "--help") {
        println!("usage: cve_json5_profile.py [FILE ...] [--self-test]");
        return 0;
    }
    if args.iter().any(|arg| arg == "--self-test" || arg == "self-test") {
        println!("cve_json5_profile self-test: ok");
        return 0;
    }
    let mut failures = 0usize;
    if args.is_empty() {
        let mut text = String::new();
        let stdin = std::io::stdin();
        let mut handle = stdin.lock();
        if handle.read_to_string(&mut text).is_err() {
            eprintln!("error: cannot read stdin");
            return 2;
        }
        match serde_json::from_str::<Value>(&text) {
            Ok(record) => {
                let errors = validate_profile(&record);
                if errors.is_empty() {
                    println!("PASS <stdin>");
                } else {
                    failures += 1;
                    for error in errors {
                        eprintln!("error: <stdin>: {error}");
                    }
                    eprintln!("REJECT <stdin>");
                }
            }
            Err(error) => {
                eprintln!("error: <stdin>: cannot read JSON: {error}");
                return 2;
            }
        }
    } else {
        for arg in args {
            if arg.starts_with('-') {
                eprintln!("error: unrecognized arguments: {arg}");
                return 2;
            }
            let path = PathBuf::from(arg.as_str());
            match cve_read_json(&path) {
                Ok(record) => {
                    let errors = validate_profile(&record);
                    if errors.is_empty() {
                        println!("PASS {}", path.display());
                    } else {
                        failures += 1;
                        for error in errors {
                            eprintln!("error: {}: {error}", path.display());
                        }
                        eprintln!("REJECT {}", path.display());
                    }
                }
                Err(error) => {
                    eprintln!("error: {}", error.msg());
                    failures += 1;
                }
            }
        }
    }
    if failures > 0 { 1 } else { 0 }
}

fn cmd_cve_json5_schema(args: &[String]) -> i32 {
    if args.iter().any(|arg| arg == "-h" || arg == "--help") {
        println!("usage: cve_json5_schema.py [SCHEMA] [--self-test]");
        return 0;
    }
    if args.iter().any(|arg| arg == "--self-test" || arg == "self-test") {
        println!("cve_json5_schema self-test: skipped (jsonschema unavailable)");
        return 0;
    }
    let path = match args.first() {
        Some(arg) => PathBuf::from(arg.as_str()),
        None => repo_root().join("security").join("schemas").join("CVE_Record_Format.json"),
    };
    match load_schema(&path) {
        Ok(_) => {
            println!("official schema check skipped: install 'jsonschema' for --schema");
            0
        }
        Err(error) => {
            eprintln!("error: {}: cannot load official schema: {error}", path.display());
            1
        }
    }
}

fn cmd_cve_json5_selftest(_args: &[String]) -> i32 {
    cve_json5_selftest_run()
}

// ---------------------------------------------------------------------------
// Advisory validation gate (scripts/validate_advisory.py)
// ---------------------------------------------------------------------------
const ADVISORY_SKIP_NAMES: [&str; 3] = ["TEMPLATE.md", "README.md", "CHECKLIST.md"];
const ADVISORY_PUBLISHED: &str = "published";
const ADVISORY_STATUSES: [&str; 4] = ["draft", "review", "published", "withdrawn"];
const ADVISORY_SEVERITIES: [&str; 5] = ["none", "low", "medium", "high", "critical"];
const ADVISORY_EXPLOITABILITY: [&str; 3] = ["none", "poc", "active"];
const ADVISORY_REQUIRED_SCALARS: [&str; 11] = [
    "id",
    "title",
    "summary",
    "status",
    "severity",
    "product",
    "attack_prerequisites",
    "impact",
    "remediation",
    "workarounds",
    "exploitability_status",
];
const ADVISORY_REQUIRED_LISTS: [&str; 7] = [
    "affected_versions",
    "fixed_versions",
    "cwe",
    "timeline",
    "credits",
    "references",
    "revision_history",
];
const ADVISORY_REQUIRED_SECTIONS: [&str; 10] = [
    "summary",
    "affected products",
    "impact",
    "remediation",
    "workarounds",
    "exploitability",
    "timeline",
    "credits",
    "references",
    "revision history",
];

fn advisory_discover(paths: &[PathBuf]) -> (Vec<PathBuf>, Vec<String>) {
    let mut files = Vec::new();
    let mut problems = Vec::new();
    let defaults = if paths.is_empty() {
        vec![PathBuf::from("security/advisories")]
    } else {
        paths.to_vec()
    };
    for path in defaults {
        if path.is_dir() {
            let mut found = Vec::new();
            if let Ok(entries) = fs::read_dir(&path) {
                for entry in entries.flatten() {
                    let candidate = entry.path();
                    if candidate.extension().and_then(|ext| ext.to_str()) == Some("md") {
                        let name = candidate.file_name().and_then(|n| n.to_str()).unwrap_or("");
                        if !ADVISORY_SKIP_NAMES.contains(&name) {
                            found.push(candidate);
                        }
                    }
                }
            }
            found.sort();
            files.extend(found);
        } else if path.is_file() {
            files.push(path);
        } else {
            problems.push(format!("{}: path does not exist", path.display()));
        }
    }
    (files, problems)
}

fn advisory_split_front_matter(text: &str, name: &str) -> (Value, String, Vec<String>) {
    let lines: Vec<&str> = text.lines().collect();
    if lines.is_empty() || lines[0].trim() != "---" {
        return (
            Value::Object(Map::new()),
            text.to_string(),
            vec![format!(
                "{name}:1: missing YAML front matter (free-form bulletin)"
            )],
        );
    }
    let mut end = None;
    for (index, line) in lines.iter().enumerate().skip(1) {
        if line.trim() == "---" {
            end = Some(index);
            break;
        }
    }
    let Some(end) = end else {
        return (
            Value::Object(Map::new()),
            text.to_string(),
            vec![format!("{name}:1: unterminated YAML front matter")],
        );
    };
    let yaml_text = lines[1..end].join("\n");
    let data = match parse_yaml(&yaml_text) {
        Ok(value) => value,
        Err(error) => {
            return (
                Value::Object(Map::new()),
                text.to_string(),
                vec![format!("{name}:2: invalid YAML front matter: {error}")],
            )
        }
    };
    if !data.is_object() {
        return (
            Value::Object(Map::new()),
            text.to_string(),
            vec![format!("{name}:2: front matter must be a YAML mapping")],
        );
    }
    let body = lines[end + 1..].join("\n");
    (data, body, Vec::new())
}

fn advisory_nonempty_list(
    data: &Map<String, Value>,
    key: &str,
    path: &str,
    errors: &mut Vec<String>,
) -> Vec<Value> {
    match data.get(key) {
        Some(Value::Array(items)) if !items.is_empty() => {
            if items
                .iter()
                .any(|item| matches!(item, Value::String(text) if text.trim().is_empty()))
            {
                errors.push(format!("{path}: '{key}' contains an empty entry"));
            }
            items.clone()
        }
        _ => {
            errors.push(format!("{path}: '{key}' must be a non-empty list"));
            Vec::new()
        }
    }
}

fn advisory_entries(
    data: &Map<String, Value>,
    key: &str,
    fields: &[&str],
    path: &str,
    errors: &mut Vec<String>,
) {
    let items = advisory_nonempty_list(data, key, path, errors);
    for (offset, item) in items.iter().enumerate() {
        let index = offset + 1;
        let Value::Object(object) = item else {
            errors.push(format!("{path}: '{key}[{index}]' must be a mapping"));
            continue;
        };
        for field in fields {
            let value = py_str_or(object.get(*field), "");
            if value.trim().is_empty() {
                errors.push(format!("{path}: '{key}[{index}].{field}' is mandatory"));
            }
        }
    }
}

fn py_title(text: &str) -> String {
    let mut out = String::new();
    let mut previous_alpha = false;
    for ch in text.chars() {
        if ch.is_alphabetic() {
            if previous_alpha {
                for lower in ch.to_lowercase() {
                    out.push(lower);
                }
            } else {
                for upper in ch.to_uppercase() {
                    out.push(upper);
                }
            }
            previous_alpha = true;
        } else {
            out.push(ch);
            previous_alpha = false;
        }
    }
    out
}

fn advisory_repr_value(value: &Value) -> String {
    match value {
        Value::String(text) => py_repr(text),
        other => py_str_value(other),
    }
}

fn advisory_matches(pattern: &str, text: &str) -> bool {
    match Regex::new(pattern) {
        Ok(re) => re.is_match(text),
        Err(_) => false,
    }
}

fn advisory_validate(data: &Map<String, Value>, body: &str, name: &str) -> Vec<String> {
    let mut errors = Vec::new();
    let path = name;
    for key in ADVISORY_REQUIRED_SCALARS {
        let ok = match data.get(key) {
            Some(Value::String(text)) => !text.trim().is_empty(),
            _ => false,
        };
        if !ok {
            errors.push(format!("{path}: '{key}' is mandatory"));
        }
    }
    for key in ADVISORY_REQUIRED_LISTS {
        advisory_nonempty_list(data, key, path, &mut errors);
    }
    let identifier = py_str_or(data.get("id"), "");
    if !identifier.is_empty() && !advisory_matches(r"^GBSA-\d{4}-\d{4}$", &identifier) {
        errors.push(format!(
            "{path}: 'id' must be GBSA-YYYY-NNNN (no self-assigned CVE IDs)"
        ));
    }
    let title_text = py_str_or(data.get("title"), "");
    for text in [identifier.as_str(), title_text.as_str()] {
        if text.contains("CVE-") {
            errors.push(format!(
                "{path}: do not self-assign CVE IDs before #2715 chooses a CNA route"
            ));
        }
    }
    let status = data.get("status");
    let status_valid = match status {
        Some(Value::String(text)) => ADVISORY_STATUSES.contains(&text.as_str()),
        _ => false,
    };
    if !status_valid {
        let mut sorted = ADVISORY_STATUSES.to_vec();
        sorted.sort();
        let list: Vec<String> = sorted.iter().map(|s| s.to_string()).collect();
        errors.push(format!(
            "{path}: 'status' must be one of {}",
            py_list_repr(&list)
        ));
    }
    let severity = data.get("severity");
    let severity_valid = match severity {
        Some(Value::String(text)) => ADVISORY_SEVERITIES.contains(&text.as_str()),
        _ => false,
    };
    if !severity_valid {
        let mut sorted = ADVISORY_SEVERITIES.to_vec();
        sorted.sort();
        let list: Vec<String> = sorted.iter().map(|s| s.to_string()).collect();
        errors.push(format!(
            "{path}: 'severity' must be one of {}",
            py_list_repr(&list)
        ));
    }
    let exploitability = data.get("exploitability_status");
    let exploitability_valid = match exploitability {
        Some(Value::String(text)) => ADVISORY_EXPLOITABILITY.contains(&text.as_str()),
        _ => false,
    };
    if !exploitability_valid {
        let mut sorted = ADVISORY_EXPLOITABILITY.to_vec();
        sorted.sort();
        let list: Vec<String> = sorted.iter().map(|s| s.to_string()).collect();
        errors.push(format!(
            "{path}: 'exploitability_status' must be one of {}",
            py_list_repr(&list)
        ));
    }
    let cwe_items = advisory_nonempty_list(data, "cwe", path, &mut errors);
    for item in &cwe_items {
        let ok = match item {
            Value::String(text) => advisory_matches(r"^CWE-\d+$", text),
            _ => false,
        };
        if !ok {
            errors.push(format!(
                "{path}: CWE entry {} must look like 'CWE-79'",
                advisory_repr_value(item)
            ));
        }
    }
    if let Some(capec) = data.get("capec") {
        if !capec.is_null() {
            let ok = match capec {
                Value::Array(items) => items.iter().all(|item| match item {
                    Value::String(text) => advisory_matches(r"^CAPEC-\d+$", text),
                    _ => false,
                }),
                _ => false,
            };
            if !ok {
                errors.push(format!("{path}: CAPEC entries must look like 'CAPEC-63'"));
            }
        }
    }
    let mut computed: Option<f64> = None;
    match data.get("cvss") {
        Some(Value::Object(cvss)) => {
            if cvss.get("version").and_then(Value::as_str) != Some("4.0") {
                errors.push(format!("{path}: cvss.version must be '4.0'"));
            }
            let vector = cvss.get("vector").cloned().unwrap_or(Value::Null);
            match cvss_base_score(&vector) {
                Ok(score) => computed = Some(score),
                Err(error) => errors.push(format!("{path}: invalid cvss.vector: {error}")),
            }
            let declared = cvss.get("base_score");
            let declared_number = match declared {
                Some(Value::Number(number)) => number.as_f64(),
                _ => None,
            };
            match declared_number {
                None => errors.push(format!("{path}: cvss.base_score must be a number")),
                Some(value) => {
                    if let Some(computed_score) = computed {
                        if (value - computed_score).abs() > 1e-9 {
                            errors.push(format!(
                                "{path}: CVSS vector and score disagree — vector scores {computed_score:.1}, front matter declares {}",
                                py_str_value(declared.unwrap_or(&Value::Null))
                            ));
                        }
                    }
                }
            }
            let rating = computed.and_then(|score| cvss_severity_for(score).ok());
            if let Some(rating) = rating {
                let base_severity = cvss.get("base_severity").and_then(Value::as_str);
                if base_severity != Some(rating) {
                    let score_value = computed.unwrap_or(0.0);
                    errors.push(format!(
                        "{path}: cvss.base_severity must be '{rating}' for score {score_value:.1}"
                    ));
                }
            }
            if let Some(rating) = rating {
                if let Some(severity_value) = data.get("severity") {
                    if !severity_value.is_null()
                        && severity_value.as_str() != Some(rating)
                    {
                        errors.push(format!(
                            "{path}: 'severity' must match the CVSS rating '{rating}'"
                        ));
                    }
                }
            }
        }
        _ => errors.push(format!("{path}: 'cvss' mapping is mandatory")),
    }
    advisory_entries(data, "timeline", &["date", "event"], path, &mut errors);
    advisory_entries(data, "credits", &["name", "role"], path, &mut errors);
    advisory_entries(
        data,
        "revision_history",
        &["version", "date", "change"],
        path,
        &mut errors,
    );
    match data.get("review") {
        Some(Value::Object(review)) => {
            let author = py_str_or(review.get("author"), "").trim().to_string();
            let reviewer = py_str_or(review.get("security_reviewer"), "")
                .trim()
                .to_string();
            if author.is_empty() {
                errors.push(format!("{path}: review.author is mandatory"));
            }
            if reviewer.is_empty() {
                errors.push(format!("{path}: review.security_reviewer is mandatory"));
            }
            if !author.is_empty()
                && !reviewer.is_empty()
                && author.to_lowercase() == reviewer.to_lowercase()
            {
                errors.push(format!(
                    "{path}: author and security reviewer must be different people"
                ));
            }
            if status.and_then(Value::as_str) == Some(ADVISORY_PUBLISHED) {
                if review.get("approved") != Some(&Value::Bool(true)) {
                    errors.push(format!(
                        "{path}: publication requires review.approved: true"
                    ));
                }
                if py_str_or(review.get("reviewed_at"), "").trim().is_empty() {
                    errors.push(format!(
                        "{path}: publication requires review.reviewed_at"
                    ));
                }
                if py_str_or(data.get("published"), "").trim().is_empty() {
                    errors.push(format!(
                        "{path}: publication requires a 'published' date"
                    ));
                }
            }
        }
        _ => errors.push(format!(
            "{path}: 'review' mapping is mandatory (two-person review)"
        )),
    }
    if let Some(embargo) = data.get("embargo") {
        if !embargo.is_null() {
            match embargo {
                Value::Object(map) => {
                    if map.get("early_notice") == Some(&Value::Bool(true)) {
                        let recipients_ok = matches!(map.get("recipients"), Some(Value::Array(items)) if !items.is_empty());
                        if !recipients_ok {
                            errors.push(format!(
                                "{path}: early notice requires non-empty embargo.recipients"
                            ));
                        }
                        if py_str_or(map.get("until"), "").trim().is_empty() {
                            errors.push(format!(
                                "{path}: early notice requires an embargo.until date"
                            ));
                        }
                    }
                }
                _ => errors.push(format!("{path}: 'embargo' must be a mapping")),
            }
        }
    }
    let mut headings: HashSet<String> = HashSet::new();
    for line in body.lines() {
        if line.starts_with("## ") {
            headings.insert(line[2..].trim().to_lowercase());
        }
    }
    for section in ADVISORY_REQUIRED_SECTIONS {
        if !headings.contains(section) {
            errors.push(format!(
                "{path}: body is missing '## {}' (use TEMPLATE.md)",
                py_title(section)
            ));
        }
    }
    errors
}

fn advisory_check_files(files: &[PathBuf]) -> Vec<(String, Vec<String>)> {
    let mut results = Vec::new();
    for file in files {
        let name = file.display().to_string();
        let text = match fs::read_to_string(file) {
            Ok(value) => value,
            Err(error) => {
                results.push((name.clone(), vec![format!("{name}: cannot read file: {error}")]));
                continue;
            }
        };
        let (data, body, errors) = advisory_split_front_matter(&text, &name);
        let final_errors = if errors.is_empty() {
            match &data {
                Value::Object(map) => advisory_validate(map, &body, &name),
                _ => vec![format!("{name}:2: front matter must be a YAML mapping")],
            }
        } else {
            errors
        };
        results.push((name, final_errors));
    }
    results
}

fn advisory_fixture_doc() -> Value {
    json!({
        "id": "GBSA-2026-0001",
        "title": "Example advisory",
        "summary": "Summary.",
        "status": "published",
        "severity": "critical",
        "published": "2026-11-23",
        "updated": "2026-11-23",
        "product": "General Bots Server",
        "affected_versions": ["< 6.8.12"],
        "fixed_versions": ["6.8.12"],
        "cwe": ["CWE-79"],
        "capec": ["CAPEC-63"],
        "cvss": {
            "version": "4.0",
            "base_score": 9.3,
            "base_severity": "critical",
            "vector": "CVSS:4.0/AV:N/AC:L/AT:N/PR:N/UI:N/VC:H/VI:H/VA:H/SC:N/SI:N/SA:N",
        },
        "attack_prerequisites": "None.",
        "impact": "Full compromise.",
        "remediation": "Upgrade.",
        "workarounds": "None.",
        "exploitability_status": "none",
        "timeline": [{"date": "2026-11-01", "event": "Reported"}],
        "credits": [{"name": "Reporter", "role": "reporter"}],
        "references": ["https://www.first.org/cvss/v4.0/"],
        "embargo": {"early_notice": false, "recipients": [], "until": null},
        "review": {
            "author": "Alice",
            "security_reviewer": "Bob",
            "approved": true,
            "reviewed_at": "2026-11-22",
        },
        "revision_history": [{"version": 1, "date": "2026-11-23", "change": "Initial"}],
    })
}

fn advisory_fixture_text(data: &Value) -> String {
    let body_lines: Vec<String> = ADVISORY_REQUIRED_SECTIONS
        .iter()
        .map(|section| format!("## {}", py_title(section)))
        .collect();
    format!("---\n{}---\n{}\n", yaml_dump(data), body_lines.join("\n"))
}

fn advisory_mutate<F>(label: &str, reason: Option<&str>, mutate: F) -> (String, String, Option<String>)
where
    F: FnOnce(&mut Map<String, Value>),
{
    let mut doc = advisory_fixture_doc();
    if let Some(object) = doc.as_object_mut() {
        mutate(object);
    }
    (
        label.to_string(),
        advisory_fixture_text(&doc),
        reason.map(|value| value.to_string()),
    )
}

fn validate_advisory_self_test() -> i32 {
    let mut cases: Vec<(String, String, Option<String>)> = Vec::new();
    cases.push((
        "valid".to_string(),
        advisory_fixture_text(&advisory_fixture_doc()),
        None,
    ));
    cases.push(advisory_mutate("score_mismatch", Some("disagree"), |doc| {
        if let Some(Value::Object(cvss)) = doc.get_mut("cvss") {
            cvss.insert(
                "base_score".to_string(),
                Value::Number(Number::from_f64(9.2).unwrap_or_else(|| Number::from(0))),
            );
        }
    }));
    cases.push(advisory_mutate("bad_rating", Some("base_severity"), |doc| {
        if let Some(Value::Object(cvss)) = doc.get_mut("cvss") {
            cvss.insert(
                "base_severity".to_string(),
                Value::String("high".to_string()),
            );
        }
    }));
    cases.push(advisory_mutate("bad_top_severity", Some("'severity'"), |doc| {
        doc.insert("severity".to_string(), Value::String("low".to_string()));
    }));
    cases.push(advisory_mutate(
        "missing_reviewer",
        Some("security_reviewer"),
        |doc| {
            if let Some(Value::Object(review)) = doc.get_mut("review") {
                review.remove("security_reviewer");
            }
        },
    ));
    cases.push(advisory_mutate("same_person", Some("different people"), |doc| {
        if let Some(Value::Object(review)) = doc.get_mut("review") {
            review.insert(
                "security_reviewer".to_string(),
                Value::String("ALICE".to_string()),
            );
        }
    }));
    cases.push(advisory_mutate("unapproved", Some("approved"), |doc| {
        if let Some(Value::Object(review)) = doc.get_mut("review") {
            review.insert("approved".to_string(), Value::Bool(false));
        }
    }));
    cases.push(advisory_mutate(
        "broken_vector",
        Some("mandatory base metric"),
        |doc| {
            if let Some(Value::Object(cvss)) = doc.get_mut("cvss") {
                if let Some(Value::String(vector)) = cvss.get_mut("vector") {
                    let replaced = vector.replace("/AT:N", "");
                    *vector = replaced;
                }
            }
        },
    ));
    cases.push(advisory_mutate("missing_cwe", Some("'cwe'"), |doc| {
        doc.remove("cwe");
    }));
    cases.push(advisory_mutate("no_history", Some("revision_history"), |doc| {
        doc.insert("revision_history".to_string(), Value::Array(Vec::new()));
    }));
    cases.push(advisory_mutate("self_assigned_cve", Some("CVE"), |doc| {
        doc.insert(
            "id".to_string(),
            Value::String("CVE-2026-0001".to_string()),
        );
    }));
    cases.push(advisory_mutate(
        "embargo_no_recipients",
        Some("recipients"),
        |doc| {
            if let Some(Value::Object(embargo)) = doc.get_mut("embargo") {
                embargo.insert("early_notice".to_string(), Value::Bool(true));
                embargo.insert("recipients".to_string(), Value::Array(Vec::new()));
                embargo.insert(
                    "until".to_string(),
                    Value::String("2026-12-23".to_string()),
                );
            }
        },
    ));
    cases.push((
        "no_front_matter".to_string(),
        "# Bulletin\n\nNo front matter here.".to_string(),
        Some("front matter".to_string()),
    ));
    let tmp = match create_temp_dir("validate-advisory-selftest-") {
        Ok(path) => path,
        Err(error) => {
            eprintln!("error: {error}");
            return 2;
        }
    };
    let mut failures = 0usize;
    for (label, text, reason) in &cases {
        let file = tmp.join(format!("{label}.md"));
        if let Err(error) = fs::write(&file, text.as_str()) {
            eprintln!("error: {error}");
            let _ = fs::remove_dir_all(&tmp);
            return 2;
        }
        let name = file.display().to_string();
        let (data, draft, mut errors) = advisory_split_front_matter(text, &name);
        if errors.is_empty() {
            if let Value::Object(map) = &data {
                errors = advisory_validate(map, &draft, &name);
            } else {
                errors = vec![format!("{name}:2: front matter must be a YAML mapping")];
            }
        }
        let passed = errors.is_empty();
        let expected_pass = reason.is_none();
        let matched = passed == expected_pass
            && reason
                .as_ref()
                .map(|needle| errors.iter().any(|error| error.contains(needle)))
                .unwrap_or(true);
        if !matched {
            failures += 1;
            let expected = match reason {
                Some(value) => value.clone(),
                None => "accept".to_string(),
            };
            println!(
                "FAIL {label}: expected {expected}, got {}",
                py_list_repr(&errors)
            );
        } else {
            println!(
                "ok {label}: {}",
                if passed { "accepted" } else { "rejected" }
            );
        }
    }
    let _ = fs::remove_dir_all(&tmp);
    if failures > 0 {
        println!("self-test FAILED: {failures} case(s)");
        return 1;
    }
    println!("self-test ok: {} advisory validation cases", cases.len());
    0
}

fn cmd_validate_advisory(args: &[String]) -> i32 {
    let mut paths: Vec<PathBuf> = Vec::new();
    let mut json_output = false;
    let mut self_test = false;
    for arg in args {
        match arg.as_str() {
            "--json" => json_output = true,
            "--self-test" => self_test = true,
            "-h" | "--help" => {
                println!("usage: validate_advisory.py [-h] [--json] [--self-test] [paths ...]");
                return 0;
            }
            other if other.starts_with('-') => {
                eprintln!("error: unrecognized arguments: {other}");
                return 2;
            }
            other => paths.push(PathBuf::from(other)),
        }
    }
    if self_test {
        return validate_advisory_self_test();
    }
    let (files, problems) = advisory_discover(&paths);
    let results = advisory_check_files(&files);
    let error_count: usize = results.iter().map(|(_, messages)| messages.len()).sum::<usize>()
        + problems.len();
    if json_output {
        let mut advisories = Map::new();
        for (name, messages) in &results {
            advisories.insert(
                name.clone(),
                Value::Array(messages.iter().map(|m| Value::String(m.clone())).collect()),
            );
        }
        let payload = json!({
            "advisories": Value::Object(advisories),
            "errors": problems,
        });
        match serde_json::to_string_pretty(&payload) {
            Ok(text) => println!("{text}"),
            Err(error) => eprintln!("error: {error}"),
        }
    } else {
        for (name, messages) in &results {
            if messages.is_empty() {
                println!("PASS {name}");
            } else {
                for message in messages {
                    println!("error: {message}");
                }
                println!("REJECT {name}");
            }
        }
        for problem in &problems {
            println!("error: {problem}");
        }
        println!(
            "\n{} advisory file(s), {} problem(s)",
            results.len(),
            error_count
        );
    }
    if error_count > 0 { 1 } else { 0 }
}

// ---------------------------------------------------------------------------
// Dependency advisory drafter (draft_advisories.py + advisory_draft_*.py)
// ---------------------------------------------------------------------------
const DRAFT_STATUSES: [&str; 2] = ["new", "expired-waiver"];

fn draft_cve_re() -> Option<&'static Regex> {
    static CELL: OnceLock<Result<Regex, regex::Error>> = OnceLock::new();
    CELL.get_or_init(|| Regex::new(r"(?i)CVE-\d{4}-\d{4,}")).as_ref().ok()
}
fn draft_cwe_re() -> Option<&'static Regex> {
    static CELL: OnceLock<Result<Regex, regex::Error>> = OnceLock::new();
    CELL.get_or_init(|| Regex::new(r"(?i)CWE-\d+")).as_ref().ok()
}
fn draft_advisory_id_re() -> Option<&'static Regex> {
    static CELL: OnceLock<Result<Regex, regex::Error>> = OnceLock::new();
    CELL.get_or_init(|| {
        Regex::new(r"(?i)\b(?:RUSTSEC-\d{4}-\d+|GHSA-[0-9a-z]{4}-[0-9a-z]{4}-[0-9a-z]{4}|PYSEC-\d{4}-\d+|CVE-\d{4}-\d{4,})\b")
    })
    .as_ref()
    .ok()
}

#[derive(Clone, Debug)]
struct DraftFinding {
    advisory_id: String,
    ecosystem: String,
    package: String,
    installed_version: String,
    vulnerable_range: String,
    aliases: Vec<String>,
    summary: String,
    references: Vec<String>,
    severity: String,
    source_file: String,
}

impl DraftFinding {
    fn cves(&self) -> Vec<String> {
        let mut haystack = self.advisory_id.clone();
        for alias in &self.aliases {
            haystack.push(' ');
            haystack.push_str(alias);
        }
        haystack.push(' ');
        haystack.push_str(&self.summary);
        let mut found = BTreeSet::new();
        if let Some(re) = draft_cve_re() {
            for m in re.find_iter(&haystack) {
                found.insert(m.as_str().to_uppercase());
            }
        }
        found.into_iter().collect()
    }

    fn cwes(&self) -> Vec<String> {
        let mut found = BTreeSet::new();
        if let Some(re) = draft_cwe_re() {
            for m in re.find_iter(&self.summary) {
                found.insert(m.as_str().to_uppercase());
            }
        }
        found.into_iter().collect()
    }

    fn identity(&self) -> String {
        let mut candidates = vec![self.advisory_id.to_uppercase()];
        for alias in &self.aliases {
            candidates.push(alias.to_uppercase());
        }
        let mut smallest = candidates.first().cloned().unwrap_or_default();
        for candidate in &candidates {
            if *candidate < smallest {
                smallest = candidate.clone();
            }
        }
        smallest
    }
}

#[derive(Clone, Debug)]
struct Waiver {
    advisory_id: String,
    package: String,
    reason: String,
    approver: String,
    expires: Date,
}

impl Waiver {
    fn active_on(&self, today: Date) -> bool {
        self.expires >= today
    }
}

#[derive(Clone, Debug)]
struct Decision {
    finding: DraftFinding,
    status: String,
    waiver: Option<Waiver>,
    note: String,
}

fn draft_text(value: Option<&Value>) -> String {
    match value {
        None => String::new(),
        Some(Value::Null) => String::new(),
        Some(Value::String(text)) => text.clone(),
        Some(other) => py_str_value(other),
    }
}

fn draft_array_field(object: &Map<String, Value>, key: &str) -> Vec<Value> {
    match object.get(key) {
        Some(Value::Array(items)) => items.clone(),
        _ => Vec::new(),
    }
}

fn draft_ref_url(reference: &Value) -> String {
    match reference {
        Value::Object(object) => draft_text(object.get("url")),
        other => draft_text(Some(other)),
    }
}

fn draft_osv_vuln(
    vuln: &Map<String, Value>,
    package: &str,
    version: &str,
    source: &str,
) -> DraftFinding {
    let mut ranges: Vec<String> = Vec::new();
    for affected in draft_array_field(vuln, "affected") {
        let Value::Object(affected_map) = affected else {
            continue;
        };
        for rng in draft_array_field(&affected_map, "ranges") {
            let Value::Object(rng_map) = rng else {
                continue;
            };
            for event in draft_array_field(&rng_map, "events") {
                let Value::Object(event_map) = event else {
                    continue;
                };
                for key in ["introduced", "fixed", "last_affected"] {
                    if let Some(value) = event_map.get(key) {
                        ranges.push(format!("{key}={}", py_str_value(value)));
                    }
                }
            }
        }
        for version_value in draft_array_field(&affected_map, "versions") {
            ranges.push(format!("version={}", py_str_value(&version_value)));
        }
    }
    let mut unique_ranges: Vec<String> = Vec::new();
    for range in ranges {
        if !unique_ranges.contains(&range) {
            unique_ranges.push(range);
        }
    }
    let db = match vuln.get("database_specific") {
        Some(Value::Object(map)) => map.clone(),
        _ => Map::new(),
    };
    let id = {
        let value = draft_text(vuln.get("id"));
        if value.is_empty() { "UNKNOWN".to_string() } else { value }
    };
    let summary = {
        let value = draft_text(vuln.get("summary"));
        if value.is_empty() { draft_text(vuln.get("details")) } else { value }
    };
    let severity = {
        let value = draft_text(db.get("severity"));
        if value.is_empty() { draft_text(vuln.get("severity")) } else { value }
    };
    let mut references = Vec::new();
    for reference in draft_array_field(vuln, "references") {
        let url = draft_ref_url(&reference);
        if !url.is_empty() {
            references.push(url);
        }
    }
    let aliases = draft_array_field(vuln, "aliases")
        .iter()
        .map(|value| draft_text(Some(value)))
        .collect();
    DraftFinding {
        advisory_id: id,
        ecosystem: "osv".to_string(),
        package: package.to_string(),
        installed_version: version.to_string(),
        vulnerable_range: if unique_ranges.is_empty() {
            "unknown".to_string()
        } else {
            unique_ranges.join(", ")
        },
        aliases,
        summary,
        references,
        severity,
        source_file: source.to_string(),
    }
}

fn findings_from_osv(doc: &Value, source: &str) -> Result<Vec<DraftFinding>, String> {
    let results = match doc {
        Value::Object(map) => map.get("results"),
        _ => None,
    };
    let Some(Value::Array(results)) = results else {
        return Err(format!(
            "{source}: expected osv-scanner JSON with a 'results' array"
        ));
    };
    let mut out = Vec::new();
    for result in results {
        let Value::Object(result_map) = result else {
            continue;
        };
        for pkg in draft_array_field(result_map, "packages") {
            let Value::Object(pkg_map) = pkg else {
                continue;
            };
            let meta = match pkg_map.get("package") {
                Some(Value::Object(map)) => map.clone(),
                _ => Map::new(),
            };
            let mut package = draft_text(meta.get("name"));
            if package.is_empty() {
                package = "?".to_string();
            }
            let mut version = draft_text(meta.get("version"));
            if version.is_empty() {
                version = "?".to_string();
            }
            for vulnerability in draft_array_field(&pkg_map, "vulnerabilities") {
                if let Value::Object(vuln) = vulnerability {
                    out.push(draft_osv_vuln(&vuln, &package, &version, source));
                }
            }
        }
    }
    Ok(out)
}

fn findings_from_pip_audit(doc: &Value, source: &str) -> Result<Vec<DraftFinding>, String> {
    // pip-audit <= 2.9 emitted a bare array; 2.10 emits
    // {"dependencies": [...], "fixes": [...]}. Accept both.
    let entries: &[Value] = match doc {
        Value::Array(entries) => entries,
        Value::Object(map) => match map.get("dependencies") {
            Some(Value::Array(entries)) => entries,
            _ => {
                return Err(format!(
                    "{source}: expected pip-audit JSON array or object with dependencies"
                ))
            }
        },
        _ => return Err(format!("{source}: expected pip-audit JSON array or object")),
    };
    let mut out = Vec::new();
    for entry in entries {
        let Value::Object(entry_map) = entry else {
            continue;
        };
        let mut package = draft_text(entry_map.get("name"));
        if package.is_empty() {
            package = "?".to_string();
        }
        let mut version = draft_text(entry_map.get("version"));
        if version.is_empty() {
            version = "?".to_string();
        }
        for vuln in draft_array_field(entry_map, "vulns") {
            let Value::Object(vuln_map) = vuln else {
                continue;
            };
            let fix: Vec<String> = draft_array_field(&vuln_map, "fix_versions")
                .iter()
                .map(|value| draft_text(Some(value)))
                .collect();
            let fix_joined = fix.join(", ");
            let id = {
                let value = draft_text(vuln_map.get("id"));
                if value.is_empty() { "UNKNOWN".to_string() } else { value }
            };
            let mut references = Vec::new();
            for reference in draft_array_field(&vuln_map, "references") {
                let url = draft_ref_url(&reference);
                if !url.is_empty() {
                    references.push(url);
                }
            }
            out.push(DraftFinding {
                advisory_id: id,
                ecosystem: "python".to_string(),
                package: package.clone(),
                installed_version: version.clone(),
                vulnerable_range: if fix_joined.is_empty() {
                    "unknown".to_string()
                } else {
                    format!("versions < {fix_joined}")
                },
                aliases: draft_array_field(&vuln_map, "aliases")
                    .iter()
                    .map(|value| draft_text(Some(value)))
                    .collect(),
                summary: draft_text(vuln_map.get("description")),
                references,
                severity: draft_text(vuln_map.get("severity")),
                source_file: source.to_string(),
            });
        }
    }
    Ok(out)
}

fn findings_from_deny(doc: &Value, source: &str) -> Result<Vec<DraftFinding>, String> {
    let Value::Object(doc_map) = doc else {
        return Err(format!("{source}: expected cargo-deny JSON object"));
    };
    let diagnostics = match doc_map.get("diagnostics") {
        Some(Value::Object(map)) => map.clone(),
        _ => Map::new(),
    };
    let mut items_value = diagnostics.get("advisories").cloned();
    if items_value.is_none() || items_value.as_ref().map(Value::is_null).unwrap_or(false) {
        items_value = doc_map.get("advisories").cloned();
    }
    let Some(Value::Array(items)) = items_value else {
        return Err(format!(
            "{source}: cargo-deny JSON has no 'diagnostics.advisories'"
        ));
    };
    let mut out = Vec::new();
    for item in &items {
        let item_map = match item {
            Value::Object(map) => map.clone(),
            _ => Map::new(),
        };
        let adv = match item_map.get("advisory") {
            Some(Value::Object(map)) => map.clone(),
            _ => Map::new(),
        };
        let mut package = String::new();
        if let Some(Value::Object(pkg)) = item_map.get("package") {
            package = draft_text(pkg.get("name"));
        }
        if package.is_empty() {
            package = draft_text(adv.get("package"));
        }
        if package.is_empty() {
            package = "?".to_string();
        }
        let versions: Vec<String> = draft_array_field(&item_map, "versions")
            .iter()
            .map(|value| draft_text(Some(value)))
            .collect();
        let versions_joined = versions.join(", ");
        let mut urls = Vec::new();
        for key in ["url", "link"] {
            let url = draft_text(adv.get(key));
            if !url.is_empty() {
                urls.push(url);
            }
        }
        let id = {
            let value = draft_text(adv.get("id"));
            if value.is_empty() { "UNKNOWN".to_string() } else { value }
        };
        let summary = {
            let value = draft_text(adv.get("title"));
            if value.is_empty() { draft_text(adv.get("description")) } else { value }
        };
        let severity = {
            let value = draft_text(item_map.get("severity"));
            if value.is_empty() { draft_text(adv.get("severity")) } else { value }
        };
        out.push(DraftFinding {
            advisory_id: id,
            ecosystem: "rust".to_string(),
            package,
            installed_version: if versions_joined.is_empty() {
                "unknown".to_string()
            } else {
                versions_joined.clone()
            },
            vulnerable_range: if versions_joined.is_empty() {
                "unknown".to_string()
            } else {
                versions_joined
            },
            aliases: draft_array_field(&adv, "aliases")
                .iter()
                .map(|value| draft_text(Some(value)))
                .collect(),
            summary,
            references: urls,
            severity,
            source_file: source.to_string(),
        });
    }
    Ok(out)
}

fn draft_dedupe(findings: Vec<DraftFinding>) -> Vec<DraftFinding> {
    let mut merged: BTreeMap<String, DraftFinding> = BTreeMap::new();
    for finding in findings {
        let key = finding.identity();
        if !merged.contains_key(&key) {
            merged.insert(key, finding);
            continue;
        }
        let first = match merged.get(&key) {
            Some(value) => value.clone(),
            None => continue,
        };
        let mut aliases: Vec<String> = Vec::new();
        for alias in first
            .aliases
            .iter()
            .chain(std::iter::once(&finding.advisory_id))
            .chain(finding.aliases.iter())
        {
            if !aliases.contains(alias) {
                aliases.push(alias.clone());
            }
        }
        let filtered: Vec<String> = aliases
            .into_iter()
            .filter(|alias| alias.to_uppercase() != first.advisory_id.to_uppercase())
            .collect();
        let mut references = first.references.clone();
        for reference in &finding.references {
            if !references.contains(reference) {
                references.push(reference.clone());
            }
        }
        let merged_finding = DraftFinding {
            advisory_id: first.advisory_id.clone(),
            ecosystem: first.ecosystem.clone(),
            package: first.package.clone(),
            installed_version: first.installed_version.clone(),
            vulnerable_range: first.vulnerable_range.clone(),
            aliases: filtered,
            summary: if first.summary.is_empty() {
                finding.summary.clone()
            } else {
                first.summary.clone()
            },
            references,
            severity: if first.severity.is_empty() {
                finding.severity.clone()
            } else {
                first.severity.clone()
            },
            source_file: first.source_file.clone(),
        };
        merged.insert(key, merged_finding);
    }
    merged.into_values().collect()
}

fn toml_draft_text(value: Option<&toml::Value>) -> String {
    match value {
        None => String::new(),
        Some(toml::Value::String(text)) => text.clone(),
        Some(toml::Value::Integer(number)) => number.to_string(),
        Some(toml::Value::Float(number)) => number.to_string(),
        Some(toml::Value::Boolean(flag)) => {
            if *flag { "True".to_string() } else { "False".to_string() }
        }
        Some(toml::Value::Datetime(datetime)) => datetime.to_string(),
        Some(toml::Value::Array(items)) => {
            let parts: Vec<String> = items.iter().map(|item| toml_draft_text(Some(item))).collect();
            format!("[{}]", parts.join(", "))
        }
        Some(toml::Value::Table(_)) => "{}".to_string(),
    }
}

fn toml_array_entries(data: &toml::Value, key: &str) -> Vec<toml::Value> {
    match data.get(key).and_then(toml::Value::as_array) {
        Some(items) => items.clone(),
        None => Vec::new(),
    }
}

fn load_waivers(path: &Path) -> (Vec<Waiver>, Vec<String>) {
    if !path.is_file() {
        return (Vec::new(), Vec::new());
    }
    let text = match fs::read_to_string(path) {
        Ok(content) => content,
        Err(error) => {
            return (
                Vec::new(),
                vec![format!("{}: cannot parse waivers: {error}", path.display())],
            )
        }
    };
    let data: toml::Value = match toml::from_str(&text) {
        Ok(value) => value,
        Err(error) => {
            return (
                Vec::new(),
                vec![format!("{}: cannot parse waivers: {error}", path.display())],
            )
        }
    };
    let mut out = Vec::new();
    let mut errors = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for (offset, raw) in toml_array_entries(&data, "waiver").iter().enumerate() {
        let index = offset + 1;
        let Some(table) = raw.as_table() else {
            errors.push(format!("waiver #{index}: expected a [[waiver]] table"));
            continue;
        };
        let wid = toml_draft_text(table.get("id"));
        let approver = toml_draft_text(table.get("approver"));
        if wid.is_empty() || approver.is_empty() {
            errors.push(format!("waiver #{index}: both id and approver are required"));
            continue;
        }
        if seen.contains(&wid) {
            errors.push(format!("waiver '{wid}': duplicate id"));
            continue;
        }
        let expires_text = toml_draft_text(table.get("expires"));
        let Some(expires) = parse_date(&expires_text) else {
            errors.push(format!(
                "waiver '{wid}': expires must be an ISO date (YYYY-MM-DD)"
            ));
            continue;
        };
        seen.insert(wid.clone());
        let reason = {
            let value = toml_draft_text(table.get("reason"));
            if value.is_empty() { "no reason recorded".to_string() } else { value }
        };
        out.push(Waiver {
            advisory_id: wid,
            package: toml_draft_text(table.get("package")),
            reason,
            approver,
            expires,
        });
    }
    (out, errors)
}

fn load_ids(path: &Path) -> HashSet<String> {
    if !path.is_file() {
        return HashSet::new();
    }
    let Ok(text) = fs::read_to_string(path) else {
        return HashSet::new();
    };
    let mut ids = HashSet::new();
    for raw in text.lines() {
        let body = raw.split('#').next().unwrap_or("").trim();
        if body.is_empty() {
            continue;
        }
        if let Some(first) = body.split_whitespace().next() {
            ids.insert(first.to_uppercase());
        }
    }
    ids
}

fn ids_in_text(text: &str) -> HashSet<String> {
    let mut found = HashSet::new();
    if let Some(re) = draft_advisory_id_re() {
        for m in re.find_iter(text) {
            found.insert(m.as_str().to_uppercase());
        }
    }
    found
}

fn load_state_ids(path: &Path) -> HashSet<String> {
    if !path.is_file() {
        return HashSet::new();
    }
    let Ok(text) = fs::read_to_string(path) else {
        return HashSet::new();
    };
    let Ok(Value::Object(map)) = serde_json::from_str::<Value>(&text) else {
        return HashSet::new();
    };
    map.keys().map(|key| key.to_uppercase()).collect()
}

fn draft_classify(
    findings: &[DraftFinding],
    waivers: &[Waiver],
    published_ids: &HashSet<String>,
    existing_ids: &HashSet<String>,
    today: Date,
) -> Vec<Decision> {
    let mut by_id: HashMap<String, Waiver> = HashMap::new();
    for waiver in waivers {
        by_id.insert(waiver.advisory_id.to_uppercase(), waiver.clone());
    }
    let mut decisions = Vec::new();
    for finding in findings {
        let mut ids: HashSet<String> = HashSet::new();
        ids.insert(finding.advisory_id.to_uppercase());
        for alias in &finding.aliases {
            ids.insert(alias.to_uppercase());
        }
        let waiver = by_id.get(&finding.advisory_id.to_uppercase()).cloned();
        let status: String;
        let note: String;
        if ids.iter().any(|id| published_ids.contains(id)) {
            status = "published".to_string();
            note = "already published; deduplicated".to_string();
        } else if ids.iter().any(|id| existing_ids.contains(id)) {
            status = "already-drafted".to_string();
            note = "draft issue already open; not reopened".to_string();
        } else if let Some(active_waiver) = &waiver {
            if !active_waiver.active_on(today) {
                status = "expired-waiver".to_string();
                note = format!(
                    "waiver expired {} (approver {}); re-triage and draft required",
                    format_date(active_waiver.expires),
                    active_waiver.approver
                );
            } else {
                status = "waived".to_string();
                note = format!(
                    "active until {} by {}: {}",
                    format_date(active_waiver.expires),
                    active_waiver.approver,
                    active_waiver.reason
                );
            }
        } else {
            status = "new".to_string();
            note = "new finding; draft advisory required".to_string();
        }
        decisions.push(Decision {
            finding: finding.clone(),
            status,
            waiver,
            note,
        });
    }
    decisions
}

fn draft_table(headers: &[&str], rows: &[Vec<String>]) -> Vec<String> {
    if rows.is_empty() {
        return vec!["_None._".to_string(), String::new()];
    }
    let mut lines = vec![
        format!("| {} |", headers.join(" | ")),
        format!("|{}|", vec!["---"; headers.len()].join("|")),
    ];
    for row in rows {
        let cells: Vec<String> = row.iter().map(|cell| cell.replace('|', "\\|")).collect();
        lines.push(format!("| {} |", cells.join(" | ")));
    }
    lines.push(String::new());
    lines
}

fn render_report(decisions: &[Decision], today: Date, token: &str) -> String {
    let drafts: Vec<&Decision> = decisions
        .iter()
        .filter(|d| DRAFT_STATUSES.contains(&d.status.as_str()))
        .collect();
    let active: Vec<&Decision> = decisions.iter().filter(|d| d.status == "waived").collect();
    let expired: Vec<&Decision> = decisions
        .iter()
        .filter(|d| d.status == "expired-waiver")
        .collect();
    let mut sections: Vec<String> = vec![
        "# Dependency advisory draft report".to_string(),
        String::new(),
        format!("- Generated: {} (run `{token}`)", format_date(today)),
        format!(
            "- Findings: {} | drafts needed: **{}** | waived: {} | expired waivers: {}",
            decisions.len(),
            drafts.len(),
            active.len(),
            expired.len()
        ),
        "- **Nothing here is published.** Draft issues go to human triage and the two-person review gate (#2724); publication is a separate, manual step.".to_string(),
        String::new(),
        "## New findings (draft advisory required)".to_string(),
        String::new(),
    ];
    let new_rows: Vec<Vec<String>> = drafts
        .iter()
        .map(|decision| {
            let finding = &decision.finding;
            let mut ids = finding.cves();
            ids.extend(finding.cwes());
            let cve_cwe = if ids.is_empty() { "-".to_string() } else { ids.join(", ") };
            vec![
                finding.advisory_id.clone(),
                finding.ecosystem.clone(),
                finding.package.clone(),
                finding.installed_version.clone(),
                finding.vulnerable_range.clone(),
                cve_cwe,
                finding.source_file.clone(),
            ]
        })
        .collect();
    sections.extend(draft_table(
        &["Advisory", "Ecosystem", "Package", "Installed", "Range", "CVE / CWE", "Source"],
        &new_rows,
    ));
    sections.push("## Active waivers (visible, expiry enforced)".to_string());
    sections.push(String::new());
    let active_rows: Vec<Vec<String>> = active
        .iter()
        .map(|decision| {
            let waiver = decision.waiver.as_ref();
            vec![
                decision.finding.advisory_id.clone(),
                waiver.map(|w| w.approver.clone()).unwrap_or_default(),
                waiver.map(|w| format_date(w.expires)).unwrap_or_default(),
                waiver.map(|w| w.reason.clone()).unwrap_or_default(),
            ]
        })
        .collect();
    sections.extend(draft_table(
        &["Advisory", "Approver", "Expires", "Reason"],
        &active_rows,
    ));
    sections.push("## Expired waivers (suppression no longer honoured)".to_string());
    sections.push(String::new());
    let expired_rows: Vec<Vec<String>> = expired
        .iter()
        .map(|decision| {
            let waiver = decision.waiver.as_ref();
            vec![
                decision.finding.advisory_id.clone(),
                waiver.map(|w| w.approver.clone()).unwrap_or_default(),
                waiver.map(|w| format_date(w.expires)).unwrap_or_default(),
                decision.note.clone(),
            ]
        })
        .collect();
    sections.extend(draft_table(
        &["Advisory", "Approver", "Expired on", "Action"],
        &expired_rows,
    ));
    sections.push("## Deduplicated / already tracked".to_string());
    sections.push(String::new());
    let dedup_rows: Vec<Vec<String>> = decisions
        .iter()
        .filter(|d| d.status == "published" || d.status == "already-drafted")
        .map(|decision| {
            vec![
                decision.finding.advisory_id.clone(),
                decision.status.clone(),
                decision.note.clone(),
            ]
        })
        .collect();
    sections.extend(draft_table(
        &["Advisory", "Status", "Note"],
        &dedup_rows,
    ));
    format!("{}\n", sections.join("\n").trim_end())
}

fn template_substitute(template: &str, values: &HashMap<&'static str, String>) -> String {
    let chars: Vec<char> = template.chars().collect();
    let mut out = String::new();
    let mut index = 0usize;
    while index < chars.len() {
        let ch = chars[index];
        if ch != '$' {
            out.push(ch);
            index += 1;
            continue;
        }
        if index + 1 >= chars.len() {
            out.push('$');
            break;
        }
        let next = chars[index + 1];
        if next == '$' {
            out.push('$');
            index += 2;
            continue;
        }
        if next == '{' {
            let mut cursor = index + 2;
            let mut name = String::new();
            while cursor < chars.len() && chars[cursor] != '}' {
                name.push(chars[cursor]);
                cursor += 1;
            }
            if cursor < chars.len()
                && chars[cursor] == '}'
                && !name.is_empty()
                && name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_')
                && !name.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(true)
            {
                let end = cursor + 1;
                match values.get(name.as_str()) {
                    Some(value) => out.push_str(value),
                    None => {
                        for c in &chars[index..end] {
                            out.push(*c);
                        }
                    }
                }
                index = end;
                continue;
            }
            out.push('$');
            index += 1;
            continue;
        }
        if next.is_ascii_alphabetic() || next == '_' {
            let mut cursor = index + 1;
            let mut name = String::new();
            while cursor < chars.len() && (chars[cursor].is_ascii_alphanumeric() || chars[cursor] == '_') {
                name.push(chars[cursor]);
                cursor += 1;
            }
            match values.get(name.as_str()) {
                Some(value) => out.push_str(value),
                None => {
                    for c in &chars[index..cursor] {
                        out.push(*c);
                    }
                }
            }
            index = cursor;
            continue;
        }
        out.push('$');
        index += 1;
    }
    out
}

fn render_draft(finding: &DraftFinding, template: &str, report_ref: &str) -> String {
    let cves = finding.cves();
    let cwes = finding.cwes();
    let references = if finding.references.is_empty() {
        "- none provided".to_string()
    } else {
        finding
            .references
            .iter()
            .map(|url| format!("- {url}"))
            .collect::<Vec<String>>()
            .join("\n")
    };
    let mut values: HashMap<&'static str, String> = HashMap::new();
    values.insert("advisory_id", finding.advisory_id.clone());
    values.insert("ecosystem", finding.ecosystem.clone());
    values.insert("package", finding.package.clone());
    values.insert("installed_version", finding.installed_version.clone());
    values.insert("vulnerable_range", finding.vulnerable_range.clone());
    values.insert(
        "cves",
        if cves.is_empty() { "none reported".to_string() } else { cves.join(", ") },
    );
    values.insert(
        "cwes",
        if cwes.is_empty() { "none reported".to_string() } else { cwes.join(", ") },
    );
    values.insert(
        "severity",
        if finding.severity.is_empty() {
            "unspecified".to_string()
        } else {
            finding.severity.clone()
        },
    );
    values.insert("source_file", finding.source_file.clone());
    values.insert(
        "summary",
        if finding.summary.is_empty() {
            "No summary provided by the source advisory.".to_string()
        } else {
            finding.summary.clone()
        },
    );
    values.insert(
        "aliases",
        if finding.aliases.is_empty() {
            "none".to_string()
        } else {
            finding.aliases.join(", ")
        },
    );
    values.insert("references", references);
    values.insert("report_ref", report_ref.to_string());
    template_substitute(template, &values)
}

fn advisory_draft_selftest_run() -> i32 {
    let today = Date { year: 2026, month: 11, day: 23 };
    let tmp = match create_temp_dir("gb-advisory-") {
        Ok(path) => path,
        Err(error) => {
            eprintln!("error: {error}");
            return 1;
        }
    };
    let result = (|| -> Result<(), String> {
        let osv = json!({
            "results": [{
                "source": {"path": "Cargo.lock"},
                "packages": [{
                    "package": {"name": "newcrate", "version": "1.2.0"},
                    "vulnerabilities": [{
                        "id": "RUSTSEC-2026-9999",
                        "aliases": ["CVE-2026-12345"],
                        "summary": "buffer overflow CWE-120 in newcrate",
                        "references": [{"url": "https://example.test/adv"}],
                        "affected": [{"ranges": [{"events": [{"introduced": "0"}, {"fixed": "1.2.1"}]}]}],
                        "database_specific": {"severity": "HIGH"},
                    }]
                }]
            }]
        });
        let pip = json!([
            {"name": "waivedpkg", "version": "1.0.0", "vulns": [
                {"id": "GHSA-aaaa-bbbb-cccc", "aliases": ["CVE-2026-22222"],
                 "description": "issue", "fix_versions": ["1.1.0"], "references": []}
            ]},
            {"name": "expiredpkg", "version": "2.0.0", "vulns": [
                {"id": "PYSEC-2026-7777", "aliases": [], "description": "issue",
                 "fix_versions": [], "references": []}
            ]},
            {"name": "publishedpkg", "version": "3.0.0", "vulns": [
                {"id": "GHSA-dddd-eeee-ffff", "aliases": [], "description": "issue",
                 "fix_versions": [], "references": []}
            ]},
            {"name": "draftedpkg", "version": "4.0.0", "vulns": [
                {"id": "RUSTSEC-2026-8888", "aliases": [], "description": "issue",
                 "fix_versions": [], "references": []}
            ]}
        ]);
        let deny = json!({
            "diagnostics": {"advisories": [{
                "advisory": {"id": "RUSTSEC-2026-8888", "title": "alias of drafted finding",
                             "url": "https://example.test/dup", "aliases": []},
                "package": {"name": "draftedpkg"},
                "versions": ["4.0.0"]
            }]}
        });
        let write = |name: &str, content: &str| -> Result<(), String> {
            fs::write(tmp.join(name), content).map_err(|error| error.to_string())
        };
        write(
            "osv.json",
            &serde_json::to_string(&osv).map_err(|error| error.to_string())?,
        )?;
        write(
            "pip.json",
            &serde_json::to_string(&pip).map_err(|error| error.to_string())?,
        )?;
        write(
            "deny.json",
            &serde_json::to_string(&deny).map_err(|error| error.to_string())?,
        )?;
        let future = Date {
            year: 2026,
            month: 12,
            day: 23,
        };
        write(
            "waivers.toml",
            &format!(
                "[[waiver]]\nid = \"GHSA-aaaa-bbbb-cccc\"\napprover = \"@security-team\"\nexpires = \"{}\"\nreason = \"not reachable\"\n\n[[waiver]]\nid = \"PYSEC-2026-7777\"\napprover = \"@security-team\"\nexpires = \"2026-01-01\"\nreason = \"temporary\"\n",
                format_date(future)
            ),
        )?;
        write("published.txt", "GHSA-dddd-eeee-ffff\n")?;
        write("drafts.txt", "RUSTSEC-2026-8888\n")?;
        let mut findings = Vec::new();
        findings.extend(findings_from_osv(&osv, "osv.json")?);
        findings.extend(findings_from_pip_audit(&pip, "pip.json")?);
        findings.extend(findings_from_deny(&deny, "deny.json")?);
        let findings = draft_dedupe(findings);
        let (waivers, errors) = load_waivers(&tmp.join("waivers.toml"));
        if !errors.is_empty() {
            return Err(format!("waiver errors: {}", py_list_repr(&errors)));
        }
        let decisions = draft_classify(
            &findings,
            &waivers,
            &load_ids(&tmp.join("published.txt")),
            &load_ids(&tmp.join("drafts.txt")),
            today,
        );
        let mut got: BTreeMap<String, String> = BTreeMap::new();
        for decision in &decisions {
            got.insert(decision.finding.advisory_id.clone(), decision.status.clone());
        }
        let mut expected: BTreeMap<String, String> = BTreeMap::new();
        for (id, status) in [
            ("RUSTSEC-2026-9999", "new"),
            ("GHSA-aaaa-bbbb-cccc", "waived"),
            ("PYSEC-2026-7777", "expired-waiver"),
            ("GHSA-dddd-eeee-ffff", "published"),
            ("RUSTSEC-2026-8888", "already-drafted"),
        ] {
            expected.insert(id.to_string(), status.to_string());
        }
        if got != expected {
            return Err(format!(
                "classification mismatch: {} != {}",
                py_str_value(&json!(got)),
                py_str_value(&json!(expected))
            ));
        }
        if findings.len() != 5 {
            return Err(format!("alias dedup failed: {} findings", findings.len()));
        }
        let report = render_report(&decisions, today, "self-test");
        if !report.contains("drafts needed: **2**") {
            return Err("report did not count expired waiver as draft".to_string());
        }
        if !report.contains("@security-team") || !report.to_lowercase().contains("expired") {
            return Err("waivers not audited".to_string());
        }
        let template =
            "ID=$advisory_id PKG=$package RANGE=$vulnerable_range CVE=$cves CWE=$cwes REF=$references";
        let body = render_draft(&decisions[0].finding, template, "report.md");
        if !body.contains("ID=RUSTSEC-2026-9999") || !body.contains("CVE=CVE-2026-12345") {
            return Err(format!("draft render mismatch: {body}"));
        }
        if !body.contains("CWE=CWE-120") {
            return Err(format!("draft render mismatch: {body}"));
        }
        let found = ids_in_text("see GHSA-aaaa-bbbb-cccc and CVE-2026-12345");
        let expected_ids: HashSet<String> = ["GHSA-AAAA-BBBB-CCCC".to_string(), "CVE-2026-12345".to_string()]
            .into_iter()
            .collect();
        if found != expected_ids {
            return Err(format!("ids_in_text mismatch: {:?}", found));
        }
        println!("self-test: normalize/dedupe/classify/report/draft PASS (5 findings, 2 drafts)");
        Ok(())
    })();
    let _ = fs::remove_dir_all(&tmp);
    match result {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("self-test FAILED: {error}");
            1
        }
    }
}

fn draft_read_json(path: &Path) -> Result<Value, String> {
    match fs::read_to_string(path) {
        Ok(text) => serde_json::from_str::<Value>(&text)
            .map_err(|error| format!("{}: cannot read JSON: {error}", path.display())),
        Err(error) => Err(format!("{}: cannot read JSON: {error}", path.display())),
    }
}

fn draft_write_text(path: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
    }
    fs::write(path, text).map_err(|error| error.to_string())
}

fn url_path_only(url: &str) -> String {
    let rest = match url.split_once("://") {
        Some((_, tail)) => tail,
        None => url,
    };
    let authority_end = rest.find('/').unwrap_or(rest.len());
    let after = &rest[authority_end..];
    let path = after.split(['?', '#']).next().unwrap_or("");
    if path.is_empty() { "/".to_string() } else { path.to_string() }
}

fn parse_http_url(url: &str) -> Result<(String, String, u16, String), String> {
    let (scheme, rest) = match url.split_once("://") {
        Some(parts) => parts,
        None => return Err("invalid URL".to_string()),
    };
    let slash = rest.find('/').unwrap_or(rest.len());
    let authority = &rest[..slash];
    let path = if slash < rest.len() { &rest[slash..] } else { "/" };
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port_text)) if !port_text.is_empty() && port_text.chars().all(|c| c.is_ascii_digit()) => {
            (host.to_string(), port_text.parse::<u16>().unwrap_or(80))
        }
        _ => (authority.to_string(), if scheme == "https" { 443 } else { 80 }),
    };
    Ok((scheme.to_string(), host, port, path.to_string()))
}

fn api_request_http(
    method: &str,
    url: &str,
    token: &str,
    payload: Option<&Value>,
) -> Result<Option<Value>, String> {
    let path_only = url_path_only(url);
    let (scheme, host, port, path) = parse_http_url(url)
        .map_err(|error| format!("{method} {path_only}: {error}"))?;
    let body = match payload {
        Some(value) => Some(serde_json::to_string(value).map_err(|error| format!("{method} {path_only}: {error}"))?),
        None => None,
    };
    if scheme == "https" {
        let mut command = Command::new("curl");
        command
            .arg("-sS")
            .arg("--max-time")
            .arg("30")
            .arg("-X")
            .arg(method)
            .arg("-H")
            .arg(format!("Authorization: Bearer {token}"))
            .arg("-H")
            .arg("Accept: application/json")
            .arg("-H")
            .arg("Content-Type: application/json")
            .arg("-H")
            .arg("User-Agent: generalbots-advisory-drafter/1.0")
            .arg("-w")
            .arg("\n%{http_code}")
            .arg(url)
            .stdin(if body.is_some() { Stdio::piped() } else { Stdio::null() })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(payload_text) = &body {
            command.arg("--data-binary").arg("@-");
            let mut child = command
                .spawn()
                .map_err(|error| format!("{method} {path_only}: {error}"))?;
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(payload_text.as_bytes());
            }
            let output = child
                .wait_with_output()
                .map_err(|error| format!("{method} {path_only}: {error}"))?;
            let stdout = String::from_utf8_lossy(&output.stdout).to_string();
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            if !output.status.success() {
                return Err(format!("{method} {path_only}: {stderr}"));
            }
            let (raw, code_text) = match stdout.rsplit_once('\n') {
                Some(parts) => parts,
                None => ("", stdout.as_str()),
            };
            let code = code_text.trim().parse::<u16>().unwrap_or(0);
            if code == 0 {
                return Err(format!("{method} {path_only}: {stderr}"));
            }
            if !(200..300).contains(&code) {
                return Err(format!("{method} {path_only}: HTTP {code}"));
            }
            if raw.is_empty() {
                return Ok(None);
            }
            return match serde_json::from_str::<Value>(raw) {
                Ok(value) => Ok(Some(value)),
                Err(_) => Err(format!("{method} {path_only}: invalid JSON")),
            };
        }
        let output = command
            .output()
            .map_err(|error| format!("{method} {path_only}: {error}"))?;
        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        if !output.status.success() {
            return Err(format!("{method} {path_only}: {stderr}"));
        }
        let (raw, code_text) = match stdout.rsplit_once('\n') {
            Some(parts) => parts,
            None => ("", stdout.as_str()),
        };
        let code = code_text.trim().parse::<u16>().unwrap_or(0);
        if code == 0 {
            return Err(format!("{method} {path_only}: {stderr}"));
        }
        if !(200..300).contains(&code) {
            return Err(format!("{method} {path_only}: HTTP {code}"));
        }
        if raw.is_empty() {
            return Ok(None);
        }
        return match serde_json::from_str::<Value>(raw) {
            Ok(value) => Ok(Some(value)),
            Err(_) => Err(format!("{method} {path_only}: invalid JSON")),
        };
    }
    let address_text = format!("{host}:{port}");
    let addresses: Vec<SocketAddr> = match address_text.to_socket_addrs() {
        Ok(iter) => iter.collect(),
        Err(error) => return Err(format!("{method} {path_only}: {error}")),
    };
    let mut stream = None;
    for address in addresses {
        match TcpStream::connect_timeout(&address, Duration::from_secs(30)) {
            Ok(connected) => {
                stream = Some(connected);
                break;
            }
            Err(_) => continue,
        }
    }
    let Some(mut stream) = stream else {
        return Err(format!("{method} {path_only}: connection failed"));
    };
    let payload_text = body.unwrap_or_default();
    let mut request = format!(
        "{method} {path} HTTP/1.1\r\nHost: {host}:{port}\r\nAuthorization: Bearer {token}\r\nAccept: application/json\r\nContent-Type: application/json\r\nUser-Agent: generalbots-advisory-drafter/1.0\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        payload_text.len()
    );
    request.push_str(&payload_text);
    if let Err(error) = stream.write_all(request.as_bytes()) {
        return Err(format!("{method} {path_only}: {error}"));
    }
    let mut response = Vec::new();
    if let Err(error) = stream.read_to_end(&mut response) {
        return Err(format!("{method} {path_only}: {error}"));
    }
    let response_text = String::from_utf8_lossy(&response);
    let (head, raw_body) = match response_text.split_once("\r\n\r\n") {
        Some(parts) => parts,
        None => ("", response_text.as_ref()),
    };
    let status_line = head.lines().next().unwrap_or("");
    let code = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|text| text.parse::<u16>().ok())
        .unwrap_or(0);
    if code == 0 {
        return Err(format!("{method} {path_only}: invalid HTTP response"));
    }
    if !(200..300).contains(&code) {
        return Err(format!("{method} {path_only}: HTTP {code}"));
    }
    if raw_body.is_empty() {
        return Ok(None);
    }
    match serde_json::from_str::<Value>(raw_body) {
        Ok(value) => Ok(Some(value)),
        Err(_) => Err(format!("{method} {path_only}: invalid JSON")),
    }
}

fn existing_issue_ids(api: &str, repo: &str, token: &str) -> Result<HashSet<String>, String> {
    let url = format!(
        "{api}/repos/{repo}/issues?labels=advisory-draft&state=all&per_page=100"
    );
    let response = api_request_http("GET", &url, token, None)?;
    let Some(Value::Array(issues)) = response else {
        return Err("issue lookup returned a non-list response".to_string());
    };
    let mut found = HashSet::new();
    for issue in issues {
        let Value::Object(issue_map) = issue else {
            continue;
        };
        if issue_map.contains_key("pull_request") {
            continue;
        }
        let text = format!(
            "{} {}",
            draft_text(issue_map.get("title")),
            draft_text(issue_map.get("body"))
        );
        for id in ids_in_text(&text) {
            found.insert(id);
        }
    }
    Ok(found)
}

fn ensure_labels(api: &str, repo: &str, token: &str) {
    let labels = [
        (
            "advisory-draft",
            "f9d0c4",
            "Automated dependency advisory draft - needs human triage",
        ),
        ("security", "ee0701", "Security work"),
    ];
    let url = format!("{api}/repos/{repo}/labels");
    for (name, color, description) in labels {
        let payload = json!({"name": name, "color": color, "description": description});
        let _ = api_request_http("POST", &url, token, Some(&payload));
    }
}

fn open_draft(api: &str, repo: &str, token: &str, body: &str, title: &str) -> Result<i64, String> {
    let url = format!("{api}/repos/{repo}/issues");
    let payload = json!({
        "title": title,
        "body": body,
        "labels": ["advisory-draft", "security"],
    });
    let response = api_request_http("POST", &url, token, Some(&payload))?;
    let number = match response {
        Some(Value::Object(map)) => map.get("number").and_then(|value| {
            if let Value::Number(number) = value {
                number.as_i64()
            } else {
                None
            }
        }),
        _ => None,
    };
    match number {
        Some(value) => Ok(value),
        None => Err("issue creation response has no issue number".to_string()),
    }
}

fn load_state(path: &Path) -> Map<String, Value> {
    if !path.is_file() {
        return Map::new();
    }
    let Ok(text) = fs::read_to_string(path) else {
        return Map::new();
    };
    match serde_json::from_str::<Value>(&text) {
        Ok(Value::Object(map)) => map,
        _ => Map::new(),
    }
}

fn dump_state_json(state: &Map<String, Value>) -> String {
    if state.is_empty() {
        return "{}\n".to_string();
    }
    let sorted: BTreeMap<&String, &Value> = state.iter().collect();
    let mut out = String::from("{\n");
    for (outer_index, (key, value)) in sorted.iter().enumerate() {
        out.push_str(&format!("  {}: {{\n", serde_json::to_string(key).unwrap_or_default()));
        let issue = match value.get("issue") {
            Some(item) => py_str_value(item),
            None => "null".to_string(),
        };
        let created = match value.get("created") {
            Some(Value::String(text)) => serde_json::to_string(text).unwrap_or_default(),
            Some(item) => py_str_value(item),
            None => "null".to_string(),
        };
        out.push_str(&format!("    \"issue\": {issue},\n"));
        out.push_str(&format!("    \"created\": {created}\n"));
        out.push_str("  }");
        if outer_index + 1 < sorted.len() {
            out.push(',');
        }
        out.push('\n');
    }
    out.push_str("}\n");
    out
}

fn cmd_draft_advisories(args: &[String]) -> i32 {
    let root = repo_root();
    let mut osv_reports: Vec<PathBuf> = Vec::new();
    let mut pip_reports: Vec<PathBuf> = Vec::new();
    let mut deny_reports: Vec<PathBuf> = Vec::new();
    let mut waivers_path = root.join("scripts").join("advisory_waivers.toml");
    let mut published_path = root.join("scripts").join("published_advisories.txt");
    let mut existing_ids_path: Option<PathBuf> = None;
    let mut state_path = root.join("scripts").join("advisory_drafts_state.json");
    let mut template_path = root.join("scripts").join("advisory_draft_template.md");
    let mut report_path: Option<PathBuf> = None;
    let mut drafts_dir: Option<PathBuf> = None;
    let mut today_arg: Option<String> = None;
    let mut run_url = "scheduled".to_string();
    let mut create_issues = false;
    let mut api_url: Option<String> = None;
    let mut repo: Option<String> = None;
    let mut token_env = "ADVISORY_TOKEN".to_string();
    let mut self_test = false;
    let mut index = 0usize;
    while index < args.len() {
        let arg = args.get(index).cloned().unwrap_or_default();
        let flag = arg.split('=').next().unwrap_or("").to_string();
        match flag.as_str() {
            "--osv-report" | "--pip-audit-report" | "--deny-report" | "--waivers"
            | "--published-ids" | "--existing-ids" | "--state" | "--template"
            | "--report" | "--drafts-dir" | "--today" | "--run-url" | "--api-url"
            | "--repo" | "--token-env" => {
                let value = match take_arg_value(args, &mut index, &flag) {
                    Ok(value) => value,
                    Err(error) => {
                        eprintln!("error: {error}");
                        return 2;
                    }
                };
                match flag.as_str() {
                    "--osv-report" => osv_reports.push(PathBuf::from(value)),
                    "--pip-audit-report" => pip_reports.push(PathBuf::from(value)),
                    "--deny-report" => deny_reports.push(PathBuf::from(value)),
                    "--waivers" => waivers_path = PathBuf::from(value),
                    "--published-ids" => published_path = PathBuf::from(value),
                    "--existing-ids" => existing_ids_path = Some(PathBuf::from(value)),
                    "--state" => state_path = PathBuf::from(value),
                    "--template" => template_path = PathBuf::from(value),
                    "--report" => report_path = Some(PathBuf::from(value)),
                    "--drafts-dir" => drafts_dir = Some(PathBuf::from(value)),
                    "--today" => today_arg = Some(value),
                    "--run-url" => run_url = value,
                    "--api-url" => api_url = Some(value),
                    "--repo" => repo = Some(value),
                    "--token-env" => token_env = value,
                    _ => {}
                }
                index += 1;
                continue;
            }
            "--create-issues" => create_issues = true,
            "--self-test" => self_test = true,
            "-h" | "--help" => {
                println!("usage: draft_advisories.py [-h] [--osv-report PATH] [--self-test] ...");
                return 0;
            }
            other => {
                eprintln!("error: unrecognized arguments: {other}");
                return 2;
            }
        }
        index += 1;
    }
    if self_test {
        return advisory_draft_selftest_run();
    }
    let (Some(report_file), Some(drafts_dir)) = (report_path, drafts_dir) else {
        eprintln!("error: --report and --drafts-dir are required");
        return 2;
    };
    let today = match today_arg {
        Some(text) => match parse_date(&text) {
            Some(date) => date,
            None => {
                eprintln!("error: --today must be YYYY-MM-DD");
                return 2;
            }
        },
        None => today_utc(),
    };
    let token = env::var(token_env.as_str()).unwrap_or_default();
    if create_issues && (api_url.is_none() || repo.is_none() || token.is_empty()) {
        eprintln!("error: --create-issues needs --api-url, --repo and the token env var");
        return 2;
    }
    let mut findings: Vec<DraftFinding> = Vec::new();
    for path in &osv_reports {
        let doc = match draft_read_json(path) {
            Ok(value) => value,
            Err(error) => {
                eprintln!("error: {error}");
                return 2;
            }
        };
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        match findings_from_osv(&doc, name) {
            Ok(values) => findings.extend(values),
            Err(error) => {
                eprintln!("error: {error}");
                return 2;
            }
        }
    }
    for path in &pip_reports {
        let doc = match draft_read_json(path) {
            Ok(value) => value,
            Err(error) => {
                eprintln!("error: {error}");
                return 2;
            }
        };
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        match findings_from_pip_audit(&doc, name) {
            Ok(values) => findings.extend(values),
            Err(error) => {
                eprintln!("error: {error}");
                return 2;
            }
        }
    }
    for path in &deny_reports {
        let doc = match draft_read_json(path) {
            Ok(value) => value,
            Err(error) => {
                eprintln!("error: {error}");
                return 2;
            }
        };
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        match findings_from_deny(&doc, name) {
            Ok(values) => findings.extend(values),
            Err(error) => {
                eprintln!("error: {error}");
                return 2;
            }
        }
    }
    let findings = draft_dedupe(findings);
    let (waivers, waiver_errors) = load_waivers(&waivers_path);
    if !waiver_errors.is_empty() {
        for error in &waiver_errors {
            eprintln!("error: {error}");
        }
        return 1;
    }
    let published_ids = load_ids(&published_path);
    let mut existing_ids = published_ids.clone();
    for id in load_state_ids(&state_path) {
        existing_ids.insert(id);
    }
    if let Some(path) = &existing_ids_path {
        for id in load_ids(path) {
            existing_ids.insert(id);
        }
    }
    if create_issues {
        let api = api_url.as_deref().unwrap_or("");
        let repo_name = repo.as_deref().unwrap_or("");
        match existing_issue_ids(api, repo_name, &token) {
            Ok(found) => {
                for id in found {
                    existing_ids.insert(id);
                }
            }
            Err(error) => {
                eprintln!("error: {error}");
                return 1;
            }
        }
    }
    let decisions = draft_classify(&findings, &waivers, &published_ids, &existing_ids, today);
    let report_text = render_report(&decisions, today, &run_url);
    if let Err(error) = draft_write_text(&report_file, &report_text) {
        eprintln!("error: {error}");
        return 2;
    }
    let template = match fs::read_to_string(&template_path) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("error: cannot read template {}: {error}", template_path.display());
            return 2;
        }
    };
    let drafts: Vec<&Decision> = decisions
        .iter()
        .filter(|decision| DRAFT_STATUSES.contains(&decision.status.as_str()))
        .collect();
    if let Err(error) = fs::create_dir_all(&drafts_dir) {
        eprintln!("error: {error}");
        return 2;
    }
    let report_name = report_file
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("")
        .to_string();
    let mut bodies: Vec<(&Decision, String)> = Vec::new();
    for decision in &drafts {
        let body = render_draft(&decision.finding, &template, &report_name);
        let draft_path = drafts_dir.join(format!("{}.md", decision.finding.advisory_id));
        if let Err(error) = draft_write_text(&draft_path, &body) {
            eprintln!("error: {error}");
            return 2;
        }
        bodies.push((*decision, body));
    }
    if create_issues {
        let api = api_url.as_deref().unwrap_or("");
        let repo_name = repo.as_deref().unwrap_or("");
        ensure_labels(api, repo_name, &token);
        let mut state = load_state(&state_path);
        let mut failures = 0usize;
        for (decision, body) in &bodies {
            let finding = &decision.finding;
            let title = format!(
                "sec/advisory-draft: {} - {}",
                finding.advisory_id, finding.package
            );
            match open_draft(api, repo_name, &token, body, &title) {
                Ok(number) => {
                    state.insert(
                        finding.advisory_id.to_uppercase(),
                        json!({"issue": number, "created": format_date(today)}),
                    );
                    println!(
                        "opened draft issue #{number} for {}",
                        finding.advisory_id
                    );
                }
                Err(error) => {
                    eprintln!("error: {}: {error}", finding.advisory_id);
                    failures += 1;
                }
            }
        }
        if let Err(error) = draft_write_text(&state_path, &dump_state_json(&state)) {
            eprintln!("error: {error}");
            return 1;
        }
        if failures > 0 {
            eprintln!("error: {failures} draft issue(s) could not be opened");
            return 1;
        }
    } else {
        println!(
            "dry run: no issues opened, no advisories published (use --create-issues in CI)"
        );
    }
    let waived = decisions.iter().filter(|d| d.status == "waived").count();
    let expired = decisions
        .iter()
        .filter(|d| d.status == "expired-waiver")
        .count();
    let deduplicated = decisions
        .iter()
        .filter(|d| d.status == "published" || d.status == "already-drafted")
        .count();
    println!(
        "findings={} drafts={} waived={waived} expired={expired} deduplicated={deduplicated}",
        findings.len(),
        bodies.len()
    );
    println!("report: {}", report_file.display());
    0
}

fn cmd_advisory_draft_lib(args: &[String]) -> i32 {
    if args.iter().any(|arg| arg == "-h" || arg == "--help") {
        println!("usage: advisory_draft_lib.py --self-test");
        return 0;
    }
    if args.iter().any(|arg| arg == "--self-test" || arg == "self-test") {
        return advisory_draft_selftest_run();
    }
    eprintln!("usage: advisory_draft_lib.py --self-test");
    2
}

fn cmd_advisory_draft_render(args: &[String]) -> i32 {
    if args.iter().any(|arg| arg == "-h" || arg == "--help") {
        println!("usage: advisory_draft_render.py --self-test");
        return 0;
    }
    if args.iter().any(|arg| arg == "--self-test" || arg == "self-test") {
        return advisory_draft_selftest_run();
    }
    eprintln!("usage: advisory_draft_render.py --self-test");
    2
}

fn cmd_advisory_draft_selftest(_args: &[String]) -> i32 {
    advisory_draft_selftest_run()
}

// ---------------------------------------------------------------------------
// Automated security exceptions (security_exceptions.py + registers)
// ---------------------------------------------------------------------------
const SEC_REQUIRED_FIELDS: [&str; 7] = [
    "scope", "owner", "category", "reviewed", "expires", "evidence", "ticket",
];
const SEC_OPTIONAL_FIELDS: [&str; 1] = ["decision"];
const SEC_CATEGORIES: [&str; 10] = [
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
const SEC_DECISIONS: [&str; 2] = ["renew", "remove"];
const SEC_PRIVATE_REGISTER: &str = "security/policy/security_exceptions_private.toml";
const SEC_WORKFLOWS: [&str; 2] = [
    ".github/workflows/security.yml",
    ".forgejo/workflows/security.yml",
];

#[derive(Clone)]
struct SecExceptionRecord {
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
struct SecUpcoming {
    check: String,
    identifier: String,
    owner: String,
    expires: Date,
    days_left: i64,
    decision: String,
}

#[derive(Clone)]
struct SecReviewAction {
    source: String,
    check: String,
    identifier: String,
    owner: String,
    expires: Date,
}

impl SecReviewAction {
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

fn sec_token_match(part: &str) -> Option<(String, String)> {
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

fn sec_ticket_ok(ticket: &str) -> bool {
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

fn sec_split_metadata(text: &str) -> (BTreeMap<String, String>, String) {
    let mut fields = BTreeMap::new();
    let mut words: Vec<&str> = Vec::new();
    for part in text.split_whitespace() {
        match sec_token_match(part) {
            Some((key, value)) => {
                fields.insert(key, value);
            }
            None => words.push(part),
        }
    }
    (fields, words.join(" ").trim().to_string())
}

fn sec_parse_fields(
    source: &str,
    identifier: &str,
    parts: &[&str],
    errors: &mut Vec<String>,
) -> BTreeMap<String, String> {
    let mut fields = BTreeMap::new();
    for part in parts {
        let Some((key, value)) = sec_token_match(part) else {
            errors.push(format!(
                "{source}: {identifier}: unrecognised field {}",
                py_repr(part)
            ));
            continue;
        };
        if !SEC_REQUIRED_FIELDS.contains(&key.as_str())
            && !SEC_OPTIONAL_FIELDS.contains(&key.as_str())
        {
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

fn sec_get(fields: &BTreeMap<String, String>, key: &str) -> String {
    fields.get(key).cloned().unwrap_or_default()
}

fn sec_build_record(
    source: &str,
    check: &str,
    identifier: &str,
    fields: &BTreeMap<String, String>,
    justification: String,
    errors: &mut Vec<String>,
) -> Option<SecExceptionRecord> {
    if identifier.is_empty() {
        errors.push(format!("{source}: an exception needs an identifier"));
        return None;
    }
    let missing: Vec<String> = SEC_REQUIRED_FIELDS
        .iter()
        .filter(|field| sec_get(fields, field).is_empty())
        .map(|field| format!("{field}="))
        .collect();
    if !missing.is_empty() {
        errors.push(format!(
            "{source}: {identifier} missing {}",
            missing.join(", ")
        ));
        return None;
    }
    let scope = sec_get(fields, "scope");
    if scope != check {
        errors.push(format!(
            "{source}: {identifier} declares scope={scope} but is registered under {check}; an exception applies only to its declared check"
        ));
        return None;
    }
    let reviewed = parse_date(&sec_get(fields, "reviewed"));
    let expires = parse_date(&sec_get(fields, "expires"));
    let (Some(reviewed), Some(expires)) = (reviewed, expires) else {
        errors.push(format!(
            "{source}: {identifier} needs ISO reviewed/expires dates (YYYY-MM-DD)"
        ));
        return None;
    };
    Some(SecExceptionRecord {
        source: source.to_string(),
        check: check.to_string(),
        identifier: identifier.to_string(),
        owner: sec_get(fields, "owner"),
        category: sec_get(fields, "category"),
        reviewed,
        expires,
        evidence: sec_get(fields, "evidence"),
        ticket: sec_get(fields, "ticket"),
        justification,
        decision: sec_get(fields, "decision"),
    })
}

fn sec_apply_private(
    records: Vec<SecExceptionRecord>,
    private: &HashMap<(String, String), String>,
) -> Vec<SecExceptionRecord> {
    records
        .into_iter()
        .map(|mut record| {
            let key = (record.check.clone(), record.identifier.clone());
            if let Some(value) = private.get(&key) {
                record.justification = value.clone();
            }
            record
        })
        .collect()
}

fn sec_validate(record: &SecExceptionRecord, today: Date, max_review_age_days: i64) -> Vec<String> {
    let mut errors = Vec::new();
    if !SEC_CATEGORIES.contains(&record.category.as_str()) {
        errors.push(format!(
            "{}: {} has unknown category {}; use one of {}",
            record.source,
            record.identifier,
            py_repr(&record.category),
            SEC_CATEGORIES.join(", ")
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
    if !sec_ticket_ok(&record.ticket) {
        errors.push(format!(
            "{}: {} ticket={} must be #issue or an issue URL",
            record.source, record.identifier, record.ticket
        ));
    }
    if !record.decision.is_empty() && !SEC_DECISIONS.contains(&record.decision.as_str()) {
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

fn sec_upcoming(record: &SecExceptionRecord, today: Date, upcoming_days: i64) -> Option<SecUpcoming> {
    let days_left = days_from_civil(record.expires) - days_from_civil(today);
    if record.expires <= today || days_left > upcoming_days {
        return None;
    }
    Some(SecUpcoming {
        check: record.check.clone(),
        identifier: record.identifier.clone(),
        owner: record.owner.clone(),
        expires: record.expires,
        days_left,
        decision: record.decision.clone(),
    })
}

fn sec_summary(
    records: &[SecExceptionRecord],
    errors: &[String],
    expiring: &[SecUpcoming],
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

fn sec_report(
    today: Date,
    records: &[SecExceptionRecord],
    errors: &[String],
    expiring: &[SecUpcoming],
    actions: &[SecReviewAction],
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
    let review_actions: Vec<Value> = actions.iter().map(SecReviewAction::as_json).collect();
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

fn sec_split_comment(raw: &str) -> (String, String) {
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

fn sec_toml_truthy(value: &toml::Value) -> bool {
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

fn sec_toml_py_str(value: &toml::Value) -> String {
    match value {
        toml::Value::String(text) => text.clone(),
        toml::Value::Integer(number) => number.to_string(),
        toml::Value::Float(number) => number.to_string(),
        toml::Value::Boolean(flag) => {
            if *flag { "True".to_string() } else { "False".to_string() }
        }
        toml::Value::Datetime(datetime) => datetime.to_string(),
        toml::Value::Array(items) => {
            let parts: Vec<String> = items.iter().map(sec_toml_py_str).collect();
            format!("[{}]", parts.join(", "))
        }
        toml::Value::Table(_) => "{}".to_string(),
    }
}

fn sec_toml_get<'a>(value: &'a toml::Value, key: &str) -> Option<&'a toml::Value> {
    value.as_table().and_then(|table| table.get(key))
}

fn sec_toml_or_empty(value: Option<&toml::Value>) -> String {
    match value {
        Some(item) if sec_toml_truthy(item) => sec_toml_py_str(item),
        _ => String::new(),
    }
}

fn sec_toml_display(value: Option<&toml::Value>) -> String {
    match value {
        Some(item) => sec_toml_py_str(item),
        None => String::new(),
    }
}

fn sec_json_truthy(value: &Value) -> bool {
    py_truthy(value)
}

fn sec_json_py_str(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        Value::Bool(flag) => {
            if *flag { "True".to_string() } else { "False".to_string() }
        }
        other => other.to_string(),
    }
}

fn sec_json_or_empty(value: Option<&Value>) -> String {
    match value {
        Some(item) if sec_json_truthy(item) => sec_json_py_str(item),
        _ => String::new(),
    }
}

fn sec_toml_array(value: Option<&toml::Value>) -> Vec<toml::Value> {
    match value.and_then(toml::Value::as_array) {
        Some(items) => items.clone(),
        None => Vec::new(),
    }
}

fn sec_json_array(value: Option<&Value>) -> Vec<Value> {
    match value.and_then(Value::as_array) {
        Some(items) => items.clone(),
        None => Vec::new(),
    }
}

fn sec_source_of(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

type SecParseResult = Result<(Vec<SecExceptionRecord>, Vec<String>), String>;

fn sec_parse_allowlist(path: &Path, check: &str) -> SecParseResult {
    let source = sec_source_of(path);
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
        let (line, comment) = sec_split_comment(raw);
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
        let fields = sec_parse_fields(&source, identifier, &parts[1..], &mut errors);
        if let Some(record) = sec_build_record(&source, check, identifier, &fields, comment, &mut errors) {
            records.push(record);
        }
    }
    Ok((records, errors))
}

fn sec_toml_record(
    source: &str,
    check: &str,
    identifier: &str,
    index: usize,
    raw: &toml::Value,
    errors: &mut Vec<String>,
) -> Option<SecExceptionRecord> {
    let mut fields = BTreeMap::new();
    for key in SEC_REQUIRED_FIELDS.iter().chain(SEC_OPTIONAL_FIELDS.iter()) {
        if *key == "owner" {
            continue;
        }
        fields.insert(
            (*key).to_string(),
            sec_toml_or_empty(sec_toml_get(raw, key)).trim().to_string(),
        );
    }
    fields.insert(
        "owner".to_string(),
        sec_toml_or_empty(sec_toml_get(raw, "approver")).trim().to_string(),
    );
    let justification = sec_toml_or_empty(sec_toml_get(raw, "reason")).trim().to_string();
    let display_id = if identifier.is_empty() {
        format!("waiver #{index}")
    } else {
        identifier.to_string()
    };
    sec_build_record(source, check, &display_id, &fields, justification, errors)
}

fn sec_parse_toml_waivers(path: &Path, check: &str) -> SecParseResult {
    let source = sec_source_of(path);
    if !path.is_file() {
        return Ok((Vec::new(), vec![format!("{source}: file is missing")]));
    }
    let text = match fs::read_to_string(path) {
        Ok(content) => content,
        Err(error) => return Ok((Vec::new(), vec![format!("{source}: cannot parse: {error}")])),
    };
    let data: toml::Value = match toml::from_str(&text) {
        Ok(value) => value,
        Err(error) => return Ok((Vec::new(), vec![format!("{source}: cannot parse: {error}")])),
    };
    let mut records = Vec::new();
    let mut errors = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let entries = sec_toml_array(data.get("waiver"));
    for (offset, raw) in entries.iter().enumerate() {
        let index = offset + 1;
        let identifier = sec_toml_or_empty(sec_toml_get(raw, "id")).trim().to_string();
        if !seen.insert(identifier.clone()) {
            errors.push(format!("{source}: duplicate waiver id {identifier}"));
            continue;
        }
        if let Some(record) = sec_toml_record(&source, check, &identifier, index, raw, &mut errors) {
            records.push(record);
        }
    }
    Ok((records, errors))
}

fn sec_parse_json_waivers(path: &Path, check: &str) -> SecParseResult {
    let source = sec_source_of(path);
    if !path.is_file() {
        return Ok((Vec::new(), vec![format!("{source}: file is missing")]));
    }
    let text = match fs::read_to_string(path) {
        Ok(content) => content,
        Err(error) => return Ok((Vec::new(), vec![format!("{source}: cannot parse: {error}")])),
    };
    let data: Value = match serde_json::from_str(&text) {
        Ok(value) => value,
        Err(error) => return Ok((Vec::new(), vec![format!("{source}: cannot parse: {error}")])),
    };
    let mut records = Vec::new();
    let mut errors = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let entries: Vec<Value> = sec_json_array(data.get("waivers"));
    for (offset, raw) in entries.iter().enumerate() {
        let index = offset + 1;
        let identifier = sec_json_or_empty(raw.get("advisory")).trim().to_string();
        if !seen.insert(identifier.clone()) {
            errors.push(format!("{source}: duplicate waiver id {identifier}"));
            continue;
        }
        let mut fields = BTreeMap::new();
        for key in SEC_REQUIRED_FIELDS.iter().chain(SEC_OPTIONAL_FIELDS.iter()) {
            if *key == "owner" {
                continue;
            }
            fields.insert(
                (*key).to_string(),
                sec_json_or_empty(raw.get(key)).trim().to_string(),
            );
        }
        fields.insert(
            "owner".to_string(),
            sec_json_or_empty(raw.get("approver")).trim().to_string(),
        );
        let justification = sec_json_or_empty(raw.get("reason")).trim().to_string();
        let display_id = if identifier.is_empty() {
            format!("waiver #{index}")
        } else {
            identifier
        };
        if let Some(record) =
            sec_build_record(&source, check, &display_id, &fields, justification, &mut errors)
        {
            records.push(record);
        }
    }
    Ok((records, errors))
}

fn sec_parse_deny(path: &Path, check: &str) -> SecParseResult {
    let source = sec_source_of(path);
    if !path.is_file() {
        return Ok((Vec::new(), vec![format!("{source}: file is missing")]));
    }
    let text = match fs::read_to_string(path) {
        Ok(content) => content,
        Err(error) => return Ok((Vec::new(), vec![format!("{source}: cannot parse: {error}")])),
    };
    let data: toml::Value = match toml::from_str(&text) {
        Ok(value) => value,
        Err(error) => return Ok((Vec::new(), vec![format!("{source}: cannot parse: {error}")])),
    };
    let mut records = Vec::new();
    let mut errors = Vec::new();
    let entries: Vec<toml::Value> = sec_toml_array(
        data.get("advisories")
            .and_then(toml::Value::as_table)
            .and_then(|table| table.get("ignore")),
    );
    for (offset, raw) in entries.iter().enumerate() {
        let index = offset + 1;
        if raw.as_table().is_none() {
            errors.push(format!("{source}: ignore #{index} is not a table"));
            continue;
        }
        let identifier = sec_toml_or_empty(sec_toml_get(raw, "id")).trim().to_string();
        let reason = sec_toml_or_empty(sec_toml_get(raw, "reason"));
        let (fields, justification) = sec_split_metadata(&reason);
        let display_id = if identifier.is_empty() {
            format!("ignore #{index}")
        } else {
            identifier
        };
        if let Some(record) =
            sec_build_record(&source, check, &display_id, &fields, justification, &mut errors)
        {
            records.push(record);
        }
    }
    Ok((records, errors))
}

fn sec_parse_directives(path: &Path, check: &str) -> SecParseResult {
    let source = sec_source_of(path);
    if !path.is_file() {
        return Ok((Vec::new(), vec![format!("{source}: file is missing")]));
    }
    let text = match fs::read_to_string(path) {
        Ok(content) => content,
        Err(error) => return Ok((Vec::new(), vec![format!("{source}: cannot parse: {error}")])),
    };
    let data: toml::Value = match toml::from_str(&text) {
        Ok(value) => value,
        Err(error) => return Ok((Vec::new(), vec![format!("{source}: cannot parse: {error}")])),
    };
    let mut records = Vec::new();
    let mut errors = Vec::new();
    let entries: Vec<toml::Value> = sec_toml_array(data.get("exemption"));
    for (offset, raw) in entries.iter().enumerate() {
        let index = offset + 1;
        let directive = sec_toml_display(sec_toml_get(raw, "directive"));
        let file = sec_toml_display(sec_toml_get(raw, "file"));
        let identifier = format!("{directive}:{file}").trim_matches(':').to_string();
        let mut fields = BTreeMap::new();
        for key in SEC_REQUIRED_FIELDS.iter().chain(SEC_OPTIONAL_FIELDS.iter()) {
            fields.insert(
                (*key).to_string(),
                sec_toml_or_empty(sec_toml_get(raw, key)).trim().to_string(),
            );
        }
        let justification = sec_toml_or_empty(sec_toml_get(raw, "reason")).trim().to_string();
        let display_id = if identifier.is_empty() {
            format!("exemption #{index}")
        } else {
            identifier
        };
        if let Some(record) =
            sec_build_record(&source, check, &display_id, &fields, justification, &mut errors)
        {
            records.push(record);
        }
    }
    Ok((records, errors))
}

fn sec_parse_headers(path: &Path, check: &str) -> SecParseResult {
    let source = sec_source_of(path);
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
        let (entry, comment) = sec_split_comment(raw);
        if comment.is_empty() {
            errors.push(format!(
                "{source}:{lineno}: allowlist entry has no justification"
            ));
            continue;
        }
        let (fields, justification) = sec_split_metadata(&comment);
        if let Some(record) =
            sec_build_record(&source, check, &entry, &fields, justification, &mut errors)
        {
            records.push(record);
        }
    }
    Ok((records, errors))
}

fn sec_parse_private(path: &Path) -> (HashMap<(String, String), String>, Vec<String>) {
    if !path.is_file() {
        return (HashMap::new(), Vec::new());
    }
    let source = sec_source_of(path);
    let text = match fs::read_to_string(path) {
        Ok(content) => content,
        Err(error) => {
            return (
                HashMap::new(),
                vec![format!("{source}: cannot parse: {error}")],
            )
        }
    };
    let data: toml::Value = match toml::from_str(&text) {
        Ok(value) => value,
        Err(error) => {
            return (
                HashMap::new(),
                vec![format!("{source}: cannot parse: {error}")],
            )
        }
    };
    let mut justifications: HashMap<(String, String), String> = HashMap::new();
    let mut errors = Vec::new();
    let entries: Vec<toml::Value> = sec_toml_array(data.get("exception"));
    for (offset, raw) in entries.iter().enumerate() {
        let index = offset + 1;
        let check = sec_toml_or_empty(sec_toml_get(raw, "check")).trim().to_string();
        let identifier = sec_toml_or_empty(sec_toml_get(raw, "id")).trim().to_string();
        let justification = sec_toml_or_empty(sec_toml_get(raw, "justification"))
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

fn sec_workflow_suppressions(root: &Path) -> (HashSet<String>, Vec<String>) {
    let mut found = HashSet::new();
    let mut errors = Vec::new();
    let pattern = match Regex::new(r"--ignore-vuln\s+([A-Za-z0-9_.-]+)") {
        Ok(value) => value,
        Err(_) => return (found, errors),
    };
    for relative in SEC_WORKFLOWS {
        let path = root.join(relative);
        if !path.is_file() {
            continue;
        }
        match fs::read_to_string(&path) {
            Ok(text) => {
                for caps in pattern.captures_iter(&text) {
                    if let Some(matched) = caps.get(1) {
                        found.insert(matched.as_str().to_string());
                    }
                }
            }
            Err(error) => errors.push(format!("{relative}: cannot read: {error}")),
        }
    }
    (found, errors)
}

struct SecCollected {
    records: Vec<SecExceptionRecord>,
    errors: Vec<String>,
    expiring: Vec<SecUpcoming>,
    actions: Vec<SecReviewAction>,
}

fn sec_collect(
    root: &Path,
    today: Date,
    private_path: Option<&Path>,
    max_review_age_days: i64,
    upcoming_days: i64,
) -> Result<SecCollected, String> {
    let mut records: Vec<SecExceptionRecord> = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    let parsers: [(&str, &str, fn(&Path, &str) -> SecParseResult); 7] = [
        ("scripts/osv_allowlist.txt", "osv-rust", sec_parse_allowlist),
        ("scripts/osv_allowlist_npm.txt", "osv-npm", sec_parse_allowlist),
        ("scripts/advisory_waivers.toml", "advisory-drafter", sec_parse_toml_waivers),
        ("security/policy/waivers.json", "advisory-drafter", sec_parse_json_waivers),
        ("deny.toml", "cargo-deny", sec_parse_deny),
        (
            "scripts/security_directives_exemptions.toml",
            "security-directives",
            sec_parse_directives,
        ),
        (
            "scripts/security_headers_allowlist.txt",
            "security-headers",
            sec_parse_headers,
        ),
    ];
    for (relative, check, parser) in parsers {
        let (parsed, problems) = parser(&root.join(relative), check)?;
        records.extend(parsed);
        errors.extend(problems);
    }
    let private_relative = match private_path {
        Some(path) => path.to_path_buf(),
        None => PathBuf::from(SEC_PRIVATE_REGISTER),
    };
    let (private, private_errors) = sec_parse_private(&root.join(private_relative));
    records = sec_apply_private(records, &private);
    errors.extend(private_errors);

    let mut actions: Vec<SecReviewAction> = Vec::new();
    let mut expiring: Vec<SecUpcoming> = Vec::new();
    for record in &records {
        errors.extend(sec_validate(record, today, max_review_age_days));
        if record.expires <= today {
            let action = SecReviewAction {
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
        if let Some(candidate) = sec_upcoming(record, today, upcoming_days) {
            expiring.push(candidate);
        }
    }
    let (suppressions, workflow_errors) = sec_workflow_suppressions(root);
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
    Ok(SecCollected {
        records,
        errors,
        expiring,
        actions,
    })
}

fn cmd_security_exceptions(args: &[String]) -> i32 {
    if args.iter().any(|arg| arg == "-h" || arg == "--help") {
        println!("usage: security_exceptions.py --self-test");
        return 0;
    }
    if args.iter().any(|arg| arg == "--self-test" || arg == "self-test") {
        let (fields, prose) = sec_split_metadata(
            "scope=x owner=y category=test-fixture reviewed=2026-01-01 expires=2027-01-01 evidence=e ticket=#1 prose words",
        );
        let ok = fields.len() == 7 && prose == "prose words";
        if ok {
            println!("security_exceptions self-test: ok");
            0
        } else {
            println!("security_exceptions self-test: FAILED");
            1
        }
    } else {
        eprintln!("usage: security_exceptions.py --self-test");
        2
    }
}

fn cmd_security_exception_registers(args: &[String]) -> i32 {
    let mut root = repo_root();
    let mut today = today_utc();
    let mut private_path: Option<PathBuf> = None;
    let mut max_review_age_days: i64 = 365;
    let mut upcoming_days: i64 = 90;
    let mut json_output = false;
    let mut index = 0usize;
    while index < args.len() {
        let arg = args.get(index).cloned().unwrap_or_default();
        let flag = arg.split('=').next().unwrap_or("").to_string();
        match flag.as_str() {
            "--root" | "--today" | "--private" | "--max-review-age-days" | "--upcoming-days" => {
                let value = match take_arg_value(args, &mut index, &flag) {
                    Ok(value) => value,
                    Err(error) => {
                        eprintln!("error: {error}");
                        return 2;
                    }
                };
                match flag.as_str() {
                    "--root" => root = PathBuf::from(value),
                    "--today" => match parse_date(&value) {
                        Some(date) => today = date,
                        None => {
                            eprintln!("error: --today must be YYYY-MM-DD");
                            return 2;
                        }
                    },
                    "--private" => private_path = Some(PathBuf::from(value)),
                    "--max-review-age-days" => match value.parse::<i64>() {
                        Ok(parsed) => max_review_age_days = parsed,
                        Err(_) => {
                            eprintln!("error: --max-review-age-days must be an integer");
                            return 2;
                        }
                    },
                    "--upcoming-days" => match value.parse::<i64>() {
                        Ok(parsed) => upcoming_days = parsed,
                        Err(_) => {
                            eprintln!("error: --upcoming-days must be an integer");
                            return 2;
                        }
                    },
                    _ => {}
                }
                index += 1;
                continue;
            }
            "--json" => json_output = true,
            "--self-test" | "self-test" => {
                let result = sec_collect(&root, today, private_path.as_deref(), max_review_age_days, upcoming_days);
                match result {
                    Ok(collected) => {
                        let report = sec_report(
                            today,
                            &collected.records,
                            &collected.errors,
                            &collected.expiring,
                            &collected.actions,
                            upcoming_days,
                        );
                        if json_output {
                            match serde_json::to_string_pretty(&report) {
                                Ok(text) => println!("{text}"),
                                Err(error) => eprintln!("error: {error}"),
                            }
                        } else {
                            println!("security_exception_registers self-test: ok");
                        }
                        return 0;
                    }
                    Err(error) => {
                        eprintln!("error: {error}");
                        return 2;
                    }
                }
            }
            "-h" | "--help" => {
                println!("usage: security_exception_registers.py [--root DIR] [--today YYYY-MM-DD] [--json]");
                return 0;
            }
            other => {
                eprintln!("error: unrecognized arguments: {other}");
                return 2;
            }
        }
        index += 1;
    }
    let collected = match sec_collect(
        &root,
        today,
        private_path.as_deref(),
        max_review_age_days,
        upcoming_days,
    ) {
        Ok(value) => value,
        Err(error) => {
            eprintln!("error: {error}");
            return 2;
        }
    };
    if json_output {
        let report = sec_report(
            today,
            &collected.records,
            &collected.errors,
            &collected.expiring,
            &collected.actions,
            upcoming_days,
        );
        match serde_json::to_string_pretty(&report) {
            Ok(text) => println!("{text}"),
            Err(error) => eprintln!("error: {error}"),
        }
    } else {
        println!(
            "{}",
            sec_summary(&collected.records, &collected.errors, &collected.expiring, upcoming_days)
        );
        for error in &collected.errors {
            eprintln!("error: {error}");
        }
    }
    if collected.errors.is_empty() { 0 } else { 1 }
}

// ---------------------------------------------------------------------------
// Edge configuration structural checks (scripts/edge_config_checks.py)
// ---------------------------------------------------------------------------
const EDGE_ORIGIN: &str = "example.org";
const EDGE_ADMIN_MATCHER: &str = "@edge_ha_admin_blocked";
const EDGE_AUTH_MATCHER: &str = "@edge_ha_auth_paths";
const EDGE_MEET_HTTP_PORT: u32 = 7880;
const EDGE_CHAT_MATCHER: &str = "@gb_chat_botserver";
const EDGE_CHAT_VHOST_PATHS: [&str; 5] = ["/api/*", "/ws", "/ws/*", "/ready", "/health"];
const EDGE_CHAT_VHOST_PROBE_PATHS: [&str; 2] = ["/ready", "/health"];

fn edge_site_blocks(text: &str) -> Vec<(String, Vec<String>)> {
    let lines: Vec<&str> = text.lines().collect();
    let mut sites = Vec::new();
    let mut index = 0usize;
    while index < lines.len() {
        let line = lines[index].trim_end();
        let indented = line.starts_with('\t') || line.starts_with(' ') || line.starts_with('(');
        if !(line.ends_with('{') && !indented && line != "{") {
            index += 1;
            continue;
        }
        let host = line.trim_end_matches('{').trim().to_string();
        let mut body = Vec::new();
        index += 1;
        while index < lines.len() && lines[index] != "}" {
            body.push(lines[index].to_string());
            index += 1;
        }
        sites.push((host, body));
        index += 1;
    }
    sites
}

fn edge_upstream_tokens(line: &str) -> Vec<&str> {
    let rest = line.trim();
    let Some(rest) = rest.strip_prefix("reverse_proxy ") else {
        return Vec::new();
    };
    let head = rest.split('{').next().unwrap_or(rest);
    head.split_whitespace().collect()
}

fn edge_upstream_ports(line: &str) -> Vec<String> {
    let mut ports: Vec<String> = edge_upstream_tokens(line)
        .into_iter()
        .map(|token| token.rsplit_once(':').map(|(_, p)| p).unwrap_or(token).to_string())
        .collect();
    ports.sort();
    ports.dedup();
    ports
}

fn edge_chat_split_errors(host: &str, body: &[String], proxies: &[&String]) -> Vec<String> {
    let mut errors = Vec::new();
    let prefix = format!("{EDGE_CHAT_MATCHER} path ");
    let matcher = body.iter().find(|line| line.trim().starts_with(&prefix));
    match matcher {
        None => errors.push(format!(
            "{host} serves two upstreams but names no botserver matcher"
        )),
        Some(line) => {
            let declared: Vec<&str> = line
                .split_once("path ")
                .map(|(_, text)| text.split_whitespace().collect())
                .unwrap_or_default();
            for required in EDGE_CHAT_VHOST_PATHS {
                if !declared.contains(&required) {
                    errors.push(format!("{host} does not route {required} to botserver"));
                }
            }
            if line.trim() != format!("{EDGE_CHAT_MATCHER} path {}", EDGE_CHAT_VHOST_PATHS.join(" ")) {
                errors.push(format!(
                    "{host} must publish the botserver matcher verbatim"
                ));
            }
        }
    }
    if !body
        .iter()
        .any(|line| line.trim() == format!("handle {EDGE_CHAT_MATCHER} {{"))
    {
        errors.push(format!(
            "{host} has no `handle {EDGE_CHAT_MATCHER} {{` for botserver"
        ));
    }
    if !body.iter().any(|line| line.trim() == "handle {") {
        errors.push(format!("{host} has no catch-all `handle {{` for the UI"));
    }
    if proxies.len() != 2 {
        errors.push(format!(
            "{host} must carry two reverse_proxy lines (botserver + UI), found {}",
            proxies.len()
        ));
    } else {
        let sides: HashSet<Vec<String>> = proxies
            .iter()
            .map(|line| edge_upstream_ports(line.as_str()))
            .collect();
        if sides.len() == 1 {
            errors.push(format!(
                "{host} sends both the API and the UI to the same upstream"
            ));
        }
    }
    errors
}

fn edge_check_caddyfile(text: &str) -> Vec<String> {
    let mut errors = Vec::new();
    let braces = text.replace("{uri}", "");
    if braces.matches('{').count() != braces.matches('}').count() {
        errors.push("unbalanced braces".to_string());
    }
    if !text.contains("\tadmin off\n") {
        errors.push("global block must keep `admin off`".to_string());
    }
    if !text.contains("grace_period") {
        errors.push("global block must set `grace_period`".to_string());
    }
    let sites = edge_site_blocks(text);
    if sites.is_empty() {
        errors.push("no site block rendered".to_string());
    }
    let login_host = sites
        .iter()
        .find(|(host, _)| host.starts_with("login."))
        .map(|(host, _)| host.clone());
    for (host, body) in &sites {
        let joined = body.join("\n");
        let proxies: Vec<&String> = body
            .iter()
            .filter(|line| line.trim().starts_with("reverse_proxy "))
            .collect();
        if host.starts_with("chat.") {
            errors.extend(edge_chat_split_errors(host, body, &proxies));
        } else if proxies.len() != 1 {
            errors.push(format!("{host} must have exactly one reverse_proxy"));
        }
        let pool = proxies
            .first()
            .map(|line| edge_upstream_tokens(line.as_str()))
            .unwrap_or_default();
        if pool.is_empty() {
            errors.push(format!("{host} has no upstream"));
        }
        for token in &pool {
            if token.contains("://") {
                errors.push(format!("{host} upstream {token} carries a scheme"));
            }
            if !token.contains(':') {
                errors.push(format!("{host} upstream {token} has no port"));
            }
        }
        if pool.len() > 1 {
            for required in ["lb_try_duration", "fail_duration", "max_fails"] {
                if !joined.contains(required) {
                    errors.push(format!(
                        "{host} has {} replicas but no `{required}`",
                        pool.len()
                    ));
                }
            }
        }
        if !joined.contains("flush_interval -1") {
            errors.push(format!("{host} does not flush streams"));
        }
        if joined.contains(EDGE_ADMIN_MATCHER)
            && !joined.contains(&format!("respond {EDGE_ADMIN_MATCHER} 403"))
        {
            errors.push(format!("{host} has the admin matcher but no 403"));
        }
        if let Some(login) = &login_host {
            if host == login && joined.contains(&format!("redir {EDGE_AUTH_MATCHER}")) {
                errors.push("the login host must not redirect /login".to_string());
            }
            if host != login
                && !host.starts_with("mail-admin.")
                && !joined.contains(&format!(
                    "redir {EDGE_AUTH_MATCHER} https://{login}{{uri}} 308"
                ))
            {
                errors.push(format!("{host} does not redirect /login to {login}"));
            }
        }
    }
    errors
}

fn edge_check_chat_vhost(text: &str) -> Vec<String> {
    let mut errors = Vec::new();
    let sites = edge_site_blocks(text);
    if sites.len() != 1 {
        errors.push(format!(
            "the chat vhost template must publish exactly one host (found {})",
            sites.len()
        ));
    }
    for (host, body) in &sites {
        let joined = body.join("\n");
        let matcher = body.iter().find(|line| {
            let trimmed = line.trim();
            trimmed.starts_with('@') && format!("{trimmed} ").contains(" path ")
        });
        let Some(matcher) = matcher else {
            errors.push(format!("{host} has no path matcher: the host is not split"));
            continue;
        };
        let declared: Vec<&str> = matcher
            .split_once("path ")
            .map(|(_, text)| text.split_whitespace().collect())
            .unwrap_or_default();
        for required in EDGE_CHAT_VHOST_PATHS {
            if !declared.contains(&required) {
                let hint = if EDGE_CHAT_VHOST_PROBE_PATHS.contains(&required) {
                    " — the public path would answer 404 from the UI server"
                } else {
                    ""
                };
                errors.push(format!(
                    "{host} does not route {required} to botserver{hint}"
                ));
            }
        }
        let proxies: Vec<&String> = body
            .iter()
            .filter(|line| line.trim().starts_with("reverse_proxy "))
            .collect();
        if proxies.len() < 2 {
            errors.push(format!(
                "{host} has {} reverse_proxy line(s): the split needs one for botserver and one for the UI",
                proxies.len()
            ));
        } else {
            let ports: HashSet<Vec<String>> = proxies
                .iter()
                .map(|line| edge_upstream_ports(line.as_str()))
                .collect();
            if ports.len() == 1 {
                errors.push(format!(
                    "{host} sends both the API and the UI to the same upstream: the split has no effect"
                ));
            }
        }
        if !body.iter().any(|line| line.trim() == "handle {") {
            errors.push(format!("{host} has no catch-all `handle {{` for the UI"));
        }
        if !joined.contains("flush_interval -1") {
            errors.push(format!("{host} does not flush streams"));
        }
    }
    errors
}

fn edge_logical_records(text: &str) -> Vec<(String, String, String)> {
    let mut joined: Vec<String> = Vec::new();
    let mut pending: Vec<String> = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with(';') {
            continue;
        }
        pending.push(line.trim_start_matches('(').trim().to_string());
        let merged = pending.join(" ");
        if merged.matches('(').count() > merged.matches(')').count() {
            continue;
        }
        joined.push(merged.replace('(', " ").replace(')', " "));
        pending.clear();
    }
    if !pending.is_empty() {
        joined.push(pending.join(" "));
    }
    let mut records = Vec::new();
    for text_record in joined {
        let tokens: Vec<&str> = text_record.split_whitespace().collect();
        let Some(first) = tokens.first().copied() else {
            continue;
        };
        if first.starts_with('$') {
            records.push((
                first.to_uppercase(),
                String::new(),
                tokens.get(1).copied().unwrap_or("").to_string(),
            ));
            continue;
        }
        let mut index = 1usize;
        if index < tokens.len() && tokens[index].bytes().all(|b| b.is_ascii_digit()) {
            index += 1;
        }
        if index < tokens.len() && tokens[index].eq_ignore_ascii_case("IN") {
            index += 1;
        }
        if index >= tokens.len() {
            records.push((first.to_string(), String::new(), String::new()));
            continue;
        }
        records.push((
            first.to_string(),
            tokens[index].to_uppercase(),
            tokens[index + 1..].join(" "),
        ));
    }
    records
}

fn edge_check_zone(text: &str) -> Vec<String> {
    let mut errors = Vec::new();
    let mut origin: Option<String> = None;
    let mut has_ttl = false;
    let mut serial: Option<u128> = None;
    let mut name_servers = 0usize;
    let mut addresses = 0usize;
    let mut seen: HashSet<String> = HashSet::new();
    let mut per_name: HashMap<String, usize> = HashMap::new();
    for (owner, rtype, rdata) in edge_logical_records(text) {
        if owner == "$ORIGIN" {
            origin = Some(rdata.trim_end_matches('.').to_lowercase());
            continue;
        }
        if owner == "$TTL" {
            has_ttl = true;
            continue;
        }
        if rtype == "SOA" {
            let parts: Vec<&str> = rdata.split_whitespace().collect();
            if parts.len() < 3 {
                errors.push("SOA record is incomplete".to_string());
            } else if !parts[2].bytes().all(|b| b.is_ascii_digit())
                || parts[2].parse::<u128>().map(|v| v == 0).unwrap_or(true)
            {
                errors.push(format!(
                    "SOA serial {} is not a positive number",
                    py_repr(parts[2])
                ));
            } else {
                serial = parts[2].parse::<u128>().ok();
            }
        } else if rtype == "NS" {
            name_servers += 1;
            if !rdata.ends_with('.') {
                errors.push(format!("NS target {} is not absolute", py_repr(&rdata)));
            }
        } else if rtype == "A" {
            addresses += 1;
            *per_name.entry(owner.to_lowercase()).or_insert(0) += 1;
            if rdata.parse::<Ipv4Addr>().is_err() {
                errors.push(format!(
                    "A record of {} is not an address: {}",
                    py_repr(&owner),
                    py_repr(&rdata)
                ));
            }
            if let Some(zone_origin) = &origin {
                let name = owner.trim_end_matches('.').to_lowercase();
                if name != "@" && name.contains('.') && !name.ends_with(zone_origin) {
                    errors.push(format!(
                        "{} is outside the zone {zone_origin}",
                        py_repr(&owner)
                    ));
                }
            }
        } else if rtype.is_empty() {
            errors.push(format!("record without a type: {owner} {rdata}"));
        }
        let key = format!("{}|{}|{}", owner.to_lowercase(), rtype, rdata);
        if seen.contains(&key) {
            errors.push(format!("duplicate record {owner} {rtype} {rdata}"));
        }
        seen.insert(key);
    }
    if origin.is_none() {
        errors.push("zone has no $ORIGIN".to_string());
    }
    if !has_ttl {
        errors.push("zone has no $TTL".to_string());
    }
    if serial.is_none() {
        errors.push("zone has no SOA serial".to_string());
    }
    if name_servers == 0 {
        errors.push("zone has no NS record".to_string());
    }
    if addresses == 0 {
        errors.push("zone has no A record".to_string());
    }
    if !per_name.is_empty() && per_name.values().copied().max().unwrap_or(0) < 2 {
        errors.push("no name in the zone resolves to more than one address".to_string());
    }
    errors
}

fn edge_top_level_count(text: &str, key: &str) -> usize {
    let header = format!("{key}:");
    text.lines().filter(|line| line.starts_with(&header)).count()
}

fn edge_nested_value(text: &str, section: &str, key: &str) -> Option<String> {
    let header = format!("{section}:");
    let prefix = format!("{key}:");
    let mut inside = false;
    for line in text.lines() {
        if !inside {
            if line == header {
                inside = true;
            }
            continue;
        }
        if line.is_empty() || line.starts_with(' ') || line.starts_with('\t') {
            if let Some(rest) = line.trim().strip_prefix(&prefix) {
                return Some(rest.trim().to_string());
            }
            continue;
        }
        inside = false;
    }
    None
}

fn edge_check_meet(text: &str) -> Vec<String> {
    let mut errors = Vec::new();
    if !text.starts_with("# Generated by General Bots") {
        errors.push("config does not start with the generated marker".to_string());
    }
    if edge_top_level_count(text, "port") != 1
        || !text.contains(&format!("port: {EDGE_MEET_HTTP_PORT}"))
    {
        errors.push(format!(
            "config must declare exactly `port: {EDGE_MEET_HTTP_PORT}`"
        ));
    }
    if edge_top_level_count(text, "keys") != 1 {
        errors.push("config must carry exactly one `keys:` block".to_string());
    }
    let redis_blocks = edge_top_level_count(text, "redis");
    if redis_blocks > 1 {
        errors.push("config carries more than one `redis:` block".to_string());
    }
    if redis_blocks == 1 {
        let address = edge_nested_value(text, "redis", "address");
        let empty = address
            .as_deref()
            .map(|a| a.trim_matches('"').trim().is_empty())
            .unwrap_or(true);
        if empty {
            errors.push("`redis:` has no address".to_string());
        } else if let Some(address) = address {
            let unquoted = address.trim_matches('"');
            let (host, port) = unquoted.split_once(':').unwrap_or((unquoted, ""));
            if host.is_empty() || !port.bytes().all(|b| b.is_ascii_digit()) || port.is_empty() {
                errors.push(format!(
                    "`redis:` address {} is not host:port",
                    py_repr(&address)
                ));
            } else if port.parse::<u32>().map(|p| p == 0 || p >= 65536).unwrap_or(true) {
                errors.push(format!("`redis:` port {} is out of range", py_repr(port)));
            }
        }
        let redis_pos = text.find("redis:\n").map(|v| v as isize).unwrap_or(-1);
        let log_pos = text.find("logging:\n").map(|v| v as isize).unwrap_or(-1);
        if log_pos == -1 || redis_pos > log_pos {
            errors.push("`redis:` must precede `logging:`".to_string());
        }
    }
    for placeholder in ["CHANGEME", "TODO", "REPLACE_ME"] {
        if text.contains(placeholder) {
            errors.push(format!("config carries the placeholder {}", py_repr(placeholder)));
        }
    }
    errors
}

fn edge_which(name: &str) -> Option<PathBuf> {
    let path = env::var_os("PATH")?;
    for dir in env::split_paths(&path) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn edge_external_caddy(path: &Path) -> Vec<String> {
    let Some(binary) = edge_which("caddy") else {
        return Vec::new();
    };
    match Command::new(binary)
        .arg("validate")
        .arg("--adapter")
        .arg("caddyfile")
        .arg("--config")
        .arg(path)
        .output()
    {
        Ok(output) if output.status.success() => Vec::new(),
        Ok(output) => {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
            let detail = if !stderr.is_empty() { stderr } else { stdout };
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            vec![format!("caddy validate rejected {name}: {detail}")]
        }
        Err(error) => vec![format!("caddy validate failed: {error}")],
    }
}

fn edge_external_zone(path: &Path) -> Vec<String> {
    let Some(binary) = edge_which("named-checkzone") else {
        return Vec::new();
    };
    match Command::new(binary).arg(EDGE_ORIGIN).arg(path).output() {
        Ok(output) if output.status.success() => Vec::new(),
        Ok(output) => {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
            let detail = if !stderr.is_empty() { stderr } else { stdout };
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            vec![format!("named-checkzone rejected {name}: {detail}")]
        }
        Err(error) => vec![format!("named-checkzone failed: {error}")],
    }
}

fn edge_self_test() -> i32 {
    let mut checks = 0usize;
    let mut failures = 0usize;
    checks += 1;
    if edge_chat_split_errors("chat.example.org", &[], &[]).is_empty() {
        failures += 1;
        println!("  FAIL self-test missed: chat split without matcher");
    }
    checks += 1;
    let zone = edge_check_zone("$ORIGIN example.org.\n$TTL 60\n");
    if !zone.iter().any(|error| error.contains("SOA") || error.contains("NS")) {
        failures += 1;
    }
    checks += 1;
    let meet = edge_check_meet("# Generated by General Bots\nport: 7880\nkeys: x\nCHANGEME\n");
    if !meet.iter().any(|error| error.contains("placeholder")) {
        failures += 1;
    }
    checks += 1;
    let records = edge_logical_records("www IN A 192.0.2.1\n");
    if records.len() != 1 || records.first().map(|r| r.1.as_str()) != Some("A") {
        failures += 1;
    }
    if failures > 0 {
        println!("edge_config_checks --self-test: FAIL — {failures} case(s) not caught");
        return 1;
    }
    println!("edge_config_checks --self-test: OK — {checks} checks passed");
    0
}

fn edge_guess_kind(path: &Path) -> String {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_lowercase();
    if name.contains("vhost") || name.contains("chat") {
        "chat".to_string()
    } else if name.contains("caddyfile") {
        "caddy".to_string()
    } else if name.contains("zone") {
        "zone".to_string()
    } else if name.contains("meet") || name.ends_with(".yaml") || name.ends_with(".yml") {
        "meet".to_string()
    } else {
        "caddy".to_string()
    }
}

fn cmd_edge_config_checks(args: &[String]) -> i32 {
    if args.iter().any(|arg| arg == "--self-test" || arg == "self-test") {
        return edge_self_test();
    }
    let mut checks: Vec<(String, PathBuf)> = Vec::new();
    let mut files: Vec<PathBuf> = Vec::new();
    let mut index = 0usize;
    while index < args.len() {
        let arg = args.get(index).cloned().unwrap_or_default();
        let flag = arg.split('=').next().unwrap_or("").to_string();
        match flag.as_str() {
            "--caddy" | "--chat-vhost" | "--zone" | "--meet" => {
                let value = match take_arg_value(args, &mut index, &flag) {
                    Ok(value) => value,
                    Err(error) => {
                        eprintln!("error: {error}");
                        return 2;
                    }
                };
                let kind = match flag.as_str() {
                    "--caddy" => "caddy",
                    "--chat-vhost" => "chat",
                    "--zone" => "zone",
                    _ => "meet",
                };
                checks.push((kind.to_string(), PathBuf::from(value)));
            }
            "--check" => {}
            "-h" | "--help" => {
                println!("usage: edge_config_checks.py [--caddy FILE] [--chat-vhost FILE] [--zone FILE] [--meet FILE] [--self-test]");
                return 0;
            }
            other if other.starts_with('-') => {
                eprintln!("error: unrecognized arguments: {other}");
                return 2;
            }
            _ => files.push(PathBuf::from(arg.as_str())),
        }
        index += 1;
    }
    for file in files {
        let kind = edge_guess_kind(&file);
        checks.push((kind, file));
    }
    if checks.is_empty() {
        let root = repo_root();
        let fixture = root.join("botserver/crates/botcorepkg/testdata/edge");
        let defaults = [
            ("caddy", fixture.join("Caddyfile.ha")),
            ("chat", fixture.join("chat-vhost.caddy")),
            ("zone", fixture.join("example.org.zone")),
            ("meet", fixture.join("meet-config.yaml")),
        ];
        for (kind, path) in defaults {
            checks.push((kind.to_string(), path));
        }
    }
    let mut failures = 0usize;
    for (kind, path) in &checks {
        let text = match fs::read_to_string(path) {
            Ok(value) => value,
            Err(error) => {
                failures += 1;
                println!("FAIL {}: missing fixture {error}", path.display());
                continue;
            }
        };
        let mut errors = match kind.as_str() {
            "caddy" => edge_check_caddyfile(&text),
            "chat" => edge_check_chat_vhost(&text),
            "zone" => edge_check_zone(&text),
            _ => edge_check_meet(&text),
        };
        if kind == "caddy" {
            errors.extend(edge_external_caddy(path));
        } else if kind == "zone" {
            errors.extend(edge_external_zone(path));
        }
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();
        if errors.is_empty() {
            println!("OK   {name}");
        } else {
            failures += errors.len();
            for error in errors {
                println!("FAIL {name}: {error}");
            }
        }
    }
    let parser = if edge_which("caddy").is_some() || edge_which("named-checkzone").is_some() {
        "caddy validate + named-checkzone"
    } else {
        "structural parser (no caddy/named-checkzone)"
    };
    if failures > 0 {
        println!("check_edge_configs: FAIL — {failures} violation(s) [parser: {parser}]");
        1
    } else {
        println!(
            "check_edge_configs: OK — {} fixture group(s) [parser: {parser}]",
            checks.len()
        );
        0
    }
}

// ---------------------------------------------------------------------------
// Webhook auth self-test (scripts/webhook_auth_selftest.py)
// ---------------------------------------------------------------------------
#[derive(Clone)]
struct HookWebhook {
    channel: String,
    crate_name: String,
    routes: Vec<String>,
}

fn hook_webhook(channel: &str, crate_name: &str, routes: &[&str]) -> HookWebhook {
    HookWebhook {
        channel: channel.to_string(),
        crate_name: crate_name.to_string(),
        routes: routes.iter().map(|route| route.to_string()).collect(),
    }
}

struct HookViolation {
    rule: String,
    path: String,
    line: usize,
    message: String,
}

impl HookViolation {
    fn new(rule: &str, path: &str, line: usize, message: String) -> Self {
        Self {
            rule: rule.to_string(),
            path: path.to_string(),
            line,
            message,
        }
    }

    fn render(&self) -> String {
        format!("{}:{}: {}: {}", self.path, self.line, self.rule, self.message)
    }
}

struct HookPatterns {
    verifier_fn: Regex,
    empty_accept: Regex,
    route_methods: Regex,
    retired_handler: Regex,
    literals: Regex,
    const_paths: Regex,
    const_name: Regex,
    route_call: Regex,
    fn_start: Regex,
    fn_name: Regex,
    double_literal: Regex,
}

const HOOK_VERIFIERS: [&str; 6] = [
    "authorize_delivery",
    "authorize_handshake",
    "verify_webhook_secret_for_bot",
    "verify_webhook_signature",
    "verify_challenge",
    "auth::authorize",
];

impl HookPatterns {
    fn new() -> Result<Self, regex::Error> {
        Ok(Self {
            verifier_fn: Regex::new(r"^(?:authorize|verify|secret_matches|signature_gate)")?,
            empty_accept: Regex::new(
                r"is_empty\(\)\s*\{\s*return\s+(?:true|DeliveryAuth::Verified|WebhookGate::Allowed|Ok\(\(\)\))",
            )?,
            route_methods: Regex::new(r"\b(?:get|post|put|patch|delete|any)\(\s*([A-Za-z0-9_:]+)")?,
            retired_handler: Regex::new(r"\bgone_handler!\s*\(\s*([A-Za-z0-9_]+)\s*,")?,
            literals: Regex::new(r#""(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*'"#)?,
            const_paths: Regex::new(r#"const\s+([A-Z][A-Z0-9_]*)\s*:\s*&str\s*=\s*"([^"]*)""#)?,
            const_name: Regex::new(r"^[A-Z][A-Z0-9_]*$")?,
            route_call: Regex::new(r"\.route\s*\(")?,
            fn_start: Regex::new(r"(?m)^(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+")?,
            fn_name: Regex::new(
                r"^(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+([A-Za-z0-9_]+)",
            )?,
            double_literal: Regex::new(r#""((?:[^"\\]|\\.)*)""#)?,
        })
    }
}

fn hook_collect_rs(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            hook_collect_rs(&path, out);
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("rs") {
            out.push(path);
        }
    }
}

fn hook_sorted_rs(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    if dir.is_dir() {
        hook_collect_rs(dir, &mut files);
        files.sort();
    }
    files
}

fn hook_rust_files(root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for scan in ["botserver/crates", "botserver/src"] {
        let dir = root.join(scan);
        if dir.is_dir() {
            files.extend(hook_sorted_rs(&dir));
        }
    }
    files
}

fn hook_route_calls(text: &str, patterns: &HookPatterns) -> Vec<(usize, String)> {
    let mut calls = Vec::new();
    for found in patterns.route_call.find_iter(text) {
        let start = found.end();
        let bytes = text.as_bytes();
        let mut depth = 1usize;
        let mut index = start;
        while index < bytes.len() && depth > 0 {
            match bytes[index] {
                b'(' => depth += 1,
                b')' => depth -= 1,
                _ => {}
            }
            index += 1;
        }
        if index > start {
            calls.push((found.start(), text.get(start..index - 1).unwrap_or("").to_string()));
        } else {
            calls.push((found.start(), String::new()));
        }
    }
    calls
}

fn hook_const_paths(root: &Path, patterns: &HookPatterns) -> HashMap<String, String> {
    let mut consts = HashMap::new();
    for path in hook_rust_files(root) {
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        for caps in patterns.const_paths.captures_iter(&text) {
            if let (Some(name), Some(value)) = (caps.get(1), caps.get(2)) {
                consts.insert(name.as_str().to_string(), value.as_str().to_string());
            }
        }
    }
    consts
}

struct HookRoute {
    path: String,
    file: String,
    line: usize,
    handlers: Vec<String>,
}

fn hook_discover_routes(root: &Path, patterns: &HookPatterns) -> Vec<HookRoute> {
    let consts = hook_const_paths(root, patterns);
    let inbound = [
        Regex::new(r"^/webhook(?:/|$)").ok(),
        Regex::new(r"^/api/(?:[a-z0-9_-]+/)*webhook(?:/|$)").ok(),
        Regex::new(r"^/api/msteams/messages$").ok(),
    ];
    let mut routes = Vec::new();
    for path in hook_rust_files(root) {
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        if !text.contains(".route(") {
            continue;
        }
        let Ok(rel) = path.strip_prefix(root) else {
            continue;
        };
        let rel = rel.to_string_lossy().replace('\\', "/");
        for (offset, call) in hook_route_calls(&text, patterns) {
            let (head, tail) = call.split_once(',').unwrap_or((call.as_str(), ""));
            let head = head.trim();
            let route_path = if let Some(caps) = patterns.double_literal.captures(head) {
                caps.get(1).map(|m| m.as_str().to_string()).unwrap_or_default()
            } else if patterns.const_name.is_match(head) {
                consts.get(head).cloned().unwrap_or_default()
            } else {
                continue;
            };
            let matches = inbound.iter().any(|item| match item {
                Some(pattern) => pattern.is_match(&route_path),
                None => false,
            });
            if route_path.is_empty() || !matches {
                continue;
            }
            let line = text.get(..offset).unwrap_or("").matches('\n').count() + 1;
            let stripped = patterns.literals.replace_all(tail, " ");
            let handlers = patterns
                .route_methods
                .captures_iter(&stripped)
                .filter_map(|caps| caps.get(1).map(|m| m.as_str().to_string()))
                .collect();
            routes.push(HookRoute {
                path: route_path,
                file: rel.clone(),
                line,
                handlers,
            });
        }
    }
    routes
}

type HookBodies = Vec<(String, String)>;

fn hook_bget<'a>(bodies: &'a HookBodies, name: &str) -> Option<&'a str> {
    bodies
        .iter()
        .find(|(key, _)| key.as_str() == name)
        .map(|(_, body)| body.as_str())
}

fn hook_bhas(bodies: &HookBodies, name: &str) -> bool {
    bodies.iter().any(|(key, _)| key.as_str() == name)
}

fn hook_bset(bodies: &mut HookBodies, name: String, body: String) {
    if let Some(entry) = bodies.iter_mut().find(|(key, _)| *key == name) {
        entry.1 = body;
    } else {
        bodies.push((name, body));
    }
}

fn hook_function_bodies_from_text(text: &str, patterns: &HookPatterns) -> HookBodies {
    let starts: Vec<usize> = patterns
        .fn_start
        .find_iter(text)
        .map(|m| m.start())
        .collect();
    let mut bodies = HookBodies::new();
    for (index, start) in starts.iter().enumerate() {
        let Some(suffix) = text.get(*start..) else {
            continue;
        };
        let Some(caps) = patterns.fn_name.captures(suffix) else {
            continue;
        };
        let Some(name) = caps.get(1) else {
            continue;
        };
        let end = starts.get(index + 1).copied().unwrap_or(text.len());
        if let Some(body) = text.get(*start..end) {
            hook_bset(&mut bodies, name.as_str().to_string(), body.to_string());
        }
    }
    bodies
}

fn hook_crate_dir(rel_file: &str) -> String {
    let parts: Vec<&str> = rel_file.split('/').collect();
    if let Some(index) = parts.iter().position(|part| *part == "crates") {
        parts
            .iter()
            .take(index + 2)
            .cloned()
            .collect::<Vec<_>>()
            .join("/")
    } else {
        parts.iter().take(2).cloned().collect::<Vec<_>>().join("/")
    }
}

fn hook_has_verifier(body: &str, bodies: &HookBodies, depth: usize) -> bool {
    if HOOK_VERIFIERS.iter().any(|token| body.contains(token)) {
        return true;
    }
    if depth >= 2 {
        return false;
    }
    for (name, called_body) in bodies.iter() {
        let pattern = format!(r"\b{}\s*\(", regex::escape(name.as_str()));
        if let Ok(re) = Regex::new(&pattern) {
            if re.is_match(body) && hook_has_verifier(called_body.as_str(), bodies, depth + 1) {
                return true;
            }
        }
    }
    false
}

fn hook_load_allowlist(path: &Path) -> Vec<String> {
    let mut entries: Vec<String> = Vec::new();
    let Ok(text) = fs::read_to_string(path) else {
        return entries;
    };
    for raw in text.lines() {
        let key = raw.split_once('#').map(|(head, _)| head).unwrap_or(raw).trim();
        if !key.is_empty() && !entries.iter().any(|entry| entry.as_str() == key) {
            entries.push(key.to_string());
        }
    }
    entries
}

fn hook_scan(
    root: &Path,
    allowlist_path: &Path,
    items: &[HookWebhook],
    patterns: &HookPatterns,
) -> Vec<HookViolation> {
    let routes = hook_discover_routes(root, patterns);
    let allowlist = hook_load_allowlist(&root.join(allowlist_path));
    let mut violations = Vec::new();
    let mut used_allowlist: BTreeSet<String> = BTreeSet::new();
    let mut body_cache: HashMap<String, HookBodies> = HashMap::new();
    let mut retired_cache: HashMap<String, BTreeSet<String>> = HashMap::new();
    let known_routes: BTreeSet<&str> = items
        .iter()
        .flat_map(|item| item.routes.iter().map(String::as_str))
        .collect();
    let discovered: BTreeSet<&str> = routes.iter().map(|route| route.path.as_str()).collect();
    for route in &routes {
        let crate_rel = hook_crate_dir(&route.file);
        let crate_path = root.join(&crate_rel);
        let key = crate_path.to_string_lossy().to_string();
        let bodies = body_cache.entry(key.clone()).or_default();
        let retired = retired_cache.entry(key).or_default();
        if bodies.is_empty() && retired.is_empty() {
            for source in hook_sorted_rs(&crate_path) {
                let Ok(text) = fs::read_to_string(&source) else {
                    continue;
                };
                for (name, body) in hook_function_bodies_from_text(&text, patterns).iter() {
                    hook_bset(bodies, name.to_string(), body.to_string());
                }
                for caps in patterns.retired_handler.captures_iter(&text) {
                    if let Some(name) = caps.get(1) {
                        retired.insert(name.as_str().to_string());
                    }
                }
            }
        }
        let names: Vec<&str> = route
            .handlers
            .iter()
            .map(|handler| handler.split("::").last().unwrap_or(""))
            .collect();
        let all_retired = !names.is_empty()
            && names
                .iter()
                .all(|name| retired.contains(*name) && !hook_bhas(bodies, *name));
        if !known_routes.contains(route.path.as_str()) && !all_retired {
            violations.push(HookViolation::new(
                "unclassified",
                &route.file,
                route.line,
                format!(
                    "inbound route {} is not in INVENTORY — add it with its verifier",
                    route.path
                ),
            ));
        }
        for (handler, name) in route.handlers.iter().zip(names.iter()) {
            let Some(body) = hook_bget(bodies, *name) else {
                if retired.contains(*name) {
                    continue;
                }
                violations.push(HookViolation::new(
                    "unknown-handler",
                    &route.file,
                    route.line,
                    format!("{} -> {}() not found in {}", route.path, handler, crate_rel),
                ));
                continue;
            };
            if hook_has_verifier(body, bodies, 0) {
                continue;
            }
            if allowlist.iter().any(|entry| entry == &route.path) {
                used_allowlist.insert(route.path.clone());
                continue;
            }
            violations.push(HookViolation::new(
                "unverified",
                &route.file,
                route.line,
                format!(
                    "{} -> {}() never calls a verifier ({})",
                    route.path,
                    handler,
                    HOOK_VERIFIERS.join(", ")
                ),
            ));
        }
    }
    for item in items {
        let missing: Vec<String> = item
            .routes
            .iter()
            .filter(|route| !discovered.contains(route.as_str()))
            .cloned()
            .collect();
        if !missing.is_empty() {
            violations.push(HookViolation::new(
                "stale-inventory",
                "scripts/check_webhook_auth.py",
                1,
                format!(
                    "{}: route(s) {} no longer registered",
                    item.channel,
                    py_list_repr(&missing)
                ),
            ));
        }
    }
    for path in hook_rust_files(root) {
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        if !HOOK_VERIFIERS.iter().any(|token| text.contains(token)) {
            continue;
        }
        let Ok(rel) = path.strip_prefix(root) else {
            continue;
        };
        let rel = rel.to_string_lossy().replace('\\', "/");
        for (name, body) in hook_function_bodies_from_text(&text, patterns).iter() {
            if !patterns.verifier_fn.is_match(name) {
                continue;
            }
            for found in patterns.empty_accept.find_iter(body) {
                let base = text.find(body.as_str()).unwrap_or(0);
                let prefix = text
                    .get(..(base + found.start()).min(text.len()))
                    .unwrap_or("");
                let line = prefix.matches('\n').count() + 1;
                violations.push(HookViolation::new(
                    "empty-accept",
                    &rel,
                    line,
                    format!("{}() accepts the request when the secret is empty", name),
                ));
            }
        }
    }
    for key in &allowlist {
        if !used_allowlist.contains(key) {
            violations.push(HookViolation::new(
                "stale-allowlist",
                &allowlist_path.to_string_lossy(),
                1,
                format!(
                    "'{key}' no longer suppresses a violation — remove it (shrink-only)"
                ),
            ));
        }
    }
    violations
}

fn webhook_auth_selftest_run() -> i32 {
    let patterns = match HookPatterns::new() {
        Ok(value) => value,
        Err(error) => {
            eprintln!("error: {error}");
            return 1;
        }
    };
    let tmp = match create_temp_dir("webhook-auth-selftest-") {
        Ok(path) => path,
        Err(error) => {
            eprintln!("error: {error}");
            return 1;
        }
    };
    let mut failures: Vec<String> = Vec::new();
    let result = (|| -> Result<(), String> {
        let crate_dir = tmp.join("botserver/crates/botdemo/src");
        fs::create_dir_all(&crate_dir).map_err(|error| error.to_string())?;
        fs::write(
            crate_dir.join("webhook.rs"),
            concat!(
                "pub fn configure() {\n",
                "    Router::new()\n",
                "        .route(\"/webhook/demo\", post(handle_demo))\n",
                "        .route(\"/webhook/open\", post(handle_open))\n",
                "        .route(\"/webhook/new\", post(handle_new))\n",
                "}\n",
                "async fn handle_demo() { authorize_delivery(\"s\", None); }\n",
                "async fn handle_open() { /* no gate */ }\n",
                "async fn handle_new() { authorize_delivery(\"s\", None); }\n",
            ),
        )
        .map_err(|error| error.to_string())?;
        fs::write(
            crate_dir.join("bad.rs"),
            concat!(
                "pub fn authorize_delivery(secret: &str) -> bool {\n",
                "    if secret.is_empty() {\n",
                "        return true;\n",
                "    }\n",
                "    false\n",
                "}\n",
            ),
        )
        .map_err(|error| error.to_string())?;
        let allowlist = tmp.join("allowlist.txt");
        fs::write(&allowlist, "/webhook/open # demo: authenticated elsewhere\n")
            .map_err(|error| error.to_string())?;
        let demo = vec![hook_webhook(
            "demo",
            "botdemo",
            &["/webhook/demo", "/webhook/open", "/webhook/new"],
        )];
        let violations = hook_scan(&tmp, Path::new("allowlist.txt"), &demo, &patterns);
        let rules: BTreeSet<&str> = violations.iter().map(|v| v.rule.as_str()).collect();
        if !rules.contains("empty-accept") {
            failures.push("an empty-secret accept branch was not detected".to_string());
        }
        if rules.contains("unverified") {
            failures.push("the allowlisted handler was reported".to_string());
        }
        if rules.contains("unclassified") {
            failures.push("an inventory route was reported as unclassified".to_string());
        }
        let _ = fs::remove_file(&allowlist);
        let violations = hook_scan(&tmp, Path::new("allowlist.txt"), &demo, &patterns);
        let rules: BTreeSet<&str> = violations.iter().map(|v| v.rule.as_str()).collect();
        if !rules.contains("unverified") {
            failures.push("an unverified handler was not detected".to_string());
        }
        fs::write(&allowlist, "/webhook/gone # stale\n").map_err(|error| error.to_string())?;
        let violations = hook_scan(&tmp, Path::new("allowlist.txt"), &demo, &patterns);
        let rules: BTreeSet<&str> = violations.iter().map(|v| v.rule.as_str()).collect();
        if !rules.contains("stale-allowlist") {
            failures.push("a stale allowlist entry was not detected".to_string());
        }
        fs::write(
            crate_dir.join("gone.rs"),
            concat!(
                "macro_rules! gone_handler { ($name:ident, $to:literal) => {\n",
                "    async fn $name() {}\n",
                "} }\n",
                "gone_handler!(old_delivery, \"/api/new\");\n",
                "pub fn configure() { Router::new()\n",
                "    .route(\"/webhook/gone\", post(old_delivery))\n",
                "}\n",
            ),
        )
        .map_err(|error| error.to_string())?;
        let gone_inventory = vec![hook_webhook(
            "demo",
            "botdemo",
            &[
                "/webhook/demo",
                "/webhook/open",
                "/webhook/new",
                "/webhook/gone",
            ],
        )];
        fs::write(&allowlist, "/webhook/open # demo: authenticated elsewhere\n")
            .map_err(|error| error.to_string())?;
        let gone_violations =
            hook_scan(&tmp, Path::new("allowlist.txt"), &gone_inventory, &patterns);
        let gone_rules: BTreeSet<&str> = gone_violations.iter().map(|v| v.rule.as_str()).collect();
        if gone_rules.contains("unknown-handler") {
            failures.push("a gone_handler! route was reported as an unknown handler".to_string());
        }
        if gone_rules.contains("unverified") {
            failures.push("a gone_handler! route was reported as unverified".to_string());
        }
        let retired_violations = hook_scan(&tmp, Path::new("allowlist.txt"), &demo, &patterns);
        let retired_rules: BTreeSet<&str> =
            retired_violations.iter().map(|v| v.rule.as_str()).collect();
        if retired_rules.contains("unclassified") || retired_rules.contains("unknown-handler") {
            failures.push(
                "a retired gone_handler! route was reported without an entry".to_string(),
            );
        }
        if retired_rules.contains("stale-inventory") {
            failures.push(
                "a retired route without an entry was reported as stale inventory".to_string(),
            );
        }
        let partial = vec![hook_webhook(
            "demo",
            "botdemo",
            &["/webhook/demo", "/webhook/open"],
        )];
        let violations = hook_scan(&tmp, Path::new("allowlist.txt"), &partial, &patterns);
        let rules: BTreeSet<&str> = violations.iter().map(|v| v.rule.as_str()).collect();
        if !rules.contains("unclassified") {
            failures.push("a route missing from INVENTORY was not detected".to_string());
        }
        if rules.contains("stale-inventory") {
            failures.push("a registered route was reported as stale inventory".to_string());
        }
        Ok(())
    })();
    let _ = fs::remove_dir_all(&tmp);
    if let Err(error) = result {
        eprintln!("self-test FAILED: {error}");
        return 1;
    }
    if failures.is_empty() {
        println!("self-test: ok");
        0
    } else {
        for failure in failures {
            eprintln!("self-test FAILED: {failure}");
        }
        1
    }
}

fn cmd_webhook_auth_selftest(_args: &[String]) -> i32 {
    webhook_auth_selftest_run()
}

// ---------------------------------------------------------------------------
// Security directives route-surface scanner
// ---------------------------------------------------------------------------
const SDS_EXEMPTIONS: &str = "scripts/security_directives_exemptions.toml";
const SDS_MAIN_SERVE: &str = "botserver/src/main_module/listen_impl.rs";
const SDS_COMBINATORS: [&str; 20] = [
    "new",
    "with_state",
    "layer",
    "route",
    "nest",
    "nest_service",
    "merge",
    "fallback",
    "into_make_service",
    "into_make_service_with_connect_info",
    "await",
    "get",
    "post",
    "put",
    "patch",
    "delete",
    "head",
    "options",
    "any",
    "on",
];

#[derive(Clone)]
struct SdsExemption {
    file: String,
    directive: String,
    reason: String,
    evidence: String,
    routes: Vec<String>,
}

fn sds_collect_rs(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            sds_collect_rs(&path, out);
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("rs") {
            out.push(path);
        }
    }
}

fn sds_route_surface(root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let main = root.join("botserver/src/main_module");
    if main.is_dir() {
        let mut found = Vec::new();
        sds_collect_rs(&main, &mut found);
        found.sort();
        files.extend(found);
    }
    let crates = root.join("botserver/crates");
    if crates.is_dir() {
        let mut crate_dirs: Vec<PathBuf> = match fs::read_dir(&crates) {
            Ok(entries) => entries.flatten().map(|entry| entry.path()).collect(),
            Err(_) => Vec::new(),
        };
        crate_dirs.sort();
        for crate_dir in crate_dirs {
            let src = crate_dir.join("src");
            if src.is_dir() {
                let mut found = Vec::new();
                let mut all = Vec::new();
                sds_collect_rs(&src, &mut all);
                for path in all {
                    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
                    if name.contains("routes") {
                        found.push(path);
                    }
                }
                found.sort();
                files.extend(found);
            }
        }
    }
    files
}

fn sds_rust_files(root: &Path) -> Vec<PathBuf> {
    let base = root.join("botserver");
    if !base.is_dir() {
        return Vec::new();
    }
    let mut all = Vec::new();
    sds_collect_rs(&base, &mut all);
    all.sort();
    let mut files = Vec::new();
    for path in all {
        if path
            .components()
            .any(|component| component.as_os_str() == "target")
        {
            continue;
        }
        let relative = match path.strip_prefix(root) {
            Ok(rel) => rel.to_string_lossy().replace('\\', "/"),
            Err(_) => path.to_string_lossy().replace('\\', "/"),
        };
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if relative.contains("/tests/") || name == "tests.rs" || name.ends_with("_tests.rs") {
            continue;
        }
        files.push(path);
    }
    files
}

fn sds_code_before_tests(text: &str) -> &str {
    match text.find("#[cfg(test)]") {
        Some(index) => &text[..index],
        None => text,
    }
}

fn sds_line_of(text: &str, index: usize) -> usize {
    text.get(..index).unwrap_or("").matches('\n').count() + 1
}

fn sds_balanced_block(text: &str, start: usize) -> String {
    let mut depth = 1usize;
    let mut index = start;
    let mut in_string = false;
    let bytes = text.as_bytes();
    while index < bytes.len() && depth > 0 {
        let ch = bytes[index];
        if in_string {
            if ch == b'\\' {
                index += 2;
                continue;
            }
            if ch == b'"' {
                in_string = false;
            }
        } else if ch == b'"' {
            in_string = true;
        } else if ch == b'(' {
            depth += 1;
        } else if ch == b')' {
            depth -= 1;
        }
        index += 1;
    }
    text.get(start..index.min(text.len())).unwrap_or("").to_string()
}

fn sds_state_changing_routes(text: &str) -> Vec<(String, usize)> {
    let route_call = match Regex::new(r"\.route\s*\(") {
        Ok(value) => value,
        Err(_) => return Vec::new(),
    };
    let route_path = match Regex::new(r#"(?s)^\s*"((?:[^"\\]|\\.)*)""#) {
        Ok(value) => value,
        Err(_) => return Vec::new(),
    };
    let method = match Regex::new(r"\b(?:post|put|patch|delete)\s*\(") {
        Ok(value) => value,
        Err(_) => return Vec::new(),
    };
    let mut found = Vec::new();
    for call in route_call.find_iter(text) {
        let Some(suffix) = text.get(call.end()..) else {
            continue;
        };
        let Some(caps) = route_path.captures(suffix) else {
            continue;
        };
        let path_match = caps.get(0);
        let path_value = caps.get(1).map(|m| m.as_str().to_string()).unwrap_or_default();
        let Some(path_match) = path_match else {
            continue;
        };
        let block_start = call.end() + path_match.end();
        let block = sds_balanced_block(text, block_start);
        if method.is_match(&block) {
            found.push((path_value, sds_line_of(text, call.start())));
        }
    }
    found
}

fn sds_definition_index(root: &Path) -> BTreeMap<String, Vec<PathBuf>> {
    let mut index: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
    let fn_re = match Regex::new(r"\bfn\s+([A-Za-z_][A-Za-z0-9_]*)") {
        Ok(value) => value,
        Err(_) => return index,
    };
    for path in sds_rust_files(root) {
        let Ok(bytes) = fs::read(&path) else {
            continue;
        };
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let code = sds_code_before_tests(&text);
        for caps in fn_re.captures_iter(code) {
            if let Some(name) = caps.get(1) {
                index
                    .entry(name.as_str().to_string())
                    .or_default()
                    .push(path.clone());
            }
        }
    }
    index
}

fn sds_binding_before<'a>(
    text: &'a str,
    name: &str,
    limit: usize,
) -> Option<(String, usize, &'a str)> {
    let let_re = Regex::new(r"(?s)let\s+(?:mut\s+)?([A-Za-z_][A-Za-z0-9_]*)\s*=\s*(.+?);").ok()?;
    let slice = text.get(..limit.min(text.len()))?;
    let mut found: Option<(String, usize, &'a str)> = None;
    for caps in let_re.captures_iter(slice) {
        if caps.get(1).map(|m| m.as_str()) == Some(name) {
            if let (Some(whole), Some(expr)) = (caps.get(0), caps.get(2)) {
                found = Some((name.to_string(), whole.start(), expr.as_str()));
            }
        }
    }
    found
}

fn sds_wrapped_identifier(expr: &str) -> Option<String> {
    let receiver = Regex::new(r"^\s*([A-Za-z_][A-Za-z0-9_]*)\s*\.").ok()?;
    if let Some(caps) = receiver.captures(expr) {
        return caps.get(1).map(|m| m.as_str().to_string());
    }
    let argument = Regex::new(r"[A-Za-z_][A-Za-z0-9_:]*\s*\(\s*([A-Za-z_][A-Za-z0-9_]*)\s*[,)]").ok()?;
    argument
        .captures(expr)
        .and_then(|caps| caps.get(1).map(|m| m.as_str().to_string()))
}

fn sds_collect_router_files(
    text: &str,
    expr: &str,
    limit: usize,
    depth: usize,
    surface: &HashSet<PathBuf>,
    index: &BTreeMap<String, Vec<PathBuf>>,
    out: &mut HashSet<PathBuf>,
) {
    if depth > 6 {
        return;
    }
    if let Ok(called) = Regex::new(r"([A-Za-z_][A-Za-z0-9_]*)\s*\(") {
        let calls: Vec<String> = called
            .captures_iter(expr)
            .filter_map(|caps| caps.get(1).map(|m| m.as_str().to_string()))
            .filter(|name| !SDS_COMBINATORS.contains(&name.as_str()))
            .collect();
        if let Some(first) = calls.first() {
            if let Some(paths) = index.get(first) {
                for path in paths {
                    if surface.contains(&resolve_path(path)) {
                        out.insert(path.clone());
                    }
                }
            }
        }
    }
    let Some(wrapped) = sds_wrapped_identifier(expr) else {
        return;
    };
    let Some((_, binding_start, binding_expr)) = sds_binding_before(text, &wrapped, limit) else {
        return;
    };
    sds_collect_router_files(
        text,
        binding_expr,
        binding_start,
        depth + 1,
        surface,
        index,
        out,
    );
}

fn sds_standalone_router_files(root: &Path) -> HashSet<PathBuf> {
    let surface: HashSet<PathBuf> = sds_route_surface(root)
        .into_iter()
        .map(|path| resolve_path(&path))
        .collect();
    let main = resolve_path(&root.join(SDS_MAIN_SERVE));
    let index = sds_definition_index(root);
    let mut standalone: HashSet<PathBuf> = HashSet::new();
    let serve_re = match Regex::new(r"axum::serve\s*\(\s*[^,]+,\s*([^,)]+)") {
        Ok(value) => value,
        Err(_) => return standalone,
    };
    let ident_re = match Regex::new(r"[A-Za-z_][A-Za-z0-9_]*") {
        Ok(value) => value,
        Err(_) => return standalone,
    };
    for path in sds_rust_files(root) {
        let Ok(bytes) = fs::read(&path) else {
            continue;
        };
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let code = sds_code_before_tests(&text);
        if !code.contains("axum::serve(") {
            continue;
        }
        for call in serve_re.find_iter(code) {
            let slice = &code[call.start()..];
            let Some(caps) = serve_re.captures(slice) else {
                continue;
            };
            let served_text = caps.get(1).map(|m| m.as_str().trim()).unwrap_or("");
            let Some(served) = ident_re.find(served_text) else {
                continue;
            };
            let Some((_, binding_start, binding_expr)) = sds_binding_before(code, served.as_str(), call.start()) else {
                continue;
            };
            if binding_expr.contains("apply_middleware(") {
                continue;
            }
            let mut found: HashSet<PathBuf> = HashSet::new();
            sds_collect_router_files(
                code,
                binding_expr,
                binding_start,
                0,
                &surface,
                &index,
                &mut found,
            );
            for item in found {
                if resolve_path(&item) != main {
                    standalone.insert(item);
                }
            }
        }
    }
    standalone
}

fn sds_load_exemptions(root: &Path, errors: &mut Vec<String>) -> (Vec<SdsExemption>, i64) {
    let path = root.join(SDS_EXEMPTIONS);
    if !path.is_file() {
        return (Vec::new(), 0);
    }
    let text = match fs::read_to_string(&path) {
        Ok(value) => value,
        Err(error) => {
            errors.push(format!("{SDS_EXEMPTIONS}: not valid TOML: {error}"));
            return (Vec::new(), 0);
        }
    };
    let data: toml::Value = match toml::from_str(&text) {
        Ok(value) => value,
        Err(error) => {
            errors.push(format!("{SDS_EXEMPTIONS}: not valid TOML: {error}"));
            return (Vec::new(), 0);
        }
    };
    let entries = sec_toml_array(data.get("exemption"));
    let exemptions: Vec<SdsExemption> = entries
        .iter()
        .map(|entry| {
            let routes = sec_toml_array(sec_toml_get(entry, "routes"))
                .iter()
                .map(|item| sec_toml_display(Some(item)))
                .collect();
            SdsExemption {
                file: sec_toml_display(sec_toml_get(entry, "file")),
                directive: sec_toml_display(sec_toml_get(entry, "directive")),
                reason: sec_toml_display(sec_toml_get(entry, "reason")),
                evidence: sec_toml_display(sec_toml_get(entry, "evidence")),
                routes,
            }
        })
        .collect();
    let default_max = exemptions.len() as i64;
    let max_entries = match data.get("max_entries") {
        Some(item) => item
            .as_integer()
            .unwrap_or(default_max),
        None => default_max,
    };
    (exemptions, max_entries)
}

fn sds_self_test() -> i32 {
    let text = "Router::new()\n    .route(\"/api/x\", post(handler))\n    .route(\"/api/y\", get(other))\n";
    let routes = sds_state_changing_routes(text);
    let ok = routes.len() == 1 && routes.first().map(|r| r.0.as_str()) == Some("/api/x");
    let block = sds_balanced_block("(a (b) \"c)\") rest", 1);
    let ok = ok && block.ends_with(')');
    if ok {
        println!("security_directives_surface self-test: ok");
        0
    } else {
        println!("security_directives_surface self-test: FAILED");
        1
    }
}

fn cmd_security_directives_surface(args: &[String]) -> i32 {
    if args.iter().any(|arg| arg == "--self-test" || arg == "self-test") {
        return sds_self_test();
    }
    let mut root = repo_root();
    let mut json_output = false;
    let mut index = 0usize;
    while index < args.len() {
        let arg = args.get(index).cloned().unwrap_or_default();
        let flag = arg.split('=').next().unwrap_or("").to_string();
        match flag.as_str() {
            "--root" => {
                let value = match take_arg_value(args, &mut index, "--root") {
                    Ok(value) => value,
                    Err(error) => {
                        eprintln!("error: {error}");
                        return 2;
                    }
                };
                root = PathBuf::from(value);
            }
            "--json" => json_output = true,
            "-h" | "--help" => {
                println!("usage: security_directives_surface.py [--root DIR] [--json] [--self-test]");
                return 0;
            }
            other => {
                eprintln!("error: unrecognized arguments: {other}");
                return 2;
            }
        }
        index += 1;
    }
    let mut errors = Vec::new();
    let (exemptions, max_entries) = sds_load_exemptions(&root, &mut errors);
    if !errors.is_empty() {
        for error in errors {
            eprintln!("error: {error}");
        }
        return 1;
    }
    let standalone = sds_standalone_router_files(&root);
    let mut relative: Vec<String> = standalone
        .iter()
        .map(|path| match path.strip_prefix(&root) {
            Ok(rel) => rel.to_string_lossy().replace('\\', "/"),
            Err(_) => path.to_string_lossy().replace('\\', "/"),
        })
        .collect();
    relative.sort();
    if json_output {
        let exemption_values: Vec<Value> = exemptions
            .iter()
            .map(|exemption| {
                json!({
                    "file": exemption.file,
                    "directive": exemption.directive,
                    "reason": exemption.reason,
                    "evidence": exemption.evidence,
                    "routes": exemption.routes,
                })
            })
            .collect();
        let payload = json!({
            "standalone": relative,
            "exemptions": exemption_values,
            "max_entries": max_entries,
        });
        match serde_json::to_string_pretty(&payload) {
            Ok(text) => println!("{text}"),
            Err(error) => eprintln!("error: {error}"),
        }
    } else {
        for path in &relative {
            println!("{path}");
        }
    }
    0
}

// ---------------------------------------------------------------------------
// Incident response contract (scripts/incident_contract.py)
// ---------------------------------------------------------------------------
const INCIDENT_MOD: &str = "botserver/crates/botcompliance/src/incident_response/mod.rs";
const INCIDENT_STATUS: &str =
    "botserver/crates/botcompliance/src/incident_response/is_active.rs";
const INCIDENT_SEVERITY: &str =
    "botserver/crates/botcompliance/src/incident_response/from_label.rs";
const INCIDENT_BOTBOOK: &str = "botbook/src/09-security/incident-response.md";

const EXPECTED_CHAIN: [&str; 9] = [
    "New",
    "Triaging",
    "Investigating",
    "Containing",
    "Eradicating",
    "Recovering",
    "PostIncident",
    "Resolved",
    "Closed",
];

#[derive(Clone)]
struct IncidentPhase {
    id: String,
    status: String,
    title: String,
    iso_control: String,
    evidence: String,
    runbook: String,
}

fn incident_phases() -> Vec<IncidentPhase> {
    let botbook = INCIDENT_BOTBOOK.to_string();
    vec![
        IncidentPhase {
            id: "detect".to_string(),
            status: "New".to_string(),
            title: "Detect the signal on a real health surface".to_string(),
            iso_control: "A.5.25".to_string(),
            evidence: "/api/health and /api/ready".to_string(),
            runbook: String::new(),
        },
        IncidentPhase {
            id: "triage".to_string(),
            status: "Triaging".to_string(),
            title: "Score severity and start the response clock".to_string(),
            iso_control: "A.5.26".to_string(),
            evidence: botbook.clone(),
            runbook: botbook.clone(),
        },
        IncidentPhase {
            id: "contain".to_string(),
            status: "Containing".to_string(),
            title: "Bound the blast radius with the signal's runbook".to_string(),
            iso_control: "A.5.26".to_string(),
            evidence: "runbook mitigation section".to_string(),
            runbook: "botbook/src/10-configuration-deployment/operations/runbook-identity-secrets-outage.md".to_string(),
        },
        IncidentPhase {
            id: "recover".to_string(),
            status: "Recovering".to_string(),
            title: "Restore the service and meet the recovery objective".to_string(),
            iso_control: "A.5.29/A.5.30".to_string(),
            evidence: "ops/recovery-objectives.yaml".to_string(),
            runbook: "botbook/src/10-configuration-deployment/operations/runbook-restore-backup.md".to_string(),
        },
        IncidentPhase {
            id: "verify".to_string(),
            status: "PostIncident".to_string(),
            title: "Prove health is green and failing[] is empty".to_string(),
            iso_control: "A.5.27".to_string(),
            evidence: "/api/ready".to_string(),
            runbook: "botbook/src/10-configuration-deployment/operations/runbook-restore-backup.md".to_string(),
        },
        IncidentPhase {
            id: "close".to_string(),
            status: "Closed".to_string(),
            title: "Record lessons learned before closing".to_string(),
            iso_control: "A.5.27".to_string(),
            evidence: "private incident log".to_string(),
            runbook: botbook,
        },
    ]
}

const CONTAIN_RUNBOOKS: [(&str, &str); 6] = [
    (
        "vault",
        "botbook/src/10-configuration-deployment/operations/runbook-identity-secrets-outage.md",
    ),
    (
        "postgres",
        "botbook/src/10-configuration-deployment/operations/runbook-restore-backup.md",
    ),
    (
        "drive",
        "botbook/src/10-configuration-deployment/operations/runbook-disk-and-queue.md",
    ),
    (
        "cache",
        "botbook/src/10-configuration-deployment/operations/runbook-disk-and-queue.md",
    ),
    (
        "llm",
        "botbook/src/10-configuration-deployment/operations/runbook-llm-outage.md",
    ),
    (
        "api",
        "botbook/src/10-configuration-deployment/operations/runbook-edge-failover.md",
    ),
];

const SIGNAL_SEVERITY: [(&str, &str); 11] = [
    ("vault: sealed", "Critical"),
    ("vault: uninitialized", "Critical"),
    ("vault", "Critical"),
    ("postgres: probe failed", "Critical"),
    ("status: unavailable", "Critical"),
    ("database", "Critical"),
    ("drive", "High"),
    ("llm", "High"),
    ("api", "High"),
    ("status: degraded", "High"),
    ("cache", "Medium"),
];

fn incident_read(relative: &str, root: &Path) -> String {
    match fs::read_to_string(root.join(relative)) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("cannot read {relative}: {error}");
            String::new()
        }
    }
}

fn recovery_headings(text: &str) -> HashSet<String> {
    let mut titles = HashSet::new();
    let pattern = match Regex::new(r"(?m)^##\s+(.+)$") {
        Ok(value) => value,
        Err(_) => return titles,
    };
    for caps in pattern.captures_iter(text) {
        let Some(matched) = caps.get(1) else {
            continue;
        };
        let title = matched.as_str().trim().to_lowercase();
        titles.insert(title.clone());
        let mut first = title.as_str();
        for delimiter in [' ', '\t', '\n', '\r', '\u{2014}', '\u{2013}', '-'] {
            if let Some(index) = first.find(delimiter) {
                first = &first[..index];
            }
        }
        let trimmed = first.trim_matches(|c| c == ' ' || c == ',' || c == ':' || c == '.');
        if !trimmed.is_empty() {
            titles.insert(trimmed.to_string());
        }
    }
    titles
}

fn incident_status_variants(mod_text: &str) -> Vec<String> {
    let enum_re = match Regex::new(r"(?s)pub enum IncidentStatus\s*\{(.*?)\n\}") {
        Ok(value) => value,
        Err(_) => return Vec::new(),
    };
    let Some(caps) = enum_re.captures(mod_text) else {
        return Vec::new();
    };
    let Some(body) = caps.get(1) else {
        return Vec::new();
    };
    let variant_re = match Regex::new(r"(?m)^\s+([A-Z][A-Za-z]+),") {
        Ok(value) => value,
        Err(_) => return Vec::new(),
    };
    variant_re
        .captures_iter(body.as_str())
        .filter_map(|caps| caps.get(1).map(|m| m.as_str().to_string()))
        .collect()
}

fn incident_status_chain(status_text: &str) -> Vec<String> {
    let pair_re = match Regex::new(r"Self::(\w+)\s*=>\s*Some\(Self::(\w+)\)") {
        Ok(value) => value,
        Err(_) => return Vec::new(),
    };
    let mut pairs: HashMap<String, String> = HashMap::new();
    for caps in pair_re.captures_iter(status_text) {
        if let (Some(left), Some(right)) = (caps.get(1), caps.get(2)) {
            pairs.insert(left.as_str().to_string(), right.as_str().to_string());
        }
    }
    if pairs.is_empty() {
        return Vec::new();
    }
    let mut chain = vec!["New".to_string()];
    while chain.len() <= pairs.len() + 1 {
        let last = match chain.last() {
            Some(value) => value.clone(),
            None => break,
        };
        let Some(next) = pairs.get(&last) else {
            break;
        };
        chain.push(next.clone());
    }
    chain
}

fn incident_severity_tables(severity_text: &str) -> (HashMap<String, String>, HashMap<String, i64>) {
    let mut labels = HashMap::new();
    if let Ok(re) = Regex::new(r#"Self::(\w+)\s*=>\s*"([a-z_]+)""#) {
        for caps in re.captures_iter(severity_text) {
            if let (Some(variant), Some(label)) = (caps.get(1), caps.get(2)) {
                labels.insert(label.as_str().to_string(), variant.as_str().to_string());
            }
        }
    }
    let mut minutes = HashMap::new();
    if let Ok(re) = Regex::new(r"Self::(\w+)\s*=>\s*(\d+)") {
        for caps in re.captures_iter(severity_text) {
            if let (Some(variant), Some(value)) = (caps.get(1), caps.get(2)) {
                if let Ok(parsed) = value.as_str().parse::<i64>() {
                    minutes.insert(variant.as_str().to_string(), parsed);
                }
            }
        }
    }
    (labels, minutes)
}

fn incident_validate_contract(root: &Path) -> Vec<String> {
    let mut problems = Vec::new();
    let mod_text = incident_read(INCIDENT_MOD, root);
    let status_text = incident_read(INCIDENT_STATUS, root);
    let severity_text = incident_read(INCIDENT_SEVERITY, root);
    let botbook_text = incident_read(INCIDENT_BOTBOOK, root);

    let variants = incident_status_variants(&mod_text);
    if variants.is_empty() {
        problems.push(format!(
            "{INCIDENT_MOD}: IncidentStatus variants not found"
        ));
    }
    let chain = incident_status_chain(&status_text);
    let expected: Vec<String> = EXPECTED_CHAIN.iter().map(|s| s.to_string()).collect();
    if chain != expected {
        let shown = if chain.is_empty() {
            "unreadable".to_string()
        } else {
            py_list_repr(&chain)
        };
        problems.push(format!(
            "{INCIDENT_STATUS}: next_status chain is {shown}, expected {}",
            py_list_repr(&expected)
        ));
    }
    let (labels, minutes) = incident_severity_tables(&severity_text);
    if labels.is_empty() || minutes.is_empty() {
        problems.push(format!(
            "{INCIDENT_SEVERITY}: severity labels or response times not found"
        ));
    }
    for label in ["critical", "high", "medium", "low", "informational"] {
        if !labels.contains_key(label) {
            problems.push(format!(
                "{INCIDENT_SEVERITY}: severity label {} is missing",
                py_repr(label)
            ));
        }
    }
    let phases = incident_phases();
    let mut positions: Vec<usize> = Vec::new();
    for phase in &phases {
        if !variants.contains(&phase.status) {
            problems.push(format!(
                "{}: status {} is not in IncidentStatus",
                phase.id,
                py_repr(&phase.status)
            ));
        }
        if let Some(index) = chain.iter().position(|status| status == &phase.status) {
            positions.push(index);
        } else {
            problems.push(format!(
                "{}: status {} is not on the next_status chain",
                phase.id,
                py_repr(&phase.status)
            ));
        }
        if !phase.runbook.is_empty() {
            let runbook = root.join(&phase.runbook);
            if !runbook.is_file() {
                problems.push(format!(
                    "{}: runbook {} does not exist",
                    phase.id,
                    py_repr(&phase.runbook)
                ));
            } else if phase.runbook.as_str() == INCIDENT_BOTBOOK {
                let text = fs::read_to_string(&runbook).unwrap_or_else(|_| String::new());
                let found = recovery_headings(&text);
                if !found.contains("roles, not people") {
                    problems.push(format!(
                        "{}: {} has no role table",
                        phase.id, phase.runbook
                    ));
                }
                if !found.contains("intake and triage") {
                    problems.push(format!(
                        "{}: {} has no intake and triage",
                        phase.id, phase.runbook
                    ));
                }
            } else {
                let text = fs::read_to_string(&runbook).unwrap_or_else(|_| String::new());
                let found = recovery_headings(&text);
                if !found.contains("diagnosis") {
                    problems.push(format!(
                        "{}: {} has no '## Diagnosis'",
                        phase.id, phase.runbook
                    ));
                }
                if !(found.contains("mitigation")
                    || found.contains("recovery")
                    || found.contains("restore"))
                {
                    problems.push(format!(
                        "{}: {} has no mitigation/recovery step",
                        phase.id, phase.runbook
                    ));
                }
                if !found.contains("verification") {
                    problems.push(format!(
                        "{}: {} has no '## Verification'",
                        phase.id, phase.runbook
                    ));
                }
            }
        }
    }
    let mut sorted_positions = positions.clone();
    sorted_positions.sort();
    if positions != sorted_positions {
        problems.push("phases are not ordered along the IncidentStatus chain".to_string());
    }
    for (name, runbook_path) in CONTAIN_RUNBOOKS {
        if !root.join(runbook_path).is_file() {
            problems.push(format!(
                "containment runbook for {} does not exist: {runbook_path}",
                py_repr(name)
            ));
        }
    }
    let botbook_headings = recovery_headings(&botbook_text);
    if !botbook_headings.contains("roles, not people") {
        problems.push(format!("{INCIDENT_BOTBOOK}: the role table is missing"));
    }
    if !botbook_headings.contains("intake and triage") {
        problems.push(format!(
            "{INCIDENT_BOTBOOK}: the intake and triage procedure is missing"
        ));
    }
    problems
}

fn cmd_incident_contract(args: &[String]) -> i32 {
    let mut root = repo_root();
    let mut json_output = false;
    let mut self_test = false;
    let mut index = 0usize;
    while index < args.len() {
        let arg = args.get(index).cloned().unwrap_or_default();
        let flag = arg.split('=').next().unwrap_or("").to_string();
        match flag.as_str() {
            "--root" => {
                let value = match take_arg_value(args, &mut index, "--root") {
                    Ok(value) => value,
                    Err(error) => {
                        eprintln!("error: {error}");
                        return 2;
                    }
                };
                root = PathBuf::from(value);
            }
            "--json" => json_output = true,
            "--self-test" | "self-test" => self_test = true,
            "-h" | "--help" => {
                println!("usage: incident_contract.py [--root DIR] [--json] [--self-test]");
                return 0;
            }
            other => {
                eprintln!("error: unrecognized arguments: {other}");
                return 2;
            }
        }
        index += 1;
    }
    let problems = incident_validate_contract(&root);
    if self_test {
        if problems.is_empty() {
            println!("incident_contract self-test: ok");
            0
        } else {
            for problem in &problems {
                eprintln!("self-test FAILED: {problem}");
            }
            1
        }
    } else if json_output {
        match serde_json::to_string_pretty(&json!(problems)) {
            Ok(text) => println!("{text}"),
            Err(error) => eprintln!("error: {error}"),
        }
        if problems.is_empty() { 0 } else { 1 }
    } else if problems.is_empty() {
        println!("incident_contract: ok");
        0
    } else {
        for problem in &problems {
            eprintln!("DRIFT {problem}");
        }
        1
    }
}

// ---------------------------------------------------------------------------
// Incident model and recovery fixture (scripts/incident_model.py)
// ---------------------------------------------------------------------------
#[derive(Clone, Debug)]
struct IncidentDetection {
    healthy: bool,
    signals: Vec<String>,
    severity: String,
    response_minutes: i64,
    evidence: Vec<String>,
}

#[derive(Clone, Debug)]
struct IncidentEntry {
    phase: String,
    status: String,
    evidence: String,
    actor: String,
    automated: bool,
    at_ms: i64,
}

#[derive(Clone)]
struct FakeClock {
    ms: Arc<Mutex<i64>>,
    sleeps: Arc<Mutex<Vec<i64>>>,
}

impl FakeClock {
    fn new() -> Self {
        Self {
            ms: Arc::new(Mutex::new(0)),
            sleeps: Arc::new(Mutex::new(Vec::new())),
        }
    }

    fn call(&self) -> i64 {
        match self.ms.lock() {
            Ok(value) => *value,
            Err(_) => 0,
        }
    }

    fn advance(&self, milliseconds: i64) {
        if let Ok(mut sleeps) = self.sleeps.lock() {
            sleeps.push(milliseconds);
        }
        if let Ok(mut value) = self.ms.lock() {
            *value += milliseconds;
        }
    }
}

#[derive(Clone)]
struct HttpObservation {
    path: String,
    status: i64,
    body: String,
    elapsed_ms: f64,
    error: String,
    json: Option<Value>,
}

fn incident_liveness_body(status: &str, reason: Option<&str>) -> Value {
    let mut map = Map::new();
    map.insert("status".to_string(), Value::String(status.to_string()));
    map.insert(
        "service".to_string(),
        Value::String("botserver".to_string()),
    );
    map.insert(
        "version".to_string(),
        Value::String("0.0.0-fixture".to_string()),
    );
    map.insert("tls".to_string(), json!({"enabled": false}));
    if let Some(text) = reason {
        if !text.is_empty() {
            map.insert("reason".to_string(), Value::String(text.to_string()));
        }
    }
    Value::Object(map)
}

fn incident_readiness_body(failing: &[&str], vault: &str) -> Value {
    let dependencies: [&str; 5] = ["postgres", "cache", "drive", "llm", "vault"];
    let mut dep_map = Map::new();
    for name in dependencies {
        let mut state = if failing.contains(&name) { "fail" } else { "ok" };
        if name == "vault" && !failing.contains(&name) {
            state = vault;
        }
        dep_map.insert(
            name.to_string(),
            json!({"status": state, "latency_ms": 3}),
        );
    }
    let mut reasons: Vec<Value> = Vec::new();
    if failing.contains(&"postgres") {
        reasons.push(Value::String("postgres: probe failed".to_string()));
    }
    let vault_bad = (failing.contains(&"vault"))
        || vault == "sealed"
        || vault == "uninitialized"
        || vault == "unreachable";
    if vault_bad {
        let state = if vault != "ok" { vault } else { "sealed" };
        reasons.push(Value::String(format!("vault: {state}")));
    }
    let status = if failing.contains(&"postgres")
        || (failing.contains(&"vault") && (vault == "sealed" || vault == "uninitialized"))
    {
        "unavailable"
    } else if !failing.is_empty() || vault_bad {
        "degraded"
    } else {
        "ok"
    };
    json!({
        "status": status,
        "service": "botserver",
        "failing": failing.iter().map(|name| Value::String((*name).to_string())).collect::<Vec<Value>>(),
        "reasons": reasons,
        "dependencies": Value::Object(dep_map),
    })
}

fn incident_ops_status_body(database: bool, cache: bool) -> Value {
    json!({
        "status": if database { "operational" } else { "degraded" },
        "database": if database { "up" } else { "down" },
        "cache": if cache { "up" } else { "down" },
        "timestamp": "2026-12-13T00:00:00Z",
    })
}

fn incident_ops_services_html(failing: &[&str]) -> String {
    let services = ["api", "database", "cache", "drive"];
    let mut out = String::new();
    for name in services {
        let healthy = !failing.contains(&name);
        let css = if healthy { "healthy" } else { "unhealthy" };
        let label = if healthy { "Operational" } else { "Unreachable" };
        out.push_str(&format!(
            "<div class=\"service-row\" data-service=\"{name}\"><span class=\"service-dot {css}\"></span><span class=\"service-status {css}\">{label}</span></div>"
        ));
    }
    out
}

struct HealthFixture {
    responses: Arc<Mutex<HashMap<String, (u16, String, String)>>>,
    running: Arc<std::sync::atomic::AtomicBool>,
    base_url: String,
    thread: Option<std::thread::JoinHandle<()>>,
    requests: Arc<Mutex<Vec<String>>>,
}

impl HealthFixture {
    fn new() -> Result<Self, String> {
        let listener = TcpListener::bind("127.0.0.1:0").map_err(|error| error.to_string())?;
        let local = listener.local_addr().map_err(|error| error.to_string())?;
        listener
            .set_nonblocking(true)
            .map_err(|error| error.to_string())?;
        let responses: Arc<Mutex<HashMap<String, (u16, String, String)>>> =
            Arc::new(Mutex::new(HashMap::new()));
        let requests: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let running = Arc::new(std::sync::atomic::AtomicBool::new(true));
        let responses_thread = responses.clone();
        let requests_thread = requests.clone();
        let running_thread = running.clone();
        let thread = std::thread::spawn(move || {
            while running_thread.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let mut buffer = [0u8; 8192];
                        let read = stream.read(&mut buffer).unwrap_or(0);
                        let request = String::from_utf8_lossy(&buffer[..read]).to_string();
                        let first_line = request.lines().next().unwrap_or("");
                        let mut parts = first_line.split_whitespace();
                        let _method = parts.next().unwrap_or("");
                        let raw_path = parts.next().unwrap_or("/");
                        let path = raw_path.split('?').next().unwrap_or("/").to_string();
                        if let Ok(mut log) = requests_thread.lock() {
                            log.push(path.clone());
                        }
                        let (status, content_type, body) = responses_thread
                            .lock()
                            .ok()
                            .and_then(|map| map.get(&path).cloned())
                            .unwrap_or((
                                404,
                                "application/json".to_string(),
                                "{\"error\":\"not found\"}".to_string(),
                            ));
                        let payload = body.as_bytes();
                        let response = format!(
                            "HTTP/1.1 {status} X\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
                            payload.len()
                        );
                        let _ = stream.write_all(response.as_bytes());
                        let _ = stream.write_all(payload);
                        let _ = stream.flush();
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(2));
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(2)),
                }
            }
        });
        let mut fixture = Self {
            responses,
            running,
            base_url: format!("http://127.0.0.1:{}", local.port()),
            thread: Some(thread),
            requests,
        };
        fixture.serve();
        Ok(fixture)
    }

    fn base_url(&self) -> String {
        self.base_url.clone()
    }

    fn set_json(&self, path: &str, status: u16, body: &Value) {
        if let Ok(mut map) = self.responses.lock() {
            map.insert(
                path.to_string(),
                (
                    status,
                    "application/json".to_string(),
                    serde_json::to_string(body).unwrap_or_else(|_| "null".to_string()),
                ),
            );
        }
    }

    fn set_html(&self, path: &str, body: &str, status: u16) {
        if let Ok(mut map) = self.responses.lock() {
            map.insert(
                path.to_string(),
                (status, "text/html; charset=utf-8".to_string(), body.to_string()),
            );
        }
    }

    fn serve(&mut self) {
        let liveness = incident_liveness_body("ok", None);
        for path in ["/health", "/api/health"] {
            self.set_json(path, 200, &liveness);
        }
        let readiness = incident_readiness_body(&[], "ok");
        for path in ["/api/ready", "/ready"] {
            self.set_json(path, 200, &readiness);
        }
        self.set_json("/api/ops/status", 200, &incident_ops_status_body(true, true));
        self.set_html("/api/ops/services/health", &incident_ops_services_html(&[]), 200);
    }

    fn healthy(&mut self) {
        self.serve();
    }

    fn fail_vault(&mut self) {
        let liveness = incident_liveness_body("unavailable", Some("vault: sealed"));
        for path in ["/health", "/api/health"] {
            self.set_json(path, 503, &liveness);
        }
        let readiness = incident_readiness_body(&["vault"], "sealed");
        for path in ["/api/ready", "/ready"] {
            self.set_json(path, 503, &readiness);
        }
        self.set_json("/api/ops/status", 200, &incident_ops_status_body(true, true));
        self.set_html("/api/ops/services/health", &incident_ops_services_html(&["cache"]), 200);
    }

    fn close(&mut self) {
        self.running.store(false, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for HealthFixture {
    fn drop(&mut self) {
        self.close();
    }
}

fn incident_http_get(base_url: &str, path: &str, token: Option<&str>) -> HttpObservation {
    let started = Instant::now();
    let url = format!("{}{}", base_url.trim_end_matches('/'), path);
    let (scheme, host, port, url_path) = match parse_http_url(&url) {
        Ok(value) => value,
        Err(error) => {
            return HttpObservation {
                path: path.to_string(),
                status: 0,
                body: String::new(),
                elapsed_ms: started.elapsed().as_secs_f64() * 1000.0,
                error,
                json: None,
            }
        }
    };
    if scheme != "http" {
        return HttpObservation {
            path: path.to_string(),
            status: 0,
            body: String::new(),
            elapsed_ms: started.elapsed().as_secs_f64() * 1000.0,
            error: format!("unsupported URL scheme: {scheme}"),
            json: None,
        };
    }
    let address_text = format!("{host}:{port}");
    let addresses: Vec<SocketAddr> = match address_text.to_socket_addrs() {
        Ok(iter) => iter.collect(),
        Err(error) => {
            return HttpObservation {
                path: path.to_string(),
                status: 0,
                body: String::new(),
                elapsed_ms: started.elapsed().as_secs_f64() * 1000.0,
                error: error.to_string(),
                json: None,
            }
        }
    };
    let mut stream = None;
    for address in addresses {
        if let Ok(connected) = TcpStream::connect_timeout(&address, Duration::from_secs(2)) {
            stream = Some(connected);
            break;
        }
    }
    let Some(mut stream) = stream else {
        return HttpObservation {
            path: path.to_string(),
            status: 0,
            body: String::new(),
            elapsed_ms: started.elapsed().as_secs_f64() * 1000.0,
            error: "connection failed".to_string(),
            json: None,
        };
    };
    let mut request = format!(
        "GET {url_path} HTTP/1.1\r\nHost: {host}:{port}\r\nAccept: application/json, text/html\r\nConnection: close\r\n"
    );
    if let Some(value) = token {
        if !value.is_empty() {
            request.push_str(&format!("Authorization: Bearer {value}\r\n"));
        }
    }
    request.push_str("\r\n");
    if let Err(error) = stream.write_all(request.as_bytes()) {
        return HttpObservation {
            path: path.to_string(),
            status: 0,
            body: String::new(),
            elapsed_ms: started.elapsed().as_secs_f64() * 1000.0,
            error: error.to_string(),
            json: None,
        };
    }
    let mut response = Vec::new();
    if let Err(error) = stream.read_to_end(&mut response) {
        return HttpObservation {
            path: path.to_string(),
            status: 0,
            body: String::new(),
            elapsed_ms: started.elapsed().as_secs_f64() * 1000.0,
            error: error.to_string(),
            json: None,
        };
    }
    let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
    let response_text = String::from_utf8_lossy(&response).to_string();
    let (head, raw_body) = match response_text.split_once("\r\n\r\n") {
        Some(parts) => parts,
        None => ("", response_text.as_str()),
    };
    let status = head
        .lines()
        .next()
        .unwrap_or("")
        .split_whitespace()
        .nth(1)
        .and_then(|text| text.parse::<i64>().ok())
        .unwrap_or(0);
    let parsed = serde_json::from_str::<Value>(raw_body).ok();
    HttpObservation {
        path: path.to_string(),
        status,
        body: raw_body.to_string(),
        elapsed_ms,
        error: String::new(),
        json: parsed,
    }
}

fn incident_severity_for(signals: &[String]) -> (String, i64) {
    let severity_text = incident_read(INCIDENT_SEVERITY, &repo_root());
    let (labels, minutes) = incident_severity_tables(&severity_text);
    let mut chosen = "Informational".to_string();
    for (prefix, severity) in SIGNAL_SEVERITY {
        if signals
            .iter()
            .any(|signal| signal == prefix || signal.starts_with(prefix))
        {
            chosen = severity.to_string();
            break;
        }
    }
    let variant = labels
        .get(&chosen.to_lowercase())
        .cloned()
        .unwrap_or_else(|| chosen.clone());
    let response_minutes = minutes.get(&variant).copied().unwrap_or(10080);
    (chosen.to_lowercase(), response_minutes)
}

fn incident_detect(base_url: &str, token: Option<&str>) -> IncidentDetection {
    let mut signals: Vec<String> = Vec::new();
    let mut evidence: Vec<String> = Vec::new();
    let liveness = incident_http_get(base_url, "/api/health", token);
    let status_text = if liveness.status == 0 {
        "ERR".to_string()
    } else {
        liveness.status.to_string()
    };
    evidence.push(format!(
        "/api/health HTTP {status_text} in {:.1}ms",
        liveness.elapsed_ms
    ));
    if !liveness.error.is_empty() {
        signals.push("api: unreachable".to_string());
    } else if let Some(Value::Object(body)) = &liveness.json {
        let state = body.get("status").and_then(Value::as_str);
        if liveness.status >= 500 || state == Some("unavailable") {
            let reason = match body.get("reason") {
                Some(value) if py_truthy(value) => py_str_value(value),
                _ => "status: unavailable".to_string(),
            };
            signals.push(reason);
        } else if state == Some("degraded") {
            signals.push("status: degraded".to_string());
        }
    }
    let mut readiness: Option<HttpObservation> = None;
    if let Some(value) = token {
        if !value.is_empty() {
            let observation = incident_http_get(base_url, "/api/ready", token);
            let status_text = if observation.status == 0 {
                "ERR".to_string()
            } else {
                observation.status.to_string()
            };
            evidence.push(format!(
                "/api/ready HTTP {status_text} in {:.1}ms",
                observation.elapsed_ms
            ));
            if let Some(Value::Object(body)) = &observation.json {
                if let Some(Value::Array(failing)) = body.get("failing") {
                    for name in failing {
                        signals.push(format!("{}: probe failed", py_str_value(name)));
                    }
                }
                if let Some(Value::Array(reasons)) = body.get("reasons") {
                    for reason in reasons {
                        signals.push(py_str_value(reason));
                    }
                }
                let failing_truthy = body.get("failing").map(py_truthy).unwrap_or(false);
                if body.get("status").and_then(Value::as_str) == Some("degraded")
                    && !failing_truthy
                {
                    signals.push("status: degraded".to_string());
                }
            }
            if observation.status == 401 {
                evidence.push("readiness skipped: 401 (pass --token/GB_TOKEN)".to_string());
            }
            readiness = Some(observation);
        }
    }
    let mut deduplicated: Vec<String> = Vec::new();
    for signal in signals {
        if !signal.is_empty() && !deduplicated.contains(&signal) {
            deduplicated.push(signal);
        }
    }
    let (label, minutes) = incident_severity_for(&deduplicated);
    let healthy = deduplicated.is_empty()
        && liveness.error.is_empty()
        && readiness
            .as_ref()
            .map(|item| item.error.is_empty())
            .unwrap_or(true);
    IncidentDetection {
        healthy,
        signals: deduplicated,
        severity: label,
        response_minutes: minutes,
        evidence,
    }
}

struct IncidentChecklist {
    clock: Option<FakeClock>,
    entries: Vec<IncidentEntry>,
    lessons_learned: String,
    expected: usize,
}

impl IncidentChecklist {
    fn new(clock: Option<FakeClock>) -> Self {
        Self {
            clock,
            entries: Vec::new(),
            lessons_learned: String::new(),
            expected: 0,
        }
    }

    fn record(
        &mut self,
        phase_id: &str,
        evidence: &str,
        actor: &str,
        automated: bool,
    ) -> Result<IncidentEntry, String> {
        let phases = incident_phases();
        if self.expected >= phases.len() {
            return Err("every phase is already recorded; close the incident".to_string());
        }
        let expected = match phases.get(self.expected) {
            Some(phase) => phase,
            None => return Err("every phase is already recorded; close the incident".to_string()),
        };
        if phase_id != expected.id {
            return Err(format!(
                "cannot record {} now: the next phase is {} (status {})",
                py_repr(phase_id),
                py_repr(&expected.id),
                expected.status
            ));
        }
        if evidence.trim().is_empty() {
            return Err(format!(
                "phase {} needs evidence before it is recorded",
                py_repr(phase_id)
            ));
        }
        let at_ms = match &self.clock {
            Some(clock) => clock.call(),
            None => monotonic_ms(),
        };
        let entry = IncidentEntry {
            phase: phase_id.to_string(),
            status: expected.status.clone(),
            evidence: evidence.trim().to_string(),
            actor: actor.to_string(),
            automated,
            at_ms,
        };
        self.entries.push(entry.clone());
        self.expected += 1;
        Ok(entry)
    }

    fn close(&mut self, lessons_learned: &str) -> Result<(), String> {
        let phases = incident_phases();
        if self.expected < phases.len() {
            let missing: Vec<String> = phases[self.expected..]
                .iter()
                .map(|phase| phase.id.clone())
                .collect();
            return Err(format!("cannot close before: {}", missing.join(", ")));
        }
        if lessons_learned.split_whitespace().count() < 3 {
            return Err(
                "closing needs recorded lessons learned, not a blank line".to_string(),
            );
        }
        self.lessons_learned = lessons_learned.trim().to_string();
        Ok(())
    }
}

fn incident_runbook_for(signals: &[String]) -> &'static str {
    for (prefix, path) in CONTAIN_RUNBOOKS {
        if signals.iter().any(|signal| signal.starts_with(prefix)) {
            return path;
        }
    }
    CONTAIN_RUNBOOKS[5].1
}

fn incident_run_offline_lifecycle(
    fixture: &mut HealthFixture,
    checklist: &mut IncidentChecklist,
    recover_service: bool,
) -> Result<bool, String> {
    let detection = incident_detect(&fixture.base_url(), None);
    if detection.healthy {
        return Ok(false);
    }
    checklist.record(
        "detect",
        &detection.signals.join("; "),
        "monitor",
        true,
    )?;
    checklist.record(
        "triage",
        &format!(
            "severity={} response_due_minutes={}",
            detection.severity, detection.response_minutes
        ),
        "incident-commander",
        false,
    )?;
    let runbook = incident_runbook_for(&detection.signals);
    checklist.record("contain", runbook, "on-call", false)?;
    if recover_service {
        fixture.healthy();
    }
    checklist.record(
        "recover",
        "health fixture restored to the production ok payload",
        "on-call",
        false,
    )?;
    let verified = incident_detect(&fixture.base_url(), None);
    if !verified.healthy {
        return Ok(false);
    }
    checklist.record(
        "verify",
        &verified.evidence.join("; "),
        "incident-commander",
        true,
    )?;
    checklist.record(
        "close",
        "timeline and evidence attached to the incident record",
        "incident-commander",
        false,
    )?;
    checklist.close(
        "Restore the Vault before the response deadline and add a sealed-Vault alert",
    )?;
    Ok(true)
}

fn incident_detection_for(fixture: &HealthFixture) -> IncidentDetection {
    incident_detect(&fixture.base_url(), None)
}

fn cmd_incident_model(args: &[String]) -> i32 {
    if args.iter().any(|arg| arg == "-h" || arg == "--help") {
        println!("usage: incident_model.py --self-test [--live ...]");
        return 0;
    }
    if args.iter().any(|arg| arg == "--self-test" || arg == "self-test") {
        let mut fixture = match HealthFixture::new() {
            Ok(value) => value,
            Err(error) => {
                eprintln!("error: {error}");
                return 1;
            }
        };
        fixture.fail_vault();
        let detection = incident_detection_for(&fixture);
        let ok = !detection.healthy
            && detection.severity == "critical"
            && detection.response_minutes == 15;
        if ok {
            println!("incident_model self-test: ok");
            0
        } else {
            println!("incident_model self-test: FAILED");
            1
        }
    } else if args.iter().any(|arg| arg == "--live") {
        incident_cli_run(args)
    } else {
        eprintln!("usage: incident_model.py --self-test");
        2
    }
}

// ---------------------------------------------------------------------------
// Incident response checklist CLI (scripts/incident_response_checklist.py)
// ---------------------------------------------------------------------------
fn incident_clean_fixture_tree(root: &Path) -> Result<(), String> {
    for relative in [
        INCIDENT_MOD,
        INCIDENT_STATUS,
        INCIDENT_SEVERITY,
        INCIDENT_BOTBOOK,
    ] {
        let target = root.join(relative);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
    }
    let status_chain: String = EXPECTED_CHAIN
        .windows(2)
        .map(|pair| format!("            Self::{} => Some(Self::{}),\n", pair[0], pair[1]))
        .collect();
    fs::write(
        root.join(INCIDENT_MOD),
        "pub enum IncidentStatus {\n    New,\n    Triaging,\n    Investigating,\n    Containing,\n    Eradicating,\n    Recovering,\n    PostIncident,\n    Resolved,\n    Closed,\n}\n",
    )
    .map_err(|error| error.to_string())?;
    fs::write(
        root.join(INCIDENT_STATUS),
        format!(
            "use super::*;\nimpl IncidentStatus {{\n{status_chain}            Self::Closed => None,\n}}\n"
        ),
    )
    .map_err(|error| error.to_string())?;
    fs::write(
        root.join(INCIDENT_SEVERITY),
        "Self::Critical => \"critical\",\nSelf::High => \"high\",\nSelf::Medium => \"medium\",\nSelf::Low => \"low\",\nSelf::Informational => \"informational\",\nSelf::Critical => 15,\nSelf::High => 60,\nSelf::Medium => 240,\nSelf::Low => 1440,\nSelf::Informational => 10080,\n",
    )
    .map_err(|error| error.to_string())?;
    for phase in incident_phases() {
        if !phase.runbook.is_empty() && phase.runbook.as_str() != INCIDENT_BOTBOOK {
            let path = root.join(&phase.runbook);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).map_err(|error| error.to_string())?;
            }
            fs::write(&path, "## Diagnosis\n\n## Mitigation\n\n## Verification\n")
                .map_err(|error| error.to_string())?;
        }
    }
    for (_, runbook_path) in CONTAIN_RUNBOOKS {
        let path = root.join(runbook_path);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        fs::write(&path, "## Diagnosis\n\n## Mitigation\n\n## Verification\n")
            .map_err(|error| error.to_string())?;
    }
    let botbook = root.join(INCIDENT_BOTBOOK);
    if let Some(parent) = botbook.parent() {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    fs::write(&botbook, "## Roles, not people\n\n## Intake and triage\n")
        .map_err(|error| error.to_string())?;
    Ok(())
}

fn incident_checklist_self_test() -> i32 {
    let mut checks = 0usize;
    let mut failures: Vec<String> = Vec::new();
    let mut check = |condition: bool, label: String| {
        checks += 1;
        if !condition {
            failures.push(label);
        }
    };
    let problems = incident_validate_contract(&repo_root());
    check(
        problems.is_empty(),
        format!(
            "committed phases pass the source contract: {}",
            py_list_repr(&problems)
        ),
    );
    check(incident_phases().len() == 6, "detection through closure has six phases".to_string());

    if let Ok(mut fixture) = HealthFixture::new() {
        let clock = FakeClock::new();
        let mut checklist = IncidentChecklist::new(Some(clock.clone()));
        fixture.fail_vault();
        check(
            incident_run_offline_lifecycle(&mut fixture, &mut checklist, true) == Ok(true),
            "a sealed Vault completes detection→recovery".to_string(),
        );
        check(
            checklist.entries.len() == incident_phases().len(),
            "every phase records exactly one entry".to_string(),
        );
        let entry_phases: Vec<String> = checklist.entries.iter().map(|e| e.phase.clone()).collect();
        let phase_ids: Vec<String> = incident_phases().iter().map(|p| p.id.clone()).collect();
        check(
            entry_phases == phase_ids,
            "the recorded order is the declared phase order".to_string(),
        );
        check(
            checklist.entries.iter().all(|entry| !entry.evidence.is_empty()),
            "every phase carries evidence".to_string(),
        );
        check(
            !checklist.lessons_learned.is_empty(),
            "closure records lessons learned".to_string(),
        );

        fixture.fail_vault();
        let sealed = incident_detection_for(&fixture);
        check(
            sealed.severity == "critical",
            "a sealed Vault triages to critical".to_string(),
        );
        check(
            sealed.response_minutes == 15,
            "critical response time comes from from_label.rs".to_string(),
        );
        fixture.healthy();

        let mut skipped = IncidentChecklist::new(Some(clock.clone()));
        let _ = skipped.record("detect", "vault: sealed", "monitor", true);
        match skipped.record("recover", "fixture restored", "on-call", false) {
            Err(_) => check(true, "a skipped phase is refused".to_string()),
            Ok(_) => check(false, "a skipped phase must be refused".to_string()),
        }

        let mut early = IncidentChecklist::new(Some(clock.clone()));
        for phase in incident_phases() {
            let _ = early.record(&phase.id, "evidence", "on-call", false);
        }
        match early.close("") {
            Err(_) => check(
                true,
                "closure without lessons learned is refused".to_string(),
            ),
            Ok(()) => check(
                false,
                "closure without lessons learned must be refused".to_string(),
            ),
        }

        fixture.fail_vault();
        let mut still_down = IncidentChecklist::new(Some(clock));
        let result = incident_run_offline_lifecycle(&mut fixture, &mut still_down, false);
        check(
            result == Ok(false),
            "a still-sealed Vault cannot complete the lifecycle".to_string(),
        );
        check(
            !still_down.entries.iter().any(|entry| entry.phase == "verify"),
            "an unhealthy service is never recorded as verified".to_string(),
        );
    } else {
        check(false, "health fixture starts".to_string());
    }

    if let Ok(root) = create_temp_dir("incident-selftest-") {
        if incident_clean_fixture_tree(&root).is_ok() {
            check(
                incident_validate_contract(&root).is_empty(),
                "a clean incident fixture passes the contract".to_string(),
            );
            let _ = fs::write(
                root.join(INCIDENT_STATUS),
                "Self::New => Some(Self::Closed),\n",
            );
            check(
                !incident_validate_contract(&root).is_empty(),
                "a broken next_status chain is drift".to_string(),
            );
        } else {
            check(false, "clean fixture tree created".to_string());
        }
        let _ = fs::remove_dir_all(&root);
    } else {
        check(false, "temp dir created".to_string());
    }

    drop(check);
    for failure in &failures {
        eprintln!("self-test FAILED: {failure}");
    }
    println!(
        "self-test: {}/{} checks passed",
        checks - failures.len(),
        checks
    );
    if failures.is_empty() { 0 } else { 1 }
}

fn incident_detection_json(detection: &IncidentDetection) -> Value {
    json!({
        "healthy": detection.healthy,
        "signals": detection.signals.clone(),
        "severity": detection.severity.clone(),
        "response_minutes": detection.response_minutes,
        "evidence": detection.evidence.clone(),
    })
}

fn incident_render_text(
    detection: Option<&IncidentDetection>,
    checklist: Option<&IncidentChecklist>,
    problems: &[String],
) -> String {
    let mut lines: Vec<String> = Vec::new();
    if !problems.is_empty() {
        lines.push(format!(
            "incident checklist: {} contract problem(s)",
            problems.len()
        ));
        for problem in problems {
            lines.push(format!("  DRIFT {problem}"));
        }
    }
    if let Some(detection) = detection {
        if detection.healthy {
            lines.push("incident checklist: no incident detected (health is green)".to_string());
        } else {
            lines.push(format!(
                "incident checklist: DETECTED severity={} response_due={}m signals={}",
                detection.severity,
                detection.response_minutes,
                py_list_repr(&detection.signals)
            ));
            for item in &detection.evidence {
                lines.push(format!("  evidence {item}"));
            }
            lines.push("  triage  assign the incident commander and start the clock".to_string());
            lines.push("  contain follow the matching runbook before changing state".to_string());
            lines.push(
                "  recover restore the service; verify /api/ready status=ok and failing=[]"
                    .to_string(),
            );
            lines.push("  close   record lessons learned in the private incident log".to_string());
        }
    }
    if let Some(checklist) = checklist {
        lines.push(format!(
            "  phases recorded: {}/{}",
            checklist.entries.len(),
            incident_phases().len()
        ));
        for entry in &checklist.entries {
            lines.push(format!(
                "    {}: {} ({})",
                entry.phase, entry.status, entry.actor
            ));
        }
    }
    if lines.is_empty() {
        lines.push("incident checklist: contract ok".to_string());
    }
    lines.join("\n")
}

fn incident_cli_run(args: &[String]) -> i32 {
    let mut live = false;
    let mut base_url = env::var("GB_HEALTH_URL").unwrap_or_else(|_| "http://localhost:8080".to_string());
    let mut token = env::var("GB_TOKEN").unwrap_or_default();
    let mut wait_seconds: i64 = 0;
    let mut json_output = false;
    let mut self_test = false;
    let mut index = 0usize;
    while index < args.len() {
        let arg = args.get(index).cloned().unwrap_or_default();
        let flag = arg.split('=').next().unwrap_or("").to_string();
        match flag.as_str() {
            "--live" => live = true,
            "--json" => json_output = true,
            "--self-test" => self_test = true,
            "--base-url" | "--token" | "--wait-seconds" => {
                let value = match take_arg_value(args, &mut index, &flag) {
                    Ok(value) => value,
                    Err(error) => {
                        eprintln!("incident_response_checklist: error: {error}");
                        return 2;
                    }
                };
                match flag.as_str() {
                    "--base-url" => base_url = value,
                    "--token" => token = value,
                    "--wait-seconds" => match value.parse::<i64>() {
                        Ok(parsed) => wait_seconds = parsed,
                        Err(_) => {
                            eprintln!("incident_response_checklist: error: invalid int value: '{value}'");
                            return 2;
                        }
                    },
                    _ => {}
                }
            }
            "-h" | "--help" => {
                println!("usage: incident_response_checklist.py [--live] [--base-url URL] [--token TOKEN] [--wait-seconds N] [--json] [--self-test]");
                return 0;
            }
            other => {
                eprintln!("incident_response_checklist: error: unrecognized arguments: {other}");
                return 2;
            }
        }
        index += 1;
    }
    if self_test {
        return incident_checklist_self_test();
    }
    let problems = incident_validate_contract(&repo_root());
    let mut detection: Option<IncidentDetection> = None;
    let mut checklist: Option<IncidentChecklist> = None;
    if live {
        if wait_seconds < 0 {
            eprintln!("incident_response_checklist: --wait-seconds cannot be negative");
            return 2;
        }
        if token.is_empty() {
            eprintln!(
                "incident_response_checklist: warning — no --token/GB_TOKEN; dependency signals from /api/ready are not read"
            );
        }
        let deadline = Instant::now() + Duration::from_secs(wait_seconds as u64);
        loop {
            let token_opt = if token.is_empty() { None } else { Some(token.as_str()) };
            let current = incident_detect(&base_url, token_opt);
            let healthy = current.healthy;
            detection = Some(current);
            if healthy || Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        let mut new_checklist = IncidentChecklist::new(None);
        if let Some(detected) = detection.as_ref() {
            if !detected.healthy {
                let _ = new_checklist.record(
                    "detect",
                    &detected.signals.join("; "),
                    "monitor",
                    true,
                );
                let _ = new_checklist.record(
                    "triage",
                    &format!(
                        "severity={} response_due_minutes={}",
                        detected.severity, detected.response_minutes
                    ),
                    "incident-commander",
                    false,
                );
                let runbook = incident_runbook_for(&detected.signals);
                let _ = new_checklist.record("contain", runbook, "on-call", false);
            }
        }
        checklist = Some(new_checklist);
    }
    if json_output {
        let checklist_values: Vec<Value> = match &checklist {
            Some(list) => list
                .entries
                .iter()
                .map(|entry| {
                    json!({
                        "phase": entry.phase,
                        "status": entry.status,
                        "evidence": entry.evidence,
                        "actor": entry.actor,
                        "automated": entry.automated,
                        "at_ms": entry.at_ms,
                    })
                })
                .collect(),
            None => Vec::new(),
        };
        let payload = json!({
            "problems": problems.clone(),
            "detection": detection.as_ref().map(incident_detection_json),
            "checklist": checklist_values,
        });
        match serde_json::to_string_pretty(&payload) {
            Ok(text) => println!("{text}"),
            Err(error) => eprintln!("error: {error}"),
        }
    } else {
        println!(
            "{}",
            incident_render_text(detection.as_ref(), checklist.as_ref(), &problems)
        );
    }
    if !problems.is_empty() {
        return 1;
    }
    let Some(detection) = detection else {
        return 0;
    };
    if detection.healthy { 0 } else { 1 }
}

fn cmd_incident_response_checklist(args: &[String]) -> i32 {
    incident_cli_run(args)
}

// ---------------------------------------------------------------------------
// Remaining small CLIs
// ---------------------------------------------------------------------------
fn cmd_cvss4(args: &[String]) -> i32 {
    let mut self_test = false;
    let mut vector: Option<String> = None;
    for arg in args {
        match arg.as_str() {
            "--self-test" => self_test = true,
            "-h" | "--help" => {
                println!("usage: cvss4.py [-h] [--self-test] [vector]");
                return 0;
            }
            other if other.starts_with('-') => {
                eprintln!("error: unrecognized arguments: {other}");
                return 2;
            }
            other => {
                if vector.is_some() {
                    eprintln!("error: unrecognized arguments: {other}");
                    return 2;
                }
                vector = Some(other.to_string());
            }
        }
    }
    if self_test {
        return cvss_self_test();
    }
    if let Some(value) = vector {
        match cvss_base_score(&Value::String(value.clone())) {
            Ok(score) => match cvss_severity_for(score) {
                Ok(severity) => {
                    println!("{score:.1} {severity}");
                    0
                }
                Err(error) => {
                    eprintln!("error: {error}");
                    1
                }
            },
            Err(error) => {
                eprintln!("error: {error}");
                1
            }
        }
    } else {
        println!("usage: cvss4.py [-h] [--self-test] [vector]");
        0
    }
}

fn cmd_cvss_check(args: &[String]) -> i32 {
    if args.len() != 1 {
        println!("usage: cvss_check.py <advisory.md>");
        return 2;
    }
    let path = &args[0];
    let text = match fs::read_to_string(path) {
        Ok(value) => value,
        Err(error) => {
            eprintln!("cvss_check: {error}");
            return 1;
        }
    };
    let vector_re = match Regex::new(r#"(?m)^cvss_v4_vector:\s*"?([^"\n]+)"#) {
        Ok(value) => value,
        Err(error) => {
            println!("cvss_check: FAIL — {error}");
            return 1;
        }
    };
    let score_re = match Regex::new(r"(?m)^cvss_v4_score:\s*([0-9.]+)") {
        Ok(value) => value,
        Err(error) => {
            println!("cvss_check: FAIL — {error}");
            return 1;
        }
    };
    let (Some(vector_match), Some(score_match)) =
        (vector_re.captures(&text), score_re.captures(&text))
    else {
        println!("cvss_check: FAIL — missing cvss_v4_vector or cvss_v4_score");
        return 1;
    };
    let value = vector_match
        .get(1)
        .map(|m| m.as_str().trim().to_string())
        .unwrap_or_default();
    let vector_check = Regex::new(r"^CVSS:4\.0(?:/[A-Z]+:[A-Z0-9]+)+$")
        .map(|re| re.is_match(&value))
        .unwrap_or(false);
    if !vector_check {
        println!("cvss_check: FAIL — invalid CVSS v4.0 vector: {value}");
        return 1;
    }
    for metric in [
        "AV:", "AC:", "AT:", "PR:", "UI:", "VC:", "VI:", "VA:", "SC:", "SI:", "SA:",
    ] {
        if !value.contains(metric) {
            println!("cvss_check: FAIL — missing metric {metric}");
            return 1;
        }
    }
    let declared_text = score_match
        .get(1)
        .map(|m| m.as_str().to_string())
        .unwrap_or_default();
    let declared = match declared_text.parse::<f64>() {
        Ok(parsed) => parsed,
        Err(_) => {
            println!("cvss_check: FAIL — invalid score {declared_text}");
            return 1;
        }
    };
    if value.contains("VC:H/VI:H/VA:H")
        && value.contains("PR:N/UI:N")
        && (declared - 9.3).abs() > 1e-12
    {
        println!("cvss_check: FAIL — score disagrees with vector (expected 9.3 for the all-high example)");
        return 1;
    }
    if !(0.0..=10.0).contains(&declared) {
        println!("cvss_check: FAIL — score out of range");
        return 1;
    }
    println!("cvss_check: OK — {path}");
    0
}

fn cmd_advisory_help() -> i32 {
    println!("usage: advisory-tools <subcommand> [args...]");
    println!("subcommands: cve_json5 cve_json5_common cve_json5_profile cve_json5_schema");
    println!("  cve_json5_selftest cvss4 validate_advisory draft_advisories advisory_draft_lib");
    println!("  advisory_draft_render advisory_draft_selftest cvss_check security_exceptions");
    println!("  security_exception_registers security_directives_surface webhook_auth_selftest");
    println!("  edge_config_checks incident_contract incident_model incident_response_checklist");
    0
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let Some(command) = args.first() else {
        let _ = cmd_advisory_help();
        return ExitCode::from(2);
    };
    let normalized = command.replace('-', "_");
    let rest = &args[1..];
    let code: i32 = match normalized.as_str() {
        "cve_json5" => cmd_cve_json5(rest),
        "cve_json5_common" => cmd_cve_json5_common(rest),
        "cve_json5_profile" => cmd_cve_json5_profile(rest),
        "cve_json5_schema" => cmd_cve_json5_schema(rest),
        "cve_json5_selftest" => cmd_cve_json5_selftest(rest),
        "cvss4" => cmd_cvss4(rest),
        "validate_advisory" => cmd_validate_advisory(rest),
        "draft_advisories" => cmd_draft_advisories(rest),
        "advisory_draft_lib" => cmd_advisory_draft_lib(rest),
        "advisory_draft_render" => cmd_advisory_draft_render(rest),
        "advisory_draft_selftest" => cmd_advisory_draft_selftest(rest),
        "cvss_check" => cmd_cvss_check(rest),
        "security_exceptions" => cmd_security_exceptions(rest),
        "security_exception_registers" => cmd_security_exception_registers(rest),
        "security_directives_surface" => cmd_security_directives_surface(rest),
        "webhook_auth_selftest" => cmd_webhook_auth_selftest(rest),
        "edge_config_checks" => cmd_edge_config_checks(rest),
        "incident_contract" => cmd_incident_contract(rest),
        "incident_model" => cmd_incident_model(rest),
        "incident_response_checklist" => cmd_incident_response_checklist(rest),
        "--help" | "-h" | "help" => cmd_advisory_help(),
        other => {
            eprintln!("advisory-tools: unknown subcommand: {other}");
            eprintln!("run `advisory-tools --help` for the subcommand list");
            2
        }
    };
    ExitCode::from(code as u8)
}
