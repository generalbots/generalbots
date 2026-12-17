//! Offline gate for the public status page, incident history and hall of fame
//! (#2721). Port of scripts/check_security_status_pages.py.
//!
//! Failures (all fatal):
//!   * an incident row that is not published, not past embargo or has no fix;
//!   * a row that disagrees with the canonical advisory source, or a published
//!     advisory missing from the incident history;
//!   * a hall-of-fame entry without recorded opt-in, or carrying private data;
//!   * a status/hall-of-fame page whose table disagrees with the incident index,
//!     whose i18n keys are missing from any locale, or which dropped the site
//!     navigation (bulletin, status, hall of fame, reporting contact);
//!   * an email (other than the public security mailbox), internal IP or token
//!     shaped string in any published file.
//!
//! Usage: check-security-status-pages [--self-test]
//! Exit codes: 0 clean, 1 policy failure, 2 usage/IO error.

use regex::Regex;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

const LOCALES: [&str; 10] = [
    "pt-BR", "en", "es", "fr", "de", "it", "ru", "ja", "ko", "zh-CN",
];
const PUBLIC_MAILBOX: &str = "security@generalbots.org";
const USAGE: &str = "Usage: check-security-status-pages [-h] [--self-test]";

type Catalog = BTreeMap<String, Value>;

struct Patterns {
    rating: Regex,
    date: Regex,
    advisory_id: Regex,
    ipv4: Regex,
    email: Regex,
    token: Regex,
    i18n_attr: Regex,
    tbody: Regex,
    tr: Regex,
    td: Regex,
    tags: Regex,
}

impl Patterns {
    fn new() -> Result<Self, regex::Error> {
        Ok(Self {
            rating: Regex::new(r"^(critical|high|medium|low|info)$")?,
            date: Regex::new(r"^\d{4}-\d{2}-\d{2}$")?,
            advisory_id: Regex::new(r"^GBSA-\d{4}-\d{4}$")?,
            ipv4: Regex::new(r"\b(?:\d{1,3}\.){3}\d{1,3}\b")?,
            email: Regex::new(r"\b[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}\b")?,
            token: Regex::new(
                r"(?:VAULT_TOKEN\s*=|ghp_[A-Za-z0-9]|github_pat_|AKIA[0-9A-Z]{16}|lv-[A-Za-z0-9_-]{10,}|-----BEGIN [A-Z ]*PRIVATE KEY-----|Bearer\s+[A-Za-z0-9._-]{12,})",
            )?,
            i18n_attr: Regex::new(r#"data-i18n(?:-aria-label|-title|-placeholder)?="([^"]+)""#)?,
            tbody: Regex::new(r"(?s)<tbody>(.*?)</tbody>")?,
            tr: Regex::new(r"(?s)<tr>(.*?)</tr>")?,
            td: Regex::new(r"(?s)<td[^>]*>(.*?)</td>")?,
            tags: Regex::new(r"<[^>]+>")?,
        })
    }
}

struct Gate {
    errors: Vec<String>,
    checks: usize,
}

impl Gate {
    fn new() -> Self {
        Self {
            errors: Vec::new(),
            checks: 0,
        }
    }

    fn check(&mut self, condition: bool, message: String) {
        self.checks += 1;
        if !condition {
            self.errors.push(message);
        }
    }

    fn load_json(&mut self, path: &Path) -> Value {
        let parsed: Result<Value, String> = fs::read_to_string(path)
            .map_err(|error| error.to_string())
            .and_then(|text| {
                serde_json::from_str::<Value>(&text).map_err(|error| error.to_string())
            });
        match parsed {
            Ok(value) => value,
            Err(error) => {
                self.check(
                    false,
                    format!("{}: cannot parse JSON ({error})", path_name(path)),
                );
                Value::Object(Map::new())
            }
        }
    }
}

fn path_name(path: &Path) -> String {
    match path.file_name() {
        Some(name) => name.to_string_lossy().into_owned(),
        None => path.to_string_lossy().into_owned(),
    }
}

fn py_repr(value: &str) -> String {
    let quote = if value.contains('\'') && !value.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut out = String::new();
    out.push(quote);
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c if c.is_control() => out.push_str(&format!("\\x{:02x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push(quote);
    out
}

fn py_repr_value(value: &Value) -> String {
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
        Value::String(text) => py_repr(text),
        Value::Array(items) => format!(
            "[{}]",
            items
                .iter()
                .map(py_repr_value)
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Value::Object(map) => format!(
            "{{{}}}",
            map.iter()
                .map(|(key, item)| format!("{}: {}", py_repr(key), py_repr_value(item)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

fn py_str_value(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        _ => py_repr_value(value),
    }
}

fn py_truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::Number(number) => number.as_f64().map(|item| item != 0.0).unwrap_or(true),
        Value::String(text) => !text.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Object(map) => !map.is_empty(),
    }
}

fn py_list(items: &[String]) -> String {
    let rendered: Vec<String> = items.iter().map(|item| py_repr(item)).collect();
    format!("[{}]", rendered.join(", "))
}

fn value_str_or(map: &Map<String, Value>, key: &str, default: &str) -> String {
    match map.get(key) {
        Some(value) => py_str_value(value),
        None => default.to_string(),
    }
}

fn py_opt<'a>(map: &'a Map<String, Value>, key: &str) -> Option<&'a Value> {
    match map.get(key) {
        None | Some(Value::Null) => None,
        Some(value) => Some(value),
    }
}

fn opt_eq(left: Option<&Value>, right: Option<&Value>) -> bool {
    match (left, right) {
        (None, None) => true,
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

fn fullmatch(pattern: &Regex, value: &str) -> bool {
    match pattern.find(value) {
        Some(found) => found.start() == 0 && found.end() == value.len(),
        None => false,
    }
}

fn named_entity(name: &str) -> Option<&'static str> {
    Some(match name {
        "amp" => "&",
        "lt" => "<",
        "gt" => ">",
        "quot" => "\"",
        "apos" => "'",
        "nbsp" => "\u{a0}",
        "shy" => "\u{ad}",
        "ensp" => "\u{2002}",
        "emsp" => "\u{2003}",
        "thinsp" => "\u{2009}",
        "zwnj" => "\u{200c}",
        "zwj" => "\u{200d}",
        "copy" => "\u{a9}",
        "reg" => "\u{ae}",
        "trade" => "\u{2122}",
        "hellip" => "\u{2026}",
        "mdash" => "\u{2014}",
        "ndash" => "\u{2013}",
        "lsquo" => "\u{2018}",
        "rsquo" => "\u{2019}",
        "ldquo" => "\u{201c}",
        "rdquo" => "\u{201d}",
        "laquo" => "\u{ab}",
        "raquo" => "\u{bb}",
        "middot" => "\u{b7}",
        "bull" => "\u{2022}",
        "times" => "\u{d7}",
        "divide" => "\u{f7}",
        "deg" => "\u{b0}",
        "euro" => "\u{20ac}",
        "pound" => "\u{a3}",
        "yen" => "\u{a5}",
        "cent" => "\u{a2}",
        "sect" => "\u{a7}",
        "para" => "\u{b6}",
        "rarr" => "\u{2192}",
        "larr" => "\u{2190}",
        "uarr" => "\u{2191}",
        "darr" => "\u{2193}",
        "harr" => "\u{2194}",
        "not" => "\u{ac}",
        "plusmn" => "\u{b1}",
        "sup2" => "\u{b2}",
        "sup3" => "\u{b3}",
        "frac12" => "\u{bd}",
        _ => return None,
    })
}

fn numeric_char(code: u32) -> char {
    match char::from_u32(code) {
        Some(ch) if code != 0 && !(0x80..=0x9f).contains(&code) => ch,
        _ => '\u{fffd}',
    }
}

fn try_entity(input: &str, start: usize) -> Option<(String, usize)> {
    let bytes = input.as_bytes();
    if bytes.get(start) != Some(&b'#') {
        return None;
    }
    let mut pos = start + 1;
    let hex = matches!(bytes.get(pos), Some(&b'x') | Some(&b'X'));
    if hex {
        pos += 1;
    }
    let digits_start = pos;
    while pos < bytes.len() {
        let ok = if hex {
            bytes[pos].is_ascii_hexdigit()
        } else {
            bytes[pos].is_ascii_digit()
        };
        if !ok {
            break;
        }
        pos += 1;
    }
    if pos == digits_start {
        return None;
    }
    let digits = &input[digits_start..pos];
    let base = if hex { 16 } else { 10 };
    if matches!(bytes.get(pos), Some(&b';')) {
        pos += 1;
    }
    match u32::from_str_radix(digits, base) {
        Ok(code) => Some((numeric_char(code).to_string(), pos)),
        Err(_) => None,
    }
}

fn html_unescape(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] != b'&' {
            match input[i..].chars().next() {
                Some(ch) => {
                    out.push(ch);
                    i += ch.len_utf8();
                }
                None => break,
            }
            continue;
        }
        if let Some((decoded, next)) = try_entity(input, i + 1) {
            out.push_str(&decoded);
            i = next;
            continue;
        }
        let mut pos = i + 1;
        while pos < bytes.len() && bytes[pos].is_ascii_alphanumeric() {
            pos += 1;
        }
        let name = &input[i + 1..pos];
        let had_semi = matches!(bytes.get(pos), Some(&b';'));
        let legacy = matches!(name, "amp" | "lt" | "gt" | "quot" | "nbsp");
        if let Some(replacement) = named_entity(name) {
            if had_semi || legacy {
                out.push_str(replacement);
                i = if had_semi { pos + 1 } else { pos };
                continue;
            }
        }
        out.push('&');
        i += 1;
    }
    out
}

fn text_of(fragment: &str, tags: &Regex) -> String {
    let stripped = tags.replace_all(fragment, "");
    html_unescape(&stripped).trim().to_string()
}

fn page_rows(page: &str, patterns: &Patterns) -> Vec<Vec<String>> {
    let body = match patterns.tbody.captures(page) {
        Some(captures) => match captures.get(1) {
            Some(found) => found.as_str().to_string(),
            None => return Vec::new(),
        },
        None => return Vec::new(),
    };
    let mut rows = Vec::new();
    for row_caps in patterns.tr.captures_iter(&body) {
        let row = match row_caps.get(1) {
            Some(found) => found.as_str(),
            None => continue,
        };
        let cells: Vec<String> = patterns
            .td
            .captures_iter(row)
            .filter_map(|captures| {
                captures
                    .get(1)
                    .map(|cell| text_of(cell.as_str(), &patterns.tags))
            })
            .collect();
        rows.push(cells);
    }
    rows
}

fn privacy_scan(gate: &mut Gate, label: &str, value: &str, patterns: &Patterns) {
    gate.check(
        !patterns.ipv4.is_match(value),
        format!("{label}: internal IP shaped string"),
    );
    gate.check(
        !patterns.token.is_match(value),
        format!("{label}: token shaped string"),
    );
    for found in patterns.email.find_iter(value) {
        let address = found.as_str();
        gate.check(
            address.to_lowercase() == PUBLIC_MAILBOX,
            format!("{label}: private email address published ({address})"),
        );
    }
}

fn severity_pt(severity: &str) -> Option<&'static str> {
    Some(match severity {
        "critical" => "Crítica",
        "high" => "Alta",
        "medium" => "Média",
        "low" => "Baixa",
        "info" => "Informação",
        _ => return None,
    })
}

fn check_incidents(
    gate: &mut Gate,
    incidents: &Map<String, Value>,
    advisories: &Map<String, Value>,
    patterns: &Patterns,
) {
    gate.check(
        matches!(incidents.get("schema"), Some(Value::String(schema)) if schema.as_str() == "generalbots.security.incident-index/1.0"),
        "incident index: unexpected schema version".to_string(),
    );
    gate.check(
        matches!(incidents.get("incidents"), Some(Value::Array(_))),
        "incident index: 'incidents' must be a list".to_string(),
    );
    let rows = match incidents.get("incidents") {
        Some(Value::Array(items)) => items,
        _ => return,
    };

    gate.check(
        matches!(advisories.get("advisories"), Some(Value::Array(_))),
        "advisory source: 'advisories' must be a list".to_string(),
    );
    let source = match advisories.get("advisories") {
        Some(Value::Array(items)) => items,
        _ => return,
    };
    let mut by_id: Vec<(Value, &Map<String, Value>)> = Vec::new();
    for item in source {
        if let Value::Object(record) = item {
            let key = match record.get("id") {
                Some(value) => value.clone(),
                None => Value::Null,
            };
            match by_id.iter().position(|entry| entry.0 == key) {
                Some(index) => by_id[index].1 = record,
                None => by_id.push((key, record)),
            }
        }
    }
    let mut seen: BTreeSet<String> = BTreeSet::new();

    for row_value in rows {
        let row = match row_value {
            Value::Object(map) => map,
            _ => {
                gate.check(false, "incident index: row is not an object".to_string());
                continue;
            }
        };
        let rid = value_str_or(row, "advisory", "");
        let label = if rid.is_empty() {
            "incident <missing id>".to_string()
        } else {
            format!("incident {rid}")
        };
        gate.check(
            fullmatch(&patterns.advisory_id, &rid),
            format!("{label}: invalid advisory id"),
        );
        let duplicate = seen.contains(&rid);
        gate.check(!duplicate, format!("{label}: duplicate row"));
        seen.insert(rid.clone());
        gate.check(
            matches!(row.get("status"), Some(Value::String(value)) if value.as_str() == "resolved"),
            format!("{label}: status must be resolved"),
        );
        gate.check(
            matches!(row.get("embargo"), Some(Value::String(value)) if value.as_str() == "ended"),
            format!("{label}: embargo has not ended"),
        );
        let has_fix = row.get("fixed_version").map(py_truthy).unwrap_or(false);
        gate.check(has_fix, format!("{label}: no fixed version"));
        let date_text = value_str_or(row, "date", "");
        gate.check(
            fullmatch(&patterns.date, &date_text),
            format!("{label}: invalid date"),
        );
        let severity_text = value_str_or(row, "severity", "");
        gate.check(
            fullmatch(&patterns.rating, &severity_text),
            format!("{label}: invalid severity"),
        );
        gate.check(
            matches!(row.get("affected_versions"), Some(Value::Array(items)) if !items.is_empty()),
            format!("{label}: affected versions missing"),
        );
        let url_text = value_str_or(row, "advisory_url", "");
        gate.check(
            url_text.starts_with("https://generalbots.org/security/advisories/"),
            format!("{label}: advisory URL must be the canonical HTTPS page"),
        );
        for key in [
            "advisory",
            "date",
            "severity",
            "product",
            "component",
            "affected_versions",
            "fixed_version",
            "status",
            "embargo",
        ] {
            gate.check(
                row.contains_key(key),
                format!("{label}: missing field {key}"),
            );
        }

        let original = by_id.iter().find_map(|entry| match &entry.0 {
            Value::String(value) if value.as_str() == rid.as_str() => Some(entry.1),
            _ => None,
        });
        gate.check(
            original.is_some(),
            format!("{label}: no canonical advisory with this id"),
        );
        let Some(original) = original else {
            continue;
        };
        gate.check(
            opt_eq(py_opt(original, "published"), py_opt(row, "date")),
            format!("{label}: date differs from canonical advisory"),
        );
        gate.check(
            opt_eq(py_opt(original, "severity"), py_opt(row, "severity")),
            format!("{label}: severity differs from canonical advisory"),
        );
        gate.check(
            opt_eq(py_opt(original, "product"), py_opt(row, "product")),
            format!("{label}: product differs from canonical advisory"),
        );
        gate.check(
            opt_eq(py_opt(original, "component"), py_opt(row, "component")),
            format!("{label}: component differs from canonical advisory"),
        );
        let mut ranges: Vec<Value> = Vec::new();
        if let Some(Value::Array(items)) = original.get("affected_versions") {
            for item in items {
                if let Value::Object(entry) = item {
                    ranges.push(match entry.get("range") {
                        Some(value) => value.clone(),
                        None => Value::Null,
                    });
                }
            }
        }
        let mut expected_ranges: Vec<Value> = Vec::new();
        match row.get("affected_versions") {
            Some(Value::Array(items)) => expected_ranges.extend(items.iter().cloned()),
            Some(Value::String(text)) => expected_ranges.extend(
                text.chars()
                    .map(|ch| Value::String(ch.to_string())),
            ),
            Some(Value::Object(map)) => expected_ranges
                .extend(map.keys().cloned().map(Value::String)),
            _ => {}
        }
        gate.check(
            ranges == expected_ranges,
            format!("{label}: affected ranges differ from canonical advisory"),
        );
        if let Some(Value::Object(remediation)) = original.get("remediation") {
            gate.check(
                opt_eq(
                    py_opt(remediation, "recommended_version"),
                    py_opt(row, "fixed_version"),
                ),
                format!("{label}: fixed version differs from canonical advisory"),
            );
        }
        let row_text = py_str_value(&Value::Object(row.clone())).to_lowercase();
        gate.check(
            !row_text.contains("exploit") && !row_text.contains("poc"),
            format!("{label}: exploit detail must not be in the public index"),
        );
    }

    for (aid, _) in &by_id {
        let present = match aid {
            Value::String(value) => seen.contains(value.as_str()),
            _ => false,
        };
        gate.check(
            present,
            format!(
                "advisory {}: published advisory missing from incident history",
                py_str_value(aid)
            ),
        );
    }
}

fn check_hall(gate: &mut Gate, hall: &Map<String, Value>, patterns: &Patterns) {
    gate.check(
        matches!(hall.get("entries"), Some(Value::Array(_))),
        "hall of fame: 'entries' must be a list".to_string(),
    );
    let incentive = value_str_or(hall, "incentive", "").to_lowercase();
    gate.check(
        incentive.contains('0') && incentive.contains("bounty"),
        "hall of fame: must state no bounty and reward budget 0".to_string(),
    );
    let entries = match hall.get("entries") {
        Some(Value::Array(items)) => items,
        _ => return,
    };
    for entry in entries {
        let record = match entry {
            Value::Object(map) => map,
            _ => {
                gate.check(false, "hall of fame: entry is not an object".to_string());
                continue;
            }
        };
        let handle = value_str_or(record, "handle", "<anonymous>");
        let label = format!("hall entry {handle}");
        gate.check(
            matches!(record.get("opt_in"), Some(Value::Bool(true))),
            format!("{label}: missing recorded opt-in"),
        );
        let has_handle = record.get("handle").map(py_truthy).unwrap_or(false);
        let advisory = value_str_or(record, "advisory", "");
        gate.check(
            has_handle && fullmatch(&patterns.advisory_id, &advisory),
            format!("{label}: handle or advisory id invalid"),
        );
        let date = value_str_or(record, "date", "");
        gate.check(
            fullmatch(&patterns.date, &date),
            format!("{label}: invalid date"),
        );
        gate.check(
            matches!(record.get("role"), Some(Value::String(role)) if role.as_str() == "reporter" || role.as_str() == "researcher" || role.as_str() == "internal"),
            format!("{label}: invalid role"),
        );
        for private in [
            "email", "mail", "ip", "phone", "token", "secret", "address",
        ] {
            gate.check(
                !record.contains_key(private),
                format!("{label}: private field '{private}' must not be published"),
            );
        }
        let serialized = match serde_json::to_string(entry) {
            Ok(text) => text,
            Err(_) => String::new(),
        };
        privacy_scan(gate, &label, &serialized, patterns);
    }
}

fn key_diff_message(
    locale: &str,
    keys: &BTreeSet<String>,
    reference: &BTreeSet<String>,
) -> Option<String> {
    if keys == reference {
        return None;
    }
    let missing: Vec<String> = reference.difference(keys).cloned().collect();
    let extra: Vec<String> = keys.difference(reference).cloned().collect();
    Some(format!(
        "{locale}.json key set differs from pt-BR: missing={} extra={} (count {} vs {})",
        py_list(&missing),
        py_list(&extra),
        keys.len(),
        reference.len()
    ))
}

fn check_catalogs(gate: &mut Gate, root: &Path) -> Vec<(String, Catalog)> {
    let lang_dir = root.join("security").join("pages").join("lang");
    let mut catalogs: Vec<(String, Catalog)> = Vec::new();
    for locale in LOCALES {
        let path = lang_dir.join(format!("{locale}.json"));
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) => {
                gate.check(
                    false,
                    format!("{locale}.json: missing or unreadable ({error})"),
                );
                continue;
            }
        };
        let data = match serde_json::from_str::<Value>(&text) {
            Ok(value) => value,
            Err(error) => {
                gate.check(
                    false,
                    format!("{locale}.json: cannot parse ({error})"),
                );
                continue;
            }
        };
        let flat = match &data {
            Value::Object(map) => map.values().all(|value| value.is_string()),
            _ => false,
        };
        gate.check(
            flat,
            format!("{locale}.json: expected a flat string map"),
        );
        if let Value::Object(map) = data {
            let mut catalog: Catalog = BTreeMap::new();
            for (key, value) in map {
                catalog.insert(key, value);
            }
            catalogs.push((locale.to_string(), catalog));
        }
    }
    if !catalogs.is_empty() {
        let reference: BTreeSet<String> = catalogs
            .iter()
            .find(|(locale, _)| locale.as_str() == "pt-BR")
            .or_else(|| catalogs.first())
            .map(|(_, catalog)| catalog.keys().cloned().collect())
            .unwrap_or_default();
        for (locale, catalog) in &catalogs {
            let keys: BTreeSet<String> = catalog.keys().cloned().collect();
            match key_diff_message(locale, &keys, &reference) {
                Some(message) => gate.check(false, message),
                None => gate.check(true, format!("{locale}.json key set matches pt-BR")),
            }
        }
    }
    catalogs
}

fn catalog_for<'a>(catalogs: &'a [(String, Catalog)], locale: &str) -> Option<&'a Catalog> {
    catalogs
        .iter()
        .find(|(name, _)| name.as_str() == locale)
        .map(|(_, catalog)| catalog)
}

fn check_page(
    gate: &mut Gate,
    path: &Path,
    incidents: &Map<String, Value>,
    is_status: bool,
    catalogs: &[(String, Catalog)],
    patterns: &Patterns,
) {
    let page = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) => {
            gate.check(
                false,
                format!("{}: cannot read ({error})", path_name(path)),
            );
            return;
        }
    };
    let label = path_name(path);
    gate.check(
        page.matches("<h1").count() == 1,
        format!("{label}: expected exactly one h1"),
    );
    gate.check(
        page.contains("lang=\"pt-BR\""),
        format!("{label}: lang must default to pt-BR"),
    );
    gate.check(
        page.contains("class=\"skip-link\"") && page.contains("href=\"#main\""),
        format!("{label}: skip link missing"),
    );
    gate.check(
        page.contains("id=\"main\"") && page.contains("tabindex"),
        format!("{label}: main#main not focusable"),
    );
    gate.check(
        page.contains("data-i18n-loader") && page.contains("i18n.js"),
        format!("{label}: shared catalogue loader missing"),
    );
    gate.check(
        page.contains("data-authoritative-locale=\"pt-BR\""),
        format!("{label}: authoritative locale marker missing"),
    );
    gate.check(
        page.contains("data-i18n=\"authoritative-note\""),
        format!("{label}: authoritative note missing"),
    );
    gate.check(
        page.contains(format!("mailto:{PUBLIC_MAILBOX}").as_str()),
        format!("{label}: reporting contact missing"),
    );
    let expected_links: &[&str] = match label.as_str() {
        "status.html" => &["hall-of-fame.html"],
        "hall-of-fame.html" => &["status.html"],
        _ => &[],
    };
    for href in expected_links {
        gate.check(
            page.contains(format!("href=\"{href}\"").as_str()),
            format!("{label}: missing link {href}"),
        );
    }
    gate.check(
        page.contains("href=\"./\""),
        format!("{label}: link back to the bulletin missing"),
    );
    for locale in LOCALES {
        gate.check(
            page.contains(format!("data-locale=\"{locale}\"").as_str()),
            format!("{label}: switcher lacks {locale}"),
        );
    }
    gate.check(
        !page.contains("[key]"),
        format!("{label}: unresolved [key] placeholder"),
    );
    privacy_scan(gate, &label, &page, patterns);

    let mut used: BTreeSet<String> = BTreeSet::new();
    for captures in patterns.i18n_attr.captures_iter(&page) {
        if let Some(key) = captures.get(1) {
            used.insert(key.as_str().to_string());
        }
    }
    for (locale, catalog) in catalogs {
        let missing: Vec<String> = used
            .iter()
            .filter(|key| !catalog.contains_key(*key))
            .cloned()
            .collect();
        gate.check(
            missing.is_empty(),
            format!(
                "{label}: {locale}.json missing keys {}",
                py_list(&missing)
            ),
        );
    }
    for (_, catalog) in catalogs {
        for value in catalog.values() {
            let text = py_str_value(value);
            let emails: Vec<String> = patterns
                .email
                .find_iter(&text)
                .map(|found| found.as_str().to_lowercase())
                .collect();
            let email_ok =
                emails.is_empty() || emails.iter().all(|item| item.as_str() == PUBLIC_MAILBOX);
            gate.check(
                email_ok,
                format!("{label} catalogue: private email address"),
            );
            let clean = !patterns.ipv4.is_match(&text) && !patterns.token.is_match(&text);
            gate.check(
                clean,
                format!("{label} catalogue: IP/token shaped string"),
            );
        }
    }

    if is_status {
        gate.check(
            page.contains("CTIR Gov") && page.contains("CERT.br"),
            format!("{label}: escalation contacts missing"),
        );
        gate.check(
            page.to_lowercase().contains("embargo"),
            format!("{label}: embargo note missing"),
        );
        gate.check(
            page.contains("EXEMPLO"),
            format!("{label}: example badge missing"),
        );
        let en_badge = catalog_for(catalogs, "en")
            .and_then(|catalog| catalog.get("status-example-badge"))
            .map(py_str_value)
            .unwrap_or_default();
        gate.check(
            en_badge.contains("EXAMPLE"),
            format!("{label}: EN example badge missing"),
        );
        let rows = page_rows(&page, patterns);
        let expected: &[Value] = match incidents.get("incidents") {
            Some(Value::Array(items)) => items.as_slice(),
            _ => &[],
        };
        gate.check(
            rows.len() == expected.len(),
            format!(
                "{label}: {} rows but {} incident records",
                rows.len(),
                expected.len()
            ),
        );
        for (row, record) in rows.iter().zip(expected.iter()) {
            let empty = Map::new();
            let record_map = match record {
                Value::Object(map) => map,
                _ => &empty,
            };
            let rid = value_str_or(record_map, "advisory", "");
            gate.check(
                row.len() == 3,
                format!("{label}: row for {rid} has {} cells, expected 3", row.len()),
            );
            if row.len() != 3 {
                continue;
            }
            gate.check(
                row[0].contains(rid.as_str()),
                format!("{label}: row advisory id mismatch ({rid})"),
            );
            let date = value_str_or(record_map, "date", "None");
            gate.check(
                row[1].contains(date.as_str()),
                format!("{label}: row date mismatch ({rid})"),
            );
            let severity = match record_map.get("severity") {
                Some(value) => py_str_value(value),
                None => "None".to_string(),
            };
            let severity_ok = match severity_pt(&severity) {
                Some(translated) => row[1].contains(translated),
                None => false,
            };
            gate.check(
                severity_ok,
                format!("{label}: row severity mismatch ({rid})"),
            );
            let product = value_str_or(record_map, "product", "None");
            let component = value_str_or(record_map, "component", "None");
            gate.check(
                row[1].contains(product.as_str()) && row[1].contains(component.as_str()),
                format!("{label}: row product mismatch ({rid})"),
            );
            if let Some(versions) = record_map.get("affected_versions") {
                match versions {
                    Value::Array(items) => {
                        for version in items {
                            let text = py_str_value(version);
                            gate.check(
                                row[2].contains(text.as_str()),
                                format!("{label}: affected range mismatch ({rid})"),
                            );
                        }
                    }
                    Value::String(text) => {
                        for ch in text.chars() {
                            gate.check(
                                row[2].contains(ch),
                                format!("{label}: affected range mismatch ({rid})"),
                            );
                        }
                    }
                    Value::Object(map) => {
                        for key in map.keys() {
                            gate.check(
                                row[2].contains(key.as_str()),
                                format!("{label}: affected range mismatch ({rid})"),
                            );
                        }
                    }
                    _ => {}
                }
            }
            let fixed = value_str_or(record_map, "fixed_version", "None");
            gate.check(
                row[2].contains(fixed.as_str()),
                format!("{label}: fixed version mismatch ({rid})"),
            );
        }
    } else {
        gate.check(
            page.contains("recompensas") && page.contains('0'),
            format!("{label}: no-bounty notice missing"),
        );
        let hof_notice = catalog_for(catalogs, "en")
            .and_then(|catalog| catalog.get("hof-no-rewards"))
            .map(py_str_value)
            .unwrap_or_default();
        gate.check(
            hof_notice.to_lowercase().contains("bounty") && hof_notice.contains('0'),
            format!("{label}: EN no-bounty notice missing"),
        );
        gate.check(
            page.contains("opt-in"),
            format!("{label}: opt-in notice missing"),
        );
        gate.check(
            page.contains("remo"),
            format!("{label}: removal process missing"),
        );
        gate.check(
            page.contains("hall-of-fame.json"),
            format!("{label}: registry link missing"),
        );
        gate.check(
            page.contains(format!("mailto:{PUBLIC_MAILBOX}").as_str()),
            format!("{label}: public removal contact missing"),
        );
    }
}

fn check_bulletin(gate: &mut Gate, root: &Path, catalogs: &[(String, Catalog)]) {
    let bulletin = root
        .join("security")
        .join("pages")
        .join("security")
        .join("index.html");
    let page = match fs::read_to_string(&bulletin) {
        Ok(text) => text,
        Err(error) => {
            gate.check(
                false,
                format!("{}: cannot read ({error})", path_name(&bulletin)),
            );
            return;
        }
    };
    let name = path_name(&bulletin);
    for href in ["status.html", "hall-of-fame.html"] {
        gate.check(
            page.contains(format!("href=\"{href}\"").as_str()),
            format!("{name}: missing link {href}"),
        );
    }
    for key in ["status-nav-title", "hof-nav-title"] {
        gate.check(
            page.contains(format!("data-i18n=\"{key}\"").as_str()),
            format!("{name}: missing {key} link"),
        );
        for (locale, catalog) in catalogs {
            gate.check(
                catalog.contains_key(key),
                format!("{name}: {locale}.json missing {key}"),
            );
        }
    }
}

fn self_test() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let patterns = Patterns::new()?;
    let mut ok = true;
    if text_of("<b>&gt;= 1</b> &amp; &lt; 2", &patterns.tags) != ">= 1 & < 2" {
        ok = false;
    }
    let rows = page_rows(
        "<tbody><tr><td><a href=\"x\">GBSA-2026-0001</a></td><td>a &amp; b</td><td>&gt;= 1</td></tr></tbody>",
        &patterns,
    );
    match rows.as_slice() {
        [row] if row.len() == 3 => {
            if row[0] != "GBSA-2026-0001" || row[1] != "a & b" || row[2] != ">= 1" {
                ok = false;
            }
        }
        _ => ok = false,
    }
    let mut gate = Gate::new();
    privacy_scan(&mut gate, "self", "host 10.0.0.7", &patterns);
    privacy_scan(
        &mut gate,
        "self",
        "mail reporter@example.org",
        &patterns,
    );
    privacy_scan(
        &mut gate,
        "self",
        "Bearer abcdefghijklmnop",
        &patterns,
    );
    if gate.errors.len() < 3 {
        ok = false;
    }
    let mut clean = Gate::new();
    privacy_scan(
        &mut clean,
        "self",
        "mail security@generalbots.org",
        &patterns,
    );
    if !clean.errors.is_empty() {
        ok = false;
    }
    if !fullmatch(&patterns.advisory_id, "GBSA-2026-0001")
        || fullmatch(&patterns.advisory_id, "GBSA-2026-0001x")
        || !fullmatch(&patterns.date, "2026-11-20")
    {
        ok = false;
    }
    let mut reference_keys = BTreeSet::new();
    reference_keys.insert("alpha".to_string());
    reference_keys.insert("beta".to_string());
    let mut drifted_keys = BTreeSet::new();
    drifted_keys.insert("alpha".to_string());
    drifted_keys.insert("gamma".to_string());
    match key_diff_message("it", &drifted_keys, &reference_keys) {
        Some(message)
            if message.contains("it.json key set differs from pt-BR")
                && message.contains("missing=['beta']")
                && message.contains("extra=['gamma']")
                && message.contains("count 2 vs 2") => {}
        _ => ok = false,
    }
    if key_diff_message("it", &reference_keys, &reference_keys).is_some() {
        ok = false;
    }
    if ok {
        println!("self-test: OK");
        Ok(ExitCode::SUCCESS)
    } else {
        eprintln!("self-test: FAIL");
        Ok(ExitCode::from(1))
    }
}

fn run() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().skip(1).collect();
    let mut self_test_flag = false;
    for arg in &args {
        match arg.as_str() {
            "--self-test" => self_test_flag = true,
            "-h" | "--help" => {
                println!("{USAGE}");
                println!();
                println!(
                    "Offline gate for the public status page, incident history and hall of fame (#2721)."
                );
                println!("Exit codes: 0 clean, 1 policy failure, 2 usage/IO error.");
                return Ok(ExitCode::SUCCESS);
            }
            other => {
                eprintln!("{USAGE}");
                eprintln!("check-security-status-pages: error: unrecognized arguments: {other}");
                return Ok(ExitCode::from(2));
            }
        }
    }
    if self_test_flag {
        return self_test();
    }

    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let patterns = Patterns::new()?;
    let mut gate = Gate::new();
    let incidents = gate.load_json(&root.join("security/incidents/index.json"));
    let advisories =
        gate.load_json(&root.join("botlib/src/security/advisory/data/advisories.json"));
    let hall = gate.load_json(&root.join("security/pages/security/hall-of-fame.json"));
    let (Some(incidents_map), Some(advisories_map), Some(hall_map)) = (
        incidents.as_object(),
        advisories.as_object(),
        hall.as_object(),
    ) else {
        println!("ERROR: a required JSON document is missing or malformed");
        return Ok(ExitCode::from(2));
    };
    let catalogs = check_catalogs(&mut gate, &root);
    check_incidents(&mut gate, incidents_map, advisories_map, &patterns);
    check_hall(&mut gate, hall_map, &patterns);
    check_page(
        &mut gate,
        &root.join("security/pages/security/status.html"),
        incidents_map,
        true,
        &catalogs,
        &patterns,
    );
    check_page(
        &mut gate,
        &root.join("security/pages/security/hall-of-fame.html"),
        incidents_map,
        false,
        &catalogs,
        &patterns,
    );
    check_bulletin(&mut gate, &root, &catalogs);

    if !gate.errors.is_empty() {
        println!("FAIL: {} of {} checks failed", gate.errors.len(), gate.checks);
        for error in &gate.errors {
            println!("  - {error}");
        }
        Ok(ExitCode::from(1))
    } else {
        println!(
            "PASS: {} checks green ({} catalogues, incident history, status page, hall of fame, bulletin links)",
            gate.checks,
            catalogs.len()
        );
        Ok(ExitCode::SUCCESS)
    }
}

#[cfg(test)]
mod catalog_tests {
    use super::*;
    use std::env;
    use std::fs;
    use std::path::Path;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_root(tag: &str) -> std::path::PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        env::temp_dir().join(format!(
            "check-security-status-pages-{tag}-{}-{stamp}",
            std::process::id()
        ))
    }

    fn write_catalog(root: &Path, locale: &str, body: &str) -> std::io::Result<()> {
        let dir = root.join("security").join("pages").join("lang");
        fs::create_dir_all(&dir)?;
        fs::write(dir.join(format!("{locale}.json")), body)
    }

    #[test]
    fn reports_missing_catalogues_with_locale_names() {
        let root = temp_root("missing");
        let _ = fs::remove_dir_all(&root);
        let mut gate = Gate::new();
        let catalogs = check_catalogs(&mut gate, &root);
        assert!(catalogs.is_empty());
        assert!(gate
            .errors
            .iter()
            .any(|error| error.contains("pt-BR.json: missing or unreadable")));
        assert!(gate
            .errors
            .iter()
            .any(|error| error.contains("it.json: missing or unreadable")));
        assert!(gate
            .errors
            .iter()
            .any(|error| error.contains("ru.json: missing or unreadable")));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn reports_missing_and_extra_keys_by_name() {
        let root = temp_root("diff");
        let _ = fs::remove_dir_all(&root);
        let mut gate = Gate::new();
        for locale in LOCALES {
            let body = if locale == "it" {
                "{\"alpha\":\"uno\",\"gamma\":\"tre\"}"
            } else {
                "{\"alpha\":\"um\",\"beta\":\"dois\"}"
            };
            let _ = write_catalog(&root, locale, body);
        }
        let catalogs = check_catalogs(&mut gate, &root);
        assert_eq!(catalogs.len(), LOCALES.len());
        assert!(gate.errors.iter().any(|error| {
            error.contains("it.json key set differs from pt-BR")
                && error.contains("missing=['beta']")
                && error.contains("extra=['gamma']")
        }));
        let _ = fs::remove_dir_all(&root);
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("check-security-status-pages: {error}");
            ExitCode::from(2)
        }
    }
}
