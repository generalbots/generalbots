//! Port of scripts/check_recovered_content.py (#3737).
//!
//! Fail-closed recovery metadata checks for Office, Project and Mail. Exit
//! codes: 0 pass, 1 a missing or changed field, 2 unreadable/invalid input.

use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::path::Path;

const SCHEMA: &str = "generalbots.recovery-content/1.0";
const KINDS: [&str; 5] = ["docs", "sheet", "slides", "project", "mail"];
const CLASSIFICATIONS: [&str; 4] = ["public", "internal", "confidential", "restricted"];
const SURFACES: [&str; 2] = ["restored", "export"];
const FLAGS: [&str; 3] = ["isolated", "synthetic", "delivery_disabled"];
const ATTACHMENT_FIELDS: [&str; 7] = [
    "id",
    "filename",
    "mime",
    "size",
    "sha256",
    "download_sha256",
    "classification",
];
static DOCS_KEYS: [&str; 6] = [
    "paragraphs",
    "tables",
    "comments",
    "embedded_media",
    "original_status",
    "rendered_status",
];
static SHEET_KEYS: [&str; 4] = [
    "tabs",
    "cross_sheet_formula",
    "calculated_value",
    "import_identity",
];
static SLIDES_KEYS: [&str; 4] = ["title", "notes", "media", "package_association"];
static PROJECT_KEYS: [&str; 3] = ["project_id", "tasks", "resources"];
static MAIL_KEYS: [&str; 4] = ["draft_id", "draft_sha256", "sent", "attachments"];

fn classification_rank(value: &Value) -> Option<usize> {
    match value {
        Value::String(text) => CLASSIFICATIONS.iter().position(|name| name == text),
        _ => None,
    }
}

fn as_obj(value: &Value) -> Option<&Map<String, Value>> {
    match value {
        Value::Object(map) => Some(map),
        _ => None,
    }
}

fn get<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    as_obj(value).and_then(|map| map.get(key))
}

fn has(value: &Value, key: &str) -> bool {
    as_obj(value).map_or(false, |map| map.contains_key(key))
}

fn text_str(value: &Value) -> Option<&str> {
    match value {
        Value::String(text) if !text.trim().is_empty() => Some(text),
        _ => None,
    }
}

fn is_text(value: &Value) -> bool {
    text_str(value).is_some()
}

fn int_value(value: &Value) -> Option<i128> {
    match value {
        Value::Number(number) => {
            if let Some(value) = number.as_i64() {
                Some(value as i128)
            } else {
                number.as_u64().map(|value| value as i128)
            }
        }
        _ => None,
    }
}

fn is_integer(value: &Value, minimum: i64) -> bool {
    int_value(value).map_or(false, |number| number >= minimum as i128)
}

fn is_number(value: &Value) -> bool {
    matches!(value, Value::Number(_))
}

fn is_sha(value: &Value) -> bool {
    let text = match value {
        Value::String(text) => text,
        _ => return false,
    };
    let rest = match text.strip_prefix("sha256:") {
        Some(rest) => rest,
        None => return false,
    };
    let rest = rest.strip_suffix('\n').unwrap_or(rest);
    rest.len() == 64
        && rest
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn take_digits(bytes: &[u8], pos: &mut usize, count: usize) -> Option<u32> {
    let mut value = 0u32;
    for _ in 0..count {
        let byte = *bytes.get(*pos)?;
        if !byte.is_ascii_digit() {
            return None;
        }
        value = value * 10 + u32::from(byte - b'0');
        *pos += 1;
    }
    Some(value)
}

fn days_in_month(year: u32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

fn is_moment(value: &Value) -> bool {
    let text = match value {
        Value::String(text) => text,
        _ => return false,
    };
    let replaced = text.replace('Z', "+00:00");
    let bytes = replaced.as_bytes();
    let mut pos = 0usize;
    let year = match take_digits(bytes, &mut pos, 4) {
        Some(year) if year >= 1 => year,
        _ => return false,
    };
    if bytes.get(pos) != Some(&b'-') {
        return false;
    }
    pos += 1;
    let month = match take_digits(bytes, &mut pos, 2) {
        Some(month) if (1..=12).contains(&month) => month,
        _ => return false,
    };
    if bytes.get(pos) != Some(&b'-') {
        return false;
    }
    pos += 1;
    match take_digits(bytes, &mut pos, 2) {
        Some(day) if day >= 1 && day <= days_in_month(year, month) => {}
        _ => return false,
    }
    if pos == bytes.len() {
        return true;
    }
    pos += 1;
    match take_digits(bytes, &mut pos, 2) {
        Some(hour) if hour <= 23 => {}
        _ => return false,
    }
    if bytes.get(pos) != Some(&b':') {
        return false;
    }
    pos += 1;
    match take_digits(bytes, &mut pos, 2) {
        Some(minute) if minute <= 59 => {}
        _ => return false,
    }
    if bytes.get(pos) == Some(&b':') {
        pos += 1;
        match take_digits(bytes, &mut pos, 2) {
            Some(second) if second <= 59 => {}
            _ => return false,
        }
        if matches!(bytes.get(pos), Some(&b'.') | Some(&b',')) {
            pos += 1;
            let start = pos;
            while bytes.get(pos).map_or(false, |byte| byte.is_ascii_digit()) {
                pos += 1;
            }
            if pos == start {
                return false;
            }
        }
    }
    if pos == bytes.len() {
        return true;
    }
    match bytes.get(pos) {
        Some(byte) if *byte == b'+' || *byte == b'-' => {}
        _ => return false,
    }
    pos += 1;
    match take_digits(bytes, &mut pos, 2) {
        Some(offset_hour) if offset_hour <= 23 => {}
        _ => return false,
    }
    if pos == bytes.len() {
        return true;
    }
    if bytes.get(pos) == Some(&b':') {
        pos += 1;
        match take_digits(bytes, &mut pos, 2) {
            Some(offset_minute) if offset_minute <= 59 => {}
            _ => return false,
        }
        if bytes.get(pos) == Some(&b':') {
            pos += 1;
            match take_digits(bytes, &mut pos, 2) {
                Some(offset_second) if offset_second <= 59 => {}
                _ => return false,
            }
            if matches!(bytes.get(pos), Some(&b'.') | Some(&b',')) {
                pos += 1;
                let start = pos;
                while bytes.get(pos).map_or(false, |byte| byte.is_ascii_digit()) {
                    pos += 1;
                }
                if pos == start {
                    return false;
                }
            }
        }
    } else if bytes.get(pos).map_or(false, |byte| byte.is_ascii_digit()) {
        match take_digits(bytes, &mut pos, 2) {
            Some(offset_minute) if offset_minute <= 59 => {}
            _ => return false,
        }
        if bytes.get(pos).map_or(false, |byte| byte.is_ascii_digit()) {
            match take_digits(bytes, &mut pos, 2) {
                Some(offset_second) if offset_second <= 59 => {}
                _ => return false,
            }
        }
    }
    pos == bytes.len()
}

fn py_repr_string(text: &str) -> String {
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
            c if (c as u32) < 0x20 || c as u32 == 0x7f => {
                out.push_str(&format!("\\x{:02x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push(quote);
    out
}

fn py_str(value: &Value) -> String {
    match value {
        Value::Null => "None".to_string(),
        Value::Bool(true) => "True".to_string(),
        Value::Bool(false) => "False".to_string(),
        Value::Number(number) => number.to_string(),
        Value::String(text) => text.clone(),
        Value::Array(items) => {
            let parts: Vec<String> = items.iter().map(py_repr).collect();
            format!("[{}]", parts.join(", "))
        }
        Value::Object(map) => {
            let parts: Vec<String> = map
                .iter()
                .map(|(key, value)| format!("{}: {}", py_repr_string(key), py_repr(value)))
                .collect();
            format!("{{{}}}", parts.join(", "))
        }
    }
}

fn py_repr(value: &Value) -> String {
    match value {
        Value::String(text) => py_repr_string(text),
        Value::Array(items) => {
            let parts: Vec<String> = items.iter().map(py_repr).collect();
            format!("[{}]", parts.join(", "))
        }
        Value::Object(map) => {
            let parts: Vec<String> = map
                .iter()
                .map(|(key, val)| format!("{}: {}", py_repr_string(key), py_repr(val)))
                .collect();
            format!("{{{}}}", parts.join(", "))
        }
        other => py_str(other),
    }
}

fn py_truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::Number(number) => {
            if let Some(value) = number.as_i64() {
                value != 0
            } else if let Some(value) = number.as_u64() {
                value != 0
            } else {
                number.as_f64().map_or(false, |value| value != 0.0)
            }
        }
        Value::String(text) => !text.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Object(map) => !map.is_empty(),
    }
}

fn py_equal(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::Null, Value::Null) => true,
        (Value::Bool(a), Value::Bool(b)) => a == b,
        (Value::String(a), Value::String(b)) => a == b,
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b.iter()).all(|(x, y)| py_equal(x, y))
        }
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len()
                && a.iter()
                    .all(|(key, value)| b.get(key).map_or(false, |other| py_equal(value, other)))
        }
        (Value::Number(_), Value::Number(_))
        | (Value::Bool(_), Value::Number(_))
        | (Value::Number(_), Value::Bool(_)) => {
            let to_f64 = |value: &Value| -> Option<f64> {
                match value {
                    Value::Bool(true) => Some(1.0),
                    Value::Bool(false) => Some(0.0),
                    Value::Number(number) => number.as_f64(),
                    _ => None,
                }
            };
            match (to_f64(left), to_f64(right)) {
                (Some(a), Some(b)) => a == b,
                _ => false,
            }
        }
        _ => false,
    }
}

fn missing(side: &str, item: &str, path: &str) -> String {
    format!(
        "{side} `{item}`: {path} is missing from the recovered metadata; no default is inferred"
    )
}

fn invalid(side: &str, item: &str, path: &str, shape: &str) -> String {
    format!("{side} `{item}`: {path} must be {shape}")
}

fn classification_shape() -> String {
    format!("one of {}", CLASSIFICATIONS.join(", "))
}

fn check_attachment(
    entry: &Value,
    side: &str,
    item: &str,
    index: usize,
    findings: &mut Vec<String>,
) {
    let label = format!("metadata.attachments[{index}]");
    if as_obj(entry).is_none() {
        findings.push(invalid(side, item, &label, "an object"));
        return;
    }
    for field in ATTACHMENT_FIELDS {
        if !has(entry, field) {
            findings.push(missing(side, item, &format!("{label}.{field}")));
        }
    }
    for field in ["id", "filename", "mime"] {
        if has(entry, field) && !get(entry, field).map_or(false, is_text) {
            findings.push(invalid(side, item, &format!("{label}.{field}"), "text"));
        }
    }
    if has(entry, "size") && !get(entry, "size").map_or(false, |v| is_integer(v, 0)) {
        findings.push(invalid(
            side,
            item,
            &format!("{label}.size"),
            "a non-negative integer",
        ));
    }
    for field in ["sha256", "download_sha256"] {
        if has(entry, field) && !get(entry, field).map_or(false, is_sha) {
            findings.push(invalid(
                side,
                item,
                &format!("{label}.{field}"),
                "a sha256 digest",
            ));
        }
    }
    if has(entry, "classification") {
        let level = get(entry, "classification").unwrap_or(&Value::Null);
        if classification_rank(level).is_none() {
            findings.push(invalid(
                side,
                item,
                &format!("{label}.classification"),
                &classification_shape(),
            ));
        }
    }
}

fn check_digest_list(
    metadata: &Value,
    key: &str,
    side: &str,
    item: &str,
    findings: &mut Vec<String>,
) {
    let value = get(metadata, key);
    if has(metadata, key) && !matches!(value, Some(Value::Array(_))) {
        findings.push(invalid(
            side,
            item,
            &format!("metadata.{key}"),
            "a list of sha256 digests",
        ));
    } else if let Some(Value::Array(digests)) = value {
        for (index, digest) in digests.iter().enumerate() {
            if !is_sha(digest) {
                findings.push(invalid(
                    side,
                    item,
                    &format!("metadata.{key}[{index}]"),
                    "a sha256 digest",
                ));
            }
        }
    }
}

fn check_identity_map(
    metadata: &Value,
    key: &str,
    id_key: &str,
    sha_key: &str,
    side: &str,
    item: &str,
    findings: &mut Vec<String>,
) {
    let value = get(metadata, key);
    if has(metadata, key) && !matches!(value, Some(Value::Object(_))) {
        findings.push(invalid(
            side,
            item,
            &format!("metadata.{key}"),
            "an object",
        ));
        return;
    }
    let map = match value {
        Some(Value::Object(map)) => map,
        _ => return,
    };
    if !map.contains_key(id_key) {
        findings.push(missing(
            side,
            item,
            &format!("metadata.{key}.{id_key}"),
        ));
    }
    if !map.contains_key(sha_key) {
        findings.push(missing(
            side,
            item,
            &format!("metadata.{key}.{sha_key}"),
        ));
    }
    if let Some(v) = map.get(id_key) {
        if !is_text(v) {
            findings.push(invalid(
                side,
                item,
                &format!("metadata.{key}.{id_key}"),
                "text",
            ));
        }
    }
    if let Some(v) = map.get(sha_key) {
        if !is_sha(v) {
            findings.push(invalid(
                side,
                item,
                &format!("metadata.{key}.{sha_key}"),
                "a sha256 digest",
            ));
        }
    }
}

fn check_docs_metadata(metadata: &Value, side: &str, item: &str, findings: &mut Vec<String>) {
    for key in ["paragraphs", "tables", "comments", "embedded_media"] {
        check_digest_list(metadata, key, side, item, findings);
    }
    if let Some(Value::Array(paragraphs)) = get(metadata, "paragraphs") {
        if paragraphs.is_empty() {
            findings.push(invalid(
                side,
                item,
                "metadata.paragraphs",
                "a non-empty list",
            ));
        }
    }
    let status = get(metadata, "original_status");
    if has(metadata, "original_status")
        && !status.map_or(false, |v| matches!(v, Value::String(text) if text == "preserved"))
    {
        let repr = status.map(py_repr).unwrap_or_else(|| "None".to_string());
        findings.push(format!(
            "{side} `{item}`: metadata.original_status is {repr}, not 'preserved'; a rebuilt or degraded copy cannot prove recovery"
        ));
    }
    if has(metadata, "rendered_status") {
        let rendered = get(metadata, "rendered_status").unwrap_or(&Value::Null);
        let valid = matches!(
            rendered,
            Value::String(text) if matches!(text.as_str(), "preserved" | "degraded" | "regenerated")
        );
        if !valid {
            findings.push(invalid(
                side,
                item,
                "metadata.rendered_status",
                "preserved, degraded or regenerated",
            ));
        } else {
            let agrees = status.map_or(false, |s| py_equal(rendered, s));
            if !agrees {
                findings.push(format!(
                    "{side} `{item}`: rendered working copy status {} disagrees with original-file status {}",
                    py_repr(rendered),
                    status.map(py_repr).unwrap_or_else(|| "None".to_string())
                ));
            }
        }
    }
}

fn check_sheet_metadata(metadata: &Value, side: &str, item: &str, findings: &mut Vec<String>) {
    let tabs = get(metadata, "tabs");
    if has(metadata, "tabs") && !matches!(tabs, Some(Value::Array(_))) {
        findings.push(invalid(
            side,
            item,
            "metadata.tabs",
            "a list of tab names",
        ));
    } else if let Some(Value::Array(names)) = tabs {
        if names.len() != 2 {
            findings.push(format!(
                "{side} `{item}`: metadata.tabs has {} tab(s); the checkpoint requires the two acknowledged tabs",
                names.len()
            ));
        }
        for (index, name) in names.iter().enumerate() {
            if !is_text(name) {
                findings.push(invalid(
                    side,
                    item,
                    &format!("metadata.tabs[{index}]"),
                    "text",
                ));
            }
        }
    }
    if has(metadata, "cross_sheet_formula")
        && !get(metadata, "cross_sheet_formula").map_or(false, is_text)
    {
        findings.push(invalid(
            side,
            item,
            "metadata.cross_sheet_formula",
            "non-empty text",
        ));
    }
    if has(metadata, "calculated_value")
        && !get(metadata, "calculated_value").map_or(false, is_number)
    {
        findings.push(invalid(
            side,
            item,
            "metadata.calculated_value",
            "a number",
        ));
    }
    check_identity_map(
        metadata,
        "import_identity",
        "source_id",
        "source_sha256",
        side,
        item,
        findings,
    );
}

fn check_slides_metadata(metadata: &Value, side: &str, item: &str, findings: &mut Vec<String>) {
    if has(metadata, "title") && !get(metadata, "title").map_or(false, is_text) {
        findings.push(invalid(side, item, "metadata.title", "non-empty text"));
    }
    for key in ["notes", "media"] {
        check_digest_list(metadata, key, side, item, findings);
    }
    check_identity_map(
        metadata,
        "package_association",
        "package_id",
        "package_sha256",
        side,
        item,
        findings,
    );
}

fn check_task(task: &Value, index: usize, side: &str, item: &str, findings: &mut Vec<String>) {
    let label = format!("metadata.tasks[{index}]");
    if as_obj(task).is_none() {
        findings.push(invalid(side, item, &label, "an object"));
        return;
    }
    for key in [
        "task_id",
        "parent_id",
        "wbs",
        "percent_complete",
        "dependencies",
        "assignments",
    ] {
        if !has(task, key) {
            findings.push(missing(side, item, &format!("{label}.{key}")));
        }
    }
    if has(task, "task_id") && !get(task, "task_id").map_or(false, is_text) {
        findings.push(invalid(side, item, &format!("{label}.task_id"), "text"));
    }
    if has(task, "parent_id") {
        if let Some(parent) = get(task, "parent_id") {
            if !matches!(parent, Value::Null) && !is_text(parent) {
                findings.push(invalid(
                    side,
                    item,
                    &format!("{label}.parent_id"),
                    "text or null",
                ));
            }
        }
    }
    if has(task, "wbs") && !get(task, "wbs").map_or(false, is_text) {
        findings.push(invalid(side, item, &format!("{label}.wbs"), "text"));
    }
    if has(task, "percent_complete") {
        let valid = match get(task, "percent_complete").and_then(int_value) {
            Some(value) => (0..=100).contains(&value),
            None => false,
        };
        if !valid {
            findings.push(invalid(
                side,
                item,
                &format!("{label}.percent_complete"),
                "an integer from 0 to 100",
            ));
        }
    }
    let dependencies = get(task, "dependencies");
    if has(task, "dependencies") && !matches!(dependencies, Some(Value::Array(_))) {
        findings.push(invalid(
            side,
            item,
            &format!("{label}.dependencies"),
            "a list",
        ));
    } else if let Some(Value::Array(deps)) = dependencies {
        for (dep_index, dep) in deps.iter().enumerate() {
            let dep_label = format!("{label}.dependencies[{dep_index}]");
            if as_obj(dep).is_none() {
                findings.push(invalid(side, item, &dep_label, "an object"));
                continue;
            }
            for key in ["predecessor_id", "type", "lag_days"] {
                if !has(dep, key) {
                    findings.push(missing(side, item, &format!("{dep_label}.{key}")));
                }
            }
            if has(dep, "predecessor_id")
                && !get(dep, "predecessor_id").map_or(false, is_text)
            {
                findings.push(invalid(
                    side,
                    item,
                    &format!("{dep_label}.predecessor_id"),
                    "text",
                ));
            }
            if has(dep, "type") {
                let valid = matches!(
                    get(dep, "type"),
                    Some(Value::String(text))
                        if matches!(text.as_str(), "FS" | "SS" | "FF" | "SF")
                );
                if !valid {
                    findings.push(invalid(
                        side,
                        item,
                        &format!("{dep_label}.type"),
                        "FS, SS, FF or SF",
                    ));
                }
            }
            if has(dep, "lag_days")
                && !get(dep, "lag_days").map_or(false, |v| is_integer(v, -36500))
            {
                findings.push(invalid(
                    side,
                    item,
                    &format!("{dep_label}.lag_days"),
                    "an integer",
                ));
            }
        }
    }
    let assignments = get(task, "assignments");
    if has(task, "assignments") && !matches!(assignments, Some(Value::Array(_))) {
        findings.push(invalid(
            side,
            item,
            &format!("{label}.assignments"),
            "a list",
        ));
    } else if let Some(Value::Array(items)) = assignments {
        for (ass_index, assignment) in items.iter().enumerate() {
            let ass_label = format!("{label}.assignments[{ass_index}]");
            if as_obj(assignment).is_none() {
                findings.push(invalid(side, item, &ass_label, "an object"));
                continue;
            }
            for key in ["resource_id", "units", "work_hours"] {
                if !has(assignment, key) {
                    findings.push(missing(side, item, &format!("{ass_label}.{key}")));
                }
            }
            if has(assignment, "resource_id")
                && !get(assignment, "resource_id").map_or(false, is_text)
            {
                findings.push(invalid(
                    side,
                    item,
                    &format!("{ass_label}.resource_id"),
                    "text",
                ));
            }
            for key in ["units", "work_hours"] {
                if has(assignment, key)
                    && !get(assignment, key).map_or(false, is_number)
                {
                    findings.push(invalid(
                        side,
                        item,
                        &format!("{ass_label}.{key}"),
                        "a number",
                    ));
                }
            }
        }
    }
}

fn check_project_metadata(metadata: &Value, side: &str, item: &str, findings: &mut Vec<String>) {
    if has(metadata, "project_id") && !get(metadata, "project_id").map_or(false, is_text) {
        findings.push(invalid(side, item, "metadata.project_id", "text"));
    }
    let tasks = get(metadata, "tasks");
    if has(metadata, "tasks")
        && !matches!(tasks, Some(Value::Array(items)) if !items.is_empty())
    {
        findings.push(invalid(
            side,
            item,
            "metadata.tasks",
            "a non-empty list",
        ));
    } else if let Some(Value::Array(items)) = tasks {
        for (index, task) in items.iter().enumerate() {
            check_task(task, index, side, item, findings);
        }
    }
    let resources = get(metadata, "resources");
    if has(metadata, "resources") && !matches!(resources, Some(Value::Array(_))) {
        findings.push(invalid(side, item, "metadata.resources", "a list"));
    } else if let Some(Value::Array(items)) = resources {
        for (index, resource) in items.iter().enumerate() {
            let label = format!("metadata.resources[{index}]");
            if as_obj(resource).is_none() {
                findings.push(invalid(side, item, &label, "an object"));
                continue;
            }
            for key in ["resource_id", "name_hash"] {
                if !has(resource, key) {
                    findings.push(missing(side, item, &format!("{label}.{key}")));
                }
            }
            if has(resource, "resource_id")
                && !get(resource, "resource_id").map_or(false, is_text)
            {
                findings.push(invalid(
                    side,
                    item,
                    &format!("{label}.resource_id"),
                    "text",
                ));
            }
            if has(resource, "name_hash") && !get(resource, "name_hash").map_or(false, is_sha) {
                findings.push(invalid(
                    side,
                    item,
                    &format!("{label}.name_hash"),
                    "a sha256 digest",
                ));
            }
        }
    }
}

fn check_mail_metadata(metadata: &Value, side: &str, item: &str, findings: &mut Vec<String>) {
    if has(metadata, "draft_id") && !get(metadata, "draft_id").map_or(false, is_text) {
        findings.push(invalid(side, item, "metadata.draft_id", "text"));
    }
    if has(metadata, "draft_sha256") && !get(metadata, "draft_sha256").map_or(false, is_sha) {
        findings.push(invalid(
            side,
            item,
            "metadata.draft_sha256",
            "a sha256 digest",
        ));
    }
    if let Some(sent) = get(metadata, "sent") {
        match sent {
            Value::Bool(true) => findings.push(format!(
                "{side} `{item}`: the Mail draft was sent during restore; delivery must stay disabled"
            )),
            Value::Bool(false) => {}
            _ => findings.push(invalid(side, item, "metadata.sent", "a boolean")),
        }
    }
    let attachments = get(metadata, "attachments");
    if has(metadata, "attachments")
        && !matches!(attachments, Some(Value::Array(items)) if !items.is_empty())
    {
        findings.push(invalid(
            side,
            item,
            "metadata.attachments",
            "a non-empty list",
        ));
    } else if let Some(Value::Array(items)) = attachments {
        let mut seen: HashSet<String> = HashSet::new();
        for (index, attachment) in items.iter().enumerate() {
            check_attachment(attachment, side, item, index, findings);
            if as_obj(attachment).is_some() {
                if let Some(Value::String(identifier)) = get(attachment, "id") {
                    if !identifier.trim().is_empty() && !seen.insert(identifier.clone()) {
                        findings.push(format!(
                            "{side} `{item}`: attachment id `{identifier}` is duplicated"
                        ));
                    }
                }
            }
        }
    }
}

fn check_metadata(
    metadata: &Value,
    kind: &str,
    side: &str,
    item: &str,
    findings: &mut Vec<String>,
) {
    if as_obj(metadata).is_none() {
        findings.push(invalid(side, item, "metadata", "an object"));
        return;
    }
    let keys: &[&str] = match kind {
        "docs" => &DOCS_KEYS,
        "sheet" => &SHEET_KEYS,
        "slides" => &SLIDES_KEYS,
        "project" => &PROJECT_KEYS,
        "mail" => &MAIL_KEYS,
        _ => &[],
    };
    for &key in keys {
        if !has(metadata, key) {
            findings.push(missing(side, item, &format!("metadata.{key}")));
        }
    }
    match kind {
        "docs" => check_docs_metadata(metadata, side, item, findings),
        "sheet" => check_sheet_metadata(metadata, side, item, findings),
        "slides" => check_slides_metadata(metadata, side, item, findings),
        "project" => check_project_metadata(metadata, side, item, findings),
        "mail" => check_mail_metadata(metadata, side, item, findings),
        _ => {}
    }
}

fn check_surface(
    entry: &Value,
    kind: &str,
    side: &str,
    item: &str,
    findings: &mut Vec<String>,
) {
    if as_obj(entry).is_none() {
        findings.push(invalid(side, item, "surface", "an object"));
        return;
    }
    for field in ["classification", "revision", "integrity", "source", "location", "metadata"] {
        if !has(entry, field) {
            findings.push(missing(side, item, field));
        }
    }
    if has(entry, "classification") {
        let level = get(entry, "classification").unwrap_or(&Value::Null);
        if classification_rank(level).is_none() {
            findings.push(invalid(
                side,
                item,
                "classification",
                &classification_shape(),
            ));
        }
    }
    if has(entry, "revision") && !get(entry, "revision").map_or(false, |v| is_integer(v, 0)) {
        findings.push(invalid(
            side,
            item,
            "revision",
            "a non-negative integer",
        ));
    }
    let location = get(entry, "location");
    if has(entry, "location") && !matches!(location, Some(Value::Object(_))) {
        findings.push(invalid(side, item, "location", "an object"));
    } else if let Some(Value::Object(map)) = location {
        for key in ["folder_id", "file_id", "version_id"] {
            match map.get(key) {
                None => findings.push(missing(side, item, &format!("location.{key}"))),
                Some(value) => {
                    if !is_text(value) {
                        findings.push(invalid(
                            side,
                            item,
                            &format!("location.{key}"),
                            "text",
                        ));
                    }
                }
            }
        }
    }
    let integrity = get(entry, "integrity");
    if has(entry, "integrity") && !matches!(integrity, Some(Value::Object(_))) {
        findings.push(invalid(side, item, "integrity", "an object"));
    } else if let Some(Value::Object(map)) = integrity {
        match map.get("sha256") {
            None => findings.push(missing(side, item, "integrity.sha256")),
            Some(value) => {
                if !is_sha(value) {
                    findings.push(invalid(
                        side,
                        item,
                        "integrity.sha256",
                        "a sha256 digest",
                    ));
                }
            }
        }
    }
    let source = get(entry, "source");
    if has(entry, "source") && !matches!(source, Some(Value::Object(_))) {
        findings.push(invalid(side, item, "source", "an object"));
    } else if let Some(Value::Object(map)) = source {
        for key in ["model_id", "package_sha256"] {
            if !map.contains_key(key) {
                findings.push(missing(side, item, &format!("source.{key}")));
            }
        }
        if let Some(value) = map.get("model_id") {
            if !is_text(value) {
                findings.push(invalid(side, item, "source.model_id", "text"));
            }
        }
        if let Some(value) = map.get("package_sha256") {
            if !is_sha(value) {
                findings.push(invalid(
                    side,
                    item,
                    "source.package_sha256",
                    "a sha256 digest",
                ));
            }
        }
    }
    if has(entry, "metadata") {
        let metadata = get(entry, "metadata").unwrap_or(&Value::Null);
        check_metadata(metadata, kind, side, item, findings);
    }
}

fn diff(
    expected: &Value,
    actual: &Value,
    path: &str,
    side: &str,
    item: &str,
    findings: &mut Vec<String>,
) {
    match expected {
        Value::Object(map) => {
            if as_obj(actual).is_none() {
                findings.push(invalid(side, item, path, "an object"));
                return;
            }
            for (key, value) in map {
                let child = if path.is_empty() {
                    key.clone()
                } else {
                    format!("{path}.{key}")
                };
                match get(actual, key) {
                    None => findings.push(missing(side, item, &child)),
                    Some(actual_value) => diff(
                        value,
                        actual_value,
                        &child,
                        side,
                        item,
                        findings,
                    ),
                }
            }
        }
        Value::Array(items) => match actual {
            Value::Array(actual_items) => {
                if items.len() != actual_items.len() {
                    findings.push(format!(
                        "{side} `{item}`: {path} has {} entry/entries; the checkpoint has {}",
                        actual_items.len(),
                        items.len()
                    ));
                } else {
                    for (index, value) in items.iter().enumerate() {
                        if let Some(other) = actual_items.get(index) {
                            diff(
                                value,
                                other,
                                &format!("{path}[{index}]"),
                                side,
                                item,
                                findings,
                            );
                        }
                    }
                }
            }
            _ => findings.push(invalid(side, item, path, "a list")),
        },
        scalar => {
            if !py_equal(scalar, actual) {
                findings.push(format!(
                    "{side} `{item}`: {path} differs from the checkpoint"
                ));
            }
        }
    }
}

fn compare_surface(
    checkpoint: &Value,
    actual: &Value,
    side: &str,
    item: &str,
    findings: &mut Vec<String>,
) {
    if as_obj(checkpoint).is_none() || as_obj(actual).is_none() {
        return;
    }
    let expected_level = get(checkpoint, "classification");
    let actual_level = get(actual, "classification");
    if let (Some(expected), Some(found)) = (expected_level, actual_level) {
        if let (Some(expected_rank), Some(actual_rank)) =
            (classification_rank(expected), classification_rank(found))
        {
            if expected_rank != actual_rank {
                let expected_text = py_str(expected);
                let actual_text = py_str(found);
                if actual_rank < expected_rank {
                    findings.push(format!(
                        "{side} `{item}`: classification downgraded from `{expected_text}` to `{actual_text}` (possible leak)"
                    ));
                } else {
                    findings.push(format!(
                        "{side} `{item}`: classification changed from `{expected_text}` to `{actual_text}`; exact preservation is required"
                    ));
                }
            }
        }
    }
    let expected_revision = get(checkpoint, "revision");
    let actual_revision = get(actual, "revision");
    if let (Some(expected), Some(found)) = (expected_revision, actual_revision) {
        if is_integer(expected, 0) && is_integer(found, 0) {
            if let (Some(expected_value), Some(actual_value)) =
                (int_value(expected), int_value(found))
            {
                if expected_value != actual_value {
                    if actual_value < expected_value {
                        findings.push(format!(
                            "{side} `{item}`: revision {actual_value} is older than the checkpoint revision {expected_value} (stale content)"
                        ));
                    } else {
                        findings.push(format!(
                            "{side} `{item}`: revision {actual_value} does not match the checkpoint revision {expected_value}"
                        ));
                    }
                }
            }
        }
    }
    for field in ["integrity", "source", "location", "metadata"] {
        if let (Some(expected), Some(found)) = (get(checkpoint, field), get(actual, field)) {
            diff(expected, found, field, side, item, findings);
        }
    }
    if side == "export" {
        if !has(actual, "fidelity") {
            findings.push(format!(
                "{}; a blank fallback cannot be reported as preserved",
                missing("export", item, "fidelity")
            ));
        } else {
            let fidelity = get(actual, "fidelity").unwrap_or(&Value::Null);
            let preserved = matches!(fidelity, Value::String(text) if text == "preserved");
            if !preserved {
                findings.push(format!(
                    "export `{item}`: fidelity is `{}`, not `preserved`; a degraded or regenerated copy cannot prove preservation",
                    py_str(fidelity)
                ));
            } else if get(actual, "reason").map_or(false, py_truthy) {
                findings.push(format!(
                    "export `{item}`: fidelity is `preserved` but a degradation reason is attached"
                ));
            }
        }
    }
    if let Some(checkpoint_metadata) = get(checkpoint, "metadata") {
        if as_obj(checkpoint_metadata).is_some() {
            if let Some(checkpoint_attachments) = get(checkpoint_metadata, "attachments") {
                if !matches!(checkpoint_attachments, Value::Null) {
                    let expected_owned: Value = if py_truthy(checkpoint_attachments) {
                        checkpoint_attachments.clone()
                    } else {
                        Value::Array(Vec::new())
                    };
                    let actual_attachments = get(actual, "metadata").and_then(|metadata| {
                        if as_obj(metadata).is_some() {
                            get(metadata, "attachments")
                        } else {
                            None
                        }
                    });
                    if let (Value::Array(expected_items), Some(Value::Array(actual_items))) =
                        (&expected_owned, actual_attachments)
                    {
                        let mut expected_ids: BTreeSet<String> = BTreeSet::new();
                        for entry in expected_items {
                            if as_obj(entry).is_some() {
                                if let Some(Value::String(identifier)) = get(entry, "id") {
                                    if !identifier.trim().is_empty() {
                                        expected_ids.insert(identifier.clone());
                                    }
                                }
                            }
                        }
                        let mut actual_by_id: BTreeMap<String, &Value> = BTreeMap::new();
                        for entry in actual_items {
                            if as_obj(entry).is_some() {
                                if let Some(Value::String(identifier)) = get(entry, "id") {
                                    if !identifier.trim().is_empty() {
                                        actual_by_id.insert(identifier.clone(), entry);
                                    }
                                }
                            }
                        }
                        for identifier in actual_by_id.keys() {
                            if !expected_ids.contains(identifier) {
                                findings.push(format!(
                                    "{side} `{item}`: unexpected attachment `{identifier}` was not in the checkpoint (possible scope leak)"
                                ));
                            }
                        }
                        for identifier in &expected_ids {
                            let actual_entry = match actual_by_id.get(identifier) {
                                Some(entry) => *entry,
                                None => continue,
                            };
                            let mut expected_level: Option<&Value> = None;
                            for entry in expected_items {
                                if as_obj(entry).is_some() {
                                    if let Some(Value::String(candidate)) = get(entry, "id") {
                                        if candidate == identifier {
                                            expected_level = get(entry, "classification");
                                            break;
                                        }
                                    }
                                }
                            }
                            let actual_level = get(actual_entry, "classification");
                            if let (Some(expected), Some(found)) = (expected_level, actual_level) {
                                if let (Some(expected_rank), Some(actual_rank)) = (
                                    classification_rank(expected),
                                    classification_rank(found),
                                ) {
                                    if expected_rank != actual_rank {
                                        if actual_rank < expected_rank {
                                            findings.push(format!(
                                                "{side} `{item}`: attachment `{identifier}` classification downgraded from `{}` to `{}` (possible leak)",
                                                py_str(expected),
                                                py_str(found)
                                            ));
                                        } else {
                                            findings.push(format!(
                                                "{side} `{item}`: attachment `{identifier}` classification changed; exact preservation is required"
                                            ));
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

fn check_record(record: &Value, findings: &mut Vec<String>) {
    if as_obj(record).is_none() {
        findings.push("record must be a JSON object".to_string());
        return;
    }
    let schema = get(record, "schema").unwrap_or(&Value::Null);
    if !py_equal(schema, &Value::String(SCHEMA.to_string())) {
        findings.push(format!(
            "schema is {}, expected {}",
            py_repr(schema),
            py_repr(&Value::String(SCHEMA.to_string()))
        ));
    }
    let empty = Value::Object(Map::new());
    let checkpoint_present = matches!(get(record, "checkpoint"), Some(v) if as_obj(v).is_some());
    let checkpoint = match get(record, "checkpoint") {
        Some(value) if checkpoint_present => value,
        _ => {
            findings.push("checkpoint must be an object".to_string());
            &empty
        }
    };
    if checkpoint_present {
        if !get(checkpoint, "id").map_or(false, is_text) {
            findings.push(
                "checkpoint.id is missing; a checkpoint without identity cannot be matched"
                    .to_string(),
            );
        }
        if !get(checkpoint, "taken_at").map_or(false, is_moment) {
            findings.push("checkpoint.taken_at must be an ISO-8601 timestamp".to_string());
        }
        for flag in FLAGS {
            if !matches!(get(checkpoint, flag), Some(Value::Bool(true))) {
                findings.push(format!("checkpoint.{flag} must be true"));
            }
        }
    }
    let restore = match get(record, "restore") {
        Some(value) if as_obj(value).is_some() => value,
        _ => {
            findings.push("restore must be an object".to_string());
            return;
        }
    };
    let source_id = get(restore, "source_checkpoint_id").unwrap_or(&Value::Null);
    let checkpoint_id = get(checkpoint, "id").unwrap_or(&Value::Null);
    if !py_equal(source_id, checkpoint_id) {
        findings.push(
            "restore.source_checkpoint_id does not match checkpoint.id: stale or mixed checkpoint"
                .to_string(),
        );
    }
    if !get(restore, "restored_at").map_or(false, is_moment) {
        findings.push("restore.restored_at must be an ISO-8601 timestamp".to_string());
    }
    for flag in FLAGS {
        if !matches!(get(restore, flag), Some(Value::Bool(true))) {
            findings.push(format!(
                "restore.{flag} must be true; restore must stay isolated and synthetic"
            ));
        }
    }
}

struct ItemResult {
    id: String,
    kind: Value,
    passed: bool,
    findings: Vec<String>,
}

struct Counts {
    items: usize,
    surfaces: usize,
    attachments: usize,
    kinds: Vec<String>,
}

struct EvalResult {
    passed: bool,
    findings: Vec<String>,
    counts: Counts,
    items: Vec<ItemResult>,
}

fn evaluate(record: &Value) -> EvalResult {
    let mut findings: Vec<String> = Vec::new();
    check_record(record, &mut findings);
    let empty_items: Vec<Value> = Vec::new();
    let items: &[Value] = match get(record, "items") {
        Some(Value::Array(items)) if !items.is_empty() => items.as_slice(),
        _ => {
            findings.push(
                "items must be a non-empty list of restored application items".to_string(),
            );
            empty_items.as_slice()
        }
    };
    let mut results: Vec<ItemResult> = Vec::new();
    let mut seen_ids: HashSet<String> = HashSet::new();
    let mut kinds: BTreeSet<String> = BTreeSet::new();
    let mut attachments = 0usize;
    for (index, item) in items.iter().enumerate() {
        if as_obj(item).is_none() {
            findings.push(format!("items[{index}] must be an object"));
            continue;
        }
        let kind_value = get(item, "kind");
        let kind_message = kind_value
            .map(py_str)
            .unwrap_or_else(|| "None".to_string());
        let kind_name = match kind_value {
            Some(Value::String(kind)) if KINDS.contains(&kind.as_str()) => {
                kinds.insert(kind.clone());
                Some(kind.as_str())
            }
            _ => {
                findings.push(format!(
                    "items[{index}].kind must be one of {}",
                    KINDS.join(", ")
                ));
                None
            }
        };
        let id_text = get(item, "id").and_then(text_str).map(|s| s.to_string());
        let identifier = match &id_text {
            Some(id) => id.clone(),
            None => {
                findings.push(format!("items[{index}].id is missing"));
                format!("items[{index}]")
            }
        };
        if let Some(id) = &id_text {
            if !seen_ids.insert(id.clone()) {
                findings.push(format!("item id `{identifier}` is duplicated"));
            }
        } else {
            seen_ids.insert(identifier.clone());
        }
        let mut item_findings: Vec<String> = Vec::new();
        if !has(item, "checkpoint") {
            item_findings.push(missing("checkpoint", &identifier, "surface"));
        } else {
            let checkpoint = get(item, "checkpoint").unwrap_or(&Value::Null);
            check_surface(
                checkpoint,
                &kind_message,
                "checkpoint",
                &identifier,
                &mut item_findings,
            );
        }
        for side in SURFACES {
            if !has(item, side) {
                item_findings.push(missing(side, &identifier, "surface"));
                continue;
            }
            let entry = get(item, side).unwrap_or(&Value::Null);
            check_surface(entry, &kind_message, side, &identifier, &mut item_findings);
            let checkpoint = get(item, "checkpoint").unwrap_or(&Value::Null);
            compare_surface(
                checkpoint,
                entry,
                side,
                &identifier,
                &mut item_findings,
            );
        }
        if kind_name == Some("mail") {
            if let Some(checkpoint) = get(item, "checkpoint") {
                if as_obj(checkpoint).is_some() {
                    if let Some(metadata) = get(checkpoint, "metadata") {
                        if as_obj(metadata).is_some() {
                            if let Some(Value::Array(list)) = get(metadata, "attachments") {
                                attachments += list.len();
                            }
                        }
                    }
                }
            }
        }
        results.push(ItemResult {
            id: identifier,
            kind: kind_value.cloned().unwrap_or(Value::Null),
            passed: item_findings.is_empty(),
            findings: item_findings.clone(),
        });
        findings.extend(item_findings);
    }
    for kind in KINDS {
        if !kinds.contains(kind) {
            findings.push(format!(
                "required kind `{kind}` is missing from the checkpoint"
            ));
        }
    }
    let mut seen_findings: HashSet<String> = HashSet::new();
    findings.retain(|finding| seen_findings.insert(finding.clone()));
    let surfaces = results.len() * (1 + SURFACES.len());
    let item_count = results.len();
    let passed = findings.is_empty();
    EvalResult {
        passed,
        findings,
        counts: Counts {
            items: item_count,
            surfaces,
            attachments,
            kinds: kinds.into_iter().collect(),
        },
        items: results,
    }
}

fn render_report(result: &EvalResult) -> String {
    let verdict = if result.passed { "PASS" } else { "FAIL" };
    let mut lines: Vec<String> = vec![
        "# Recovered content verification".to_string(),
        String::new(),
        format!("- verdict: **{verdict}**"),
        format!("- items: {}", result.counts.items),
        format!("- surfaces checked: {}", result.counts.surfaces),
        format!("- Mail attachments: {}", result.counts.attachments),
        format!("- findings: {}", result.findings.len()),
    ];
    if result.findings.is_empty() {
        lines.push(String::new());
        lines.push(
            "Every required classification, revision, hash, source identity and semantic field survived restore and export."
                .to_string(),
        );
    } else {
        lines.push(String::new());
        lines.push("## Findings".to_string());
        lines.push(String::new());
        for finding in &result.findings {
            lines.push(format!("- {finding}"));
        }
    }
    format!("{}\n", lines.join("\n"))
}

fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut hash: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut message: Vec<u8> = Vec::with_capacity(((data.len() + 9 + 63) / 64) * 64);
    message.extend_from_slice(data);
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in message.chunks_exact(64) {
        let mut words = [0u32; 64];
        for index in 0..16 {
            let base = index * 4;
            let bytes = [
                *chunk.get(base).unwrap_or(&0),
                *chunk.get(base + 1).unwrap_or(&0),
                *chunk.get(base + 2).unwrap_or(&0),
                *chunk.get(base + 3).unwrap_or(&0),
            ];
            words[index] = u32::from_be_bytes(bytes);
        }
        for index in 16..64 {
            let s0 = {
                let w15 = words[index - 15];
                w15.rotate_right(7) ^ w15.rotate_right(18) ^ (w15 >> 3)
            };
            let s1 = {
                let w2 = words[index - 2];
                w2.rotate_right(17) ^ w2.rotate_right(19) ^ (w2 >> 10)
            };
            words[index] = words[index - 16]
                .wrapping_add(s0)
                .wrapping_add(words[index - 7])
                .wrapping_add(s1);
        }
        let mut a = hash[0];
        let mut b = hash[1];
        let mut c = hash[2];
        let mut d = hash[3];
        let mut e = hash[4];
        let mut f = hash[5];
        let mut g = hash[6];
        let mut h = hash[7];
        for index in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[index])
                .wrapping_add(words[index]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        hash[0] = hash[0].wrapping_add(a);
        hash[1] = hash[1].wrapping_add(b);
        hash[2] = hash[2].wrapping_add(c);
        hash[3] = hash[3].wrapping_add(d);
        hash[4] = hash[4].wrapping_add(e);
        hash[5] = hash[5].wrapping_add(f);
        hash[6] = hash[6].wrapping_add(g);
        hash[7] = hash[7].wrapping_add(h);
    }
    let mut out = String::with_capacity(64);
    for value in hash {
        out.push_str(&format!("{value:08x}"));
    }
    out
}

fn digest(label: &str) -> String {
    format!("sha256:{}", sha256_hex(label.as_bytes()))
}

fn surface(kind: &str, identifier: &str, metadata: Value) -> Value {
    let revision = 7;
    let classification = match kind {
        "docs" => "restricted",
        "sheet" => "internal",
        "slides" => "confidential",
        "project" => "internal",
        "mail" => "restricted",
        _ => "public",
    };
    json!({
        "classification": classification,
        "revision": revision,
        "integrity": {"sha256": digest(&format!("{identifier}:working:{revision}"))},
        "source": {
            "model_id": format!("synthetic-model-{identifier}"),
            "package_sha256": digest(&format!("{identifier}:package:{revision}")),
        },
        "location": {
            "folder_id": format!("synthetic-folder-{kind}"),
            "file_id": identifier,
            "version_id": format!("version-{revision}"),
        },
        "metadata": metadata,
    })
}

fn sample_manifest() -> Value {
    let docs = surface(
        "docs",
        "synthetic-doc-1",
        json!({
            "paragraphs": [digest("doc-p1"), digest("doc-p2")],
            "tables": [digest("doc-table1")],
            "comments": [digest("doc-comment1")],
            "embedded_media": [digest("doc-media1")],
            "original_status": "preserved",
            "rendered_status": "preserved",
        }),
    );
    let sheet = surface(
        "sheet",
        "synthetic-sheet-1",
        json!({
            "tabs": ["Summary", "Detail"],
            "cross_sheet_formula": "=SUM(Detail!B2:B9)",
            "calculated_value": 42.5,
            "import_identity": {
                "source_id": "synthetic-import-1",
                "source_sha256": digest("sheet-import-source"),
            },
        }),
    );
    let slides = surface(
        "slides",
        "synthetic-deck-1",
        json!({
            "title": "Synthetic quarterly review",
            "notes": [digest("slide-note1")],
            "media": [digest("slide-media1")],
            "package_association": {
                "package_id": "synthetic-package-1",
                "package_sha256": digest("deck-package"),
            },
        }),
    );
    let project = surface(
        "project",
        "synthetic-project-1",
        json!({
            "project_id": "synthetic-project-1",
            "tasks": [
                {
                    "task_id": "task-a",
                    "parent_id": null,
                    "wbs": "1",
                    "percent_complete": 100,
                    "dependencies": [],
                    "assignments": [{"resource_id": "resource-1", "units": 1.0, "work_hours": 8.0}],
                },
                {
                    "task_id": "task-b",
                    "parent_id": "task-a",
                    "wbs": "1.1",
                    "percent_complete": 40,
                    "dependencies": [{"predecessor_id": "task-a", "type": "FS", "lag_days": 0}],
                    "assignments": [{"resource_id": "resource-2", "units": 0.5, "work_hours": 4.0}],
                },
            ],
            "resources": [
                {"resource_id": "resource-1", "name_hash": digest("resource-1")},
                {"resource_id": "resource-2", "name_hash": digest("resource-2")},
            ],
        }),
    );
    let mail = surface(
        "mail",
        "synthetic-mail-1",
        json!({
            "draft_id": "synthetic-draft-1",
            "draft_sha256": digest("synthetic-draft-body"),
            "sent": false,
            "attachments": [
                {
                    "id": "attachment-1",
                    "filename": "synthetic-a.pdf",
                    "mime": "application/pdf",
                    "size": 1234,
                    "sha256": digest("attachment-1-original"),
                    "download_sha256": digest("attachment-1-original"),
                    "classification": "restricted",
                },
                {
                    "id": "attachment-2",
                    "filename": "synthetic-b.csv",
                    "mime": "text/csv",
                    "size": 5678,
                    "sha256": digest("attachment-2-original"),
                    "download_sha256": digest("attachment-2-original"),
                    "classification": "restricted",
                },
            ],
        }),
    );
    let mut items = Vec::new();
    for (kind, item_surface) in [
        ("docs", docs),
        ("sheet", sheet),
        ("slides", slides),
        ("project", project),
        ("mail", mail),
    ] {
        let mut export = item_surface.clone();
        if let Value::Object(map) = &mut export {
            map.insert("fidelity".to_string(), json!("preserved"));
        }
        let id = get(&item_surface, "source")
            .and_then(|source| get(source, "model_id"))
            .and_then(text_str)
            .unwrap_or("")
            .to_string();
        items.push(json!({
            "kind": kind,
            "id": id,
            "checkpoint": item_surface.clone(),
            "restored": item_surface,
            "export": export,
        }));
    }
    json!({
        "schema": SCHEMA,
        "checkpoint": {
            "id": "synthetic-checkpoint-3737",
            "taken_at": "2026-12-14T00:00:00Z",
            "isolated": true,
            "synthetic": true,
            "delivery_disabled": true,
        },
        "restore": {
            "source_checkpoint_id": "synthetic-checkpoint-3737",
            "restored_at": "2026-12-14T00:05:00Z",
            "isolated": true,
            "synthetic": true,
            "delivery_disabled": true,
        },
        "items": items,
    })
}

#[derive(Clone, Copy)]
enum Seg {
    K(&'static str),
    I(usize),
}

fn get_path<'a>(mut value: &'a Value, path: &[Seg]) -> Option<&'a Value> {
    for &seg in path {
        value = match seg {
            Seg::K(key) => match value {
                Value::Object(map) => map.get(key)?,
                _ => return None,
            },
            Seg::I(index) => match value {
                Value::Array(items) => items.get(index)?,
                _ => return None,
            },
        };
    }
    Some(value)
}

fn get_path_mut<'a>(mut value: &'a mut Value, path: &[Seg]) -> Option<&'a mut Value> {
    for &seg in path {
        let next = match seg {
            Seg::K(key) => match value {
                Value::Object(map) => map.get_mut(key),
                _ => None,
            },
            Seg::I(index) => match value {
                Value::Array(items) => items.get_mut(index),
                _ => None,
            },
        };
        value = next?;
    }
    Some(value)
}

fn remove_key_at(root: &mut Value, path: &[Seg], key: &str) {
    if let Some(Value::Object(map)) = get_path_mut(root, path) {
        map.remove(key);
    }
}

fn set_at(root: &mut Value, path: &[Seg], value: Value) {
    if let Some(slot) = get_path_mut(root, path) {
        *slot = value;
    }
}

fn pop_at(root: &mut Value, path: &[Seg]) {
    if let Some(Value::Array(items)) = get_path_mut(root, path) {
        items.pop();
    }
}

fn push_at(root: &mut Value, path: &[Seg], value: Value) {
    if let Some(Value::Array(items)) = get_path_mut(root, path) {
        items.push(value);
    }
}

fn py_list_repr(items: &[String]) -> String {
    let parts: Vec<String> = items.iter().map(|item| py_repr_string(item)).collect();
    format!("[{}]", parts.join(", "))
}

fn defect<F: FnOnce(&mut Value)>(
    checks: &mut usize,
    defects: &mut usize,
    failures: &mut Vec<String>,
    mutator: F,
    needle: &str,
    label: &str,
) {
    *defects += 1;
    let mut record = sample_manifest();
    mutator(&mut record);
    let result = evaluate(&record);
    *checks += 1;
    if result.passed {
        failures.push(format!("{label}: must fail"));
    }
    *checks += 1;
    if !result.findings.iter().any(|finding| finding.contains(needle)) {
        failures.push(format!(
            "{label}: expected `{needle}` in {}",
            py_list_repr(&result.findings)
        ));
    }
}

fn self_test() -> i32 {
    let mut checks = 0usize;
    let mut defects = 0usize;
    let mut failures: Vec<String> = Vec::new();
    let clean = evaluate(&sample_manifest());
    checks += 1;
    if !clean.passed {
        failures.push(format!(
            "clean checkpoint failed: {}",
            py_list_repr(&clean.findings)
        ));
    }
    checks += 1;
    if clean.counts.items != 5 {
        failures.push("all five application kinds must be measured".to_string());
    }
    checks += 1;
    if clean.counts.attachments != 2 {
        failures.push("both Mail attachments must be measured".to_string());
    }
    let report = render_report(&clean);
    checks += 1;
    if !(report.contains("**PASS**") && !report.contains("None")) {
        failures.push("clean report must say PASS and leak no None".to_string());
    }
    checks += 1;
    if report.contains("No default") {
        failures.push("clean report must not claim a missing/default finding".to_string());
    }

    defect(
        &mut checks,
        &mut defects,
        &mut failures,
        |r| remove_key_at(r, &[Seg::K("items"), Seg::I(0), Seg::K("restored")], "classification"),
        "classification is missing",
        "restored classification absent",
    );
    defect(
        &mut checks,
        &mut defects,
        &mut failures,
        |r| {
            set_at(
                r,
                &[Seg::K("items"), Seg::I(0), Seg::K("restored"), Seg::K("classification")],
                json!("public"),
            )
        },
        "classification downgraded",
        "restored classification downgraded",
    );
    defect(
        &mut checks,
        &mut defects,
        &mut failures,
        |r| {
            set_at(
                r,
                &[Seg::K("items"), Seg::I(2), Seg::K("export"), Seg::K("classification")],
                json!("internal"),
            )
        },
        "classification downgraded",
        "export classification downgraded",
    );
    defect(
        &mut checks,
        &mut defects,
        &mut failures,
        |r| {
            set_at(
                r,
                &[
                    Seg::K("items"), Seg::I(0),
                    Seg::K("restored"),
                    Seg::K("integrity"),
                    Seg::K("sha256"),
                ],
                json!(digest("tampered")),
            )
        },
        "integrity.sha256 differs",
        "restored hash changed",
    );
    defect(
        &mut checks,
        &mut defects,
        &mut failures,
        |r| set_at(r, &[Seg::K("items"), Seg::I(0), Seg::K("restored"), Seg::K("revision")], json!(6)),
        "stale content",
        "restored revision is older",
    );
    defect(
        &mut checks,
        &mut defects,
        &mut failures,
        |r| {
            set_at(
                r,
                &[
                    Seg::K("items"), Seg::I(0),
                    Seg::K("restored"),
                    Seg::K("location"),
                    Seg::K("file_id"),
                ],
                json!("other"),
            )
        },
        "location.file_id differs",
        "Explorer file identity changed",
    );
    defect(
        &mut checks,
        &mut defects,
        &mut failures,
        |r| {
            set_at(
                r,
                &[
                    Seg::K("items"), Seg::I(0),
                    Seg::K("restored"),
                    Seg::K("metadata"),
                    Seg::K("rendered_status"),
                ],
                json!("degraded"),
            )
        },
        "disagrees with original-file status",
        "Docs rendered status disagrees",
    );
    defect(
        &mut checks,
        &mut defects,
        &mut failures,
        |r| {
            remove_key_at(
                r,
                &[Seg::K("items"), Seg::I(0), Seg::K("restored"), Seg::K("metadata")],
                "tables",
            )
        },
        "metadata.tables is missing",
        "docs table manifest absent",
    );
    defect(
        &mut checks,
        &mut defects,
        &mut failures,
        |r| {
            set_at(
                r,
                &[
                    Seg::K("items"), Seg::I(1),
                    Seg::K("restored"),
                    Seg::K("metadata"),
                    Seg::K("tabs"),
                ],
                json!(["Summary"]),
            )
        },
        "metadata.tabs has 1",
        "sheet tab lost",
    );
    defect(
        &mut checks,
        &mut defects,
        &mut failures,
        |r| {
            set_at(
                r,
                &[
                    Seg::K("items"), Seg::I(1),
                    Seg::K("restored"),
                    Seg::K("metadata"),
                    Seg::K("calculated_value"),
                ],
                json!(0),
            )
        },
        "metadata.calculated_value differs",
        "sheet cached value changed",
    );
    defect(
        &mut checks,
        &mut defects,
        &mut failures,
        |r| {
            set_at(
                r,
                &[
                    Seg::K("items"), Seg::I(1),
                    Seg::K("restored"),
                    Seg::K("metadata"),
                    Seg::K("import_identity"),
                    Seg::K("source_sha256"),
                ],
                json!(digest("other")),
            )
        },
        "metadata.import_identity.source_sha256 differs",
        "sheet import identity changed",
    );
    defect(
        &mut checks,
        &mut defects,
        &mut failures,
        |r| {
            set_at(
                r,
                &[
                    Seg::K("items"), Seg::I(2),
                    Seg::K("restored"),
                    Seg::K("metadata"),
                    Seg::K("package_association"),
                    Seg::K("package_sha256"),
                ],
                json!(digest("other")),
            )
        },
        "metadata.package_association.package_sha256 differs",
        "slides package association changed",
    );
    defect(
        &mut checks,
        &mut defects,
        &mut failures,
        |r| {
            set_at(
                r,
                &[
                    Seg::K("items"), Seg::I(3),
                    Seg::K("restored"),
                    Seg::K("metadata"),
                    Seg::K("tasks"),
                    Seg::I(1),
                    Seg::K("parent_id"),
                ],
                Value::Null,
            )
        },
        "metadata.tasks[1].parent_id differs",
        "project hierarchy changed",
    );
    defect(
        &mut checks,
        &mut defects,
        &mut failures,
        |r| {
            pop_at(
                r,
                &[
                    Seg::K("items"), Seg::I(3),
                    Seg::K("restored"),
                    Seg::K("metadata"),
                    Seg::K("tasks"),
                    Seg::I(1),
                    Seg::K("assignments"),
                ],
            )
        },
        "metadata.tasks[1].assignments has 0",
        "project assignment lost",
    );
    defect(
        &mut checks,
        &mut defects,
        &mut failures,
        |r| {
            set_at(
                r,
                &[
                    Seg::K("items"), Seg::I(4),
                    Seg::K("restored"),
                    Seg::K("metadata"),
                    Seg::K("attachments"),
                    Seg::I(0),
                    Seg::K("sha256"),
                ],
                json!(digest("other")),
            )
        },
        "metadata.attachments[0].sha256 differs",
        "Mail attachment hash changed",
    );
    defect(
        &mut checks,
        &mut defects,
        &mut failures,
        |r| {
            set_at(
                r,
                &[
                    Seg::K("items"), Seg::I(4),
                    Seg::K("restored"),
                    Seg::K("metadata"),
                    Seg::K("attachments"),
                    Seg::I(0),
                    Seg::K("classification"),
                ],
                json!("public"),
            )
        },
        "attachment `attachment-1` classification downgraded",
        "attachment classification downgraded",
    );
    defect(
        &mut checks,
        &mut defects,
        &mut failures,
        |r| {
            set_at(
                r,
                &[
                    Seg::K("items"), Seg::I(4),
                    Seg::K("restored"),
                    Seg::K("metadata"),
                    Seg::K("sent"),
                ],
                json!(true),
            )
        },
        "was sent during restore",
        "Mail sent during restore",
    );
    defect(
        &mut checks,
        &mut defects,
        &mut failures,
        |r| {
            push_at(
                r,
                &[
                    Seg::K("items"), Seg::I(4),
                    Seg::K("restored"),
                    Seg::K("metadata"),
                    Seg::K("attachments"),
                ],
                json!({
                    "id": "attachment-3",
                    "filename": "extra",
                    "mime": "text/plain",
                    "size": 1,
                    "sha256": digest("extra"),
                    "download_sha256": digest("extra"),
                    "classification": "restricted",
                }),
            )
        },
        "unexpected attachment",
        "unexpected attachment present",
    );
    defect(
        &mut checks,
        &mut defects,
        &mut failures,
        |r| remove_key_at(r, &[Seg::K("items"), Seg::I(0), Seg::K("checkpoint")], "classification"),
        "checkpoint `",
        "checkpoint classification absent",
    );
    defect(
        &mut checks,
        &mut defects,
        &mut failures,
        |r| {
            remove_key_at(
                r,
                &[
                    Seg::K("items"), Seg::I(4),
                    Seg::K("checkpoint"),
                    Seg::K("metadata"),
                    Seg::K("attachments"),
                    Seg::I(0),
                ],
                "download_sha256",
            )
        },
        "download_sha256 is missing",
        "checkpoint attachment field absent",
    );
    defect(
        &mut checks,
        &mut defects,
        &mut failures,
        |r| {
            set_at(
                r,
                &[Seg::K("items"), Seg::I(0), Seg::K("export"), Seg::K("fidelity")],
                json!("degraded"),
            )
        },
        "not `preserved`",
        "degraded export presented as a restore",
    );
    defect(
        &mut checks,
        &mut defects,
        &mut failures,
        |r| remove_key_at(r, &[Seg::K("items"), Seg::I(0), Seg::K("export")], "fidelity"),
        "fidelity is missing",
        "export fidelity absent",
    );
    defect(
        &mut checks,
        &mut defects,
        &mut failures,
        |r| {
            set_at(
                r,
                &[Seg::K("restore"), Seg::K("source_checkpoint_id")],
                json!("other-checkpoint"),
            )
        },
        "stale or mixed checkpoint",
        "restore came from another checkpoint",
    );
    defect(
        &mut checks,
        &mut defects,
        &mut failures,
        |r| {
            set_at(
                r,
                &[Seg::K("restore"), Seg::K("delivery_disabled")],
                json!(false),
            )
        },
        "delivery_disabled must be true",
        "delivery enabled during restore",
    );
    defect(
        &mut checks,
        &mut defects,
        &mut failures,
        |r| {
            if let Value::Object(map) = r {
                if let Some(Value::Array(items)) = map.get_mut("items") {
                    items.retain(|item| {
                        !matches!(
                            get(item, "kind"),
                            Some(Value::String(kind)) if kind == "project"
                        )
                    });
                }
            }
        },
        "required kind `project` is missing",
        "project checkpoint absent",
    );
    defect(
        &mut checks,
        &mut defects,
        &mut failures,
        |r| {
            let id0 = get_path(r, &[Seg::K("items"), Seg::I(0), Seg::K("id")]).cloned();
            if let (Some(id), Some(slot)) = (
                id0,
                get_path_mut(r, &[Seg::K("items"), Seg::I(1), Seg::K("id")]),
            ) {
                *slot = id;
            }
        },
        "is duplicated",
        "duplicated item id",
    );
    defect(
        &mut checks,
        &mut defects,
        &mut failures,
        |r| set_at(r, &[Seg::K("items")], json!([])),
        "items must be a non-empty list",
        "empty checkpoint",
    );
    defect(
        &mut checks,
        &mut defects,
        &mut failures,
        |r| set_at(r, &[Seg::K("schema")], json!("other")),
        "schema is",
        "unknown schema",
    );

    if !failures.is_empty() {
        for failure in &failures {
            eprintln!("self-test FAIL: {failure}");
        }
        return 1;
    }
    println!(
        "self-test: PASS ({checks} checks; clean checkpoint passes, {defects} defects fail)"
    );
    0
}

fn json_quote(text: &str) -> String {
    let mut out = String::new();
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || (c as u32) > 0x7e => {
                let code = c as u32;
                if code <= 0xffff {
                    out.push_str(&format!("\\u{code:04x}"));
                } else {
                    let adjusted = code - 0x10000;
                    let high = 0xd800 + (adjusted >> 10);
                    let low = 0xdc00 + (adjusted & 0x3ff);
                    out.push_str(&format!("\\u{high:04x}\\u{low:04x}"));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn push_indent(out: &mut String, level: usize) {
    for _ in 0..level {
        out.push_str("  ");
    }
}

fn write_string_array(items: &[String], level: usize, out: &mut String) {
    if items.is_empty() {
        out.push_str("[]");
        return;
    }
    out.push_str("[\n");
    for (index, item) in items.iter().enumerate() {
        push_indent(out, level + 1);
        out.push_str(&json_quote(item));
        if index + 1 < items.len() {
            out.push(',');
        }
        out.push('\n');
    }
    push_indent(out, level);
    out.push(']');
}

fn write_pretty(value: &Value, level: usize, out: &mut String) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(true) => out.push_str("true"),
        Value::Bool(false) => out.push_str("false"),
        Value::Number(number) => out.push_str(&number.to_string()),
        Value::String(text) => out.push_str(&json_quote(text)),
        Value::Array(items) => {
            if items.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push_str("[\n");
            for (index, item) in items.iter().enumerate() {
                push_indent(out, level + 1);
                write_pretty(item, level + 1, out);
                if index + 1 < items.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            push_indent(out, level);
            out.push(']');
        }
        Value::Object(map) => {
            if map.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push_str("{\n");
            let count = map.len();
            for (index, (key, item)) in map.iter().enumerate() {
                push_indent(out, level + 1);
                out.push_str(&json_quote(key));
                out.push_str(": ");
                write_pretty(item, level + 1, out);
                if index + 1 < count {
                    out.push(',');
                }
                out.push('\n');
            }
            push_indent(out, level);
            out.push('}');
        }
    }
}

fn result_to_json(result: &EvalResult) -> String {
    let mut out = String::new();
    out.push_str("{\n");
    out.push_str("  \"schema\": ");
    out.push_str(&json_quote(SCHEMA));
    out.push_str(",\n  \"passed\": ");
    out.push_str(if result.passed { "true" } else { "false" });
    out.push_str(",\n  \"findings\": ");
    write_string_array(&result.findings, 1, &mut out);
    out.push_str(",\n  \"counts\": {\n");
    out.push_str(&format!("    \"items\": {},\n", result.counts.items));
    out.push_str(&format!(
        "    \"surfaces\": {},\n",
        result.counts.surfaces
    ));
    out.push_str(&format!(
        "    \"attachments\": {},\n",
        result.counts.attachments
    ));
    out.push_str("    \"kinds\": ");
    write_string_array(&result.counts.kinds, 2, &mut out);
    out.push_str("\n  },\n  \"items\": ");
    if result.items.is_empty() {
        out.push_str("[]");
    } else {
        out.push_str("[\n");
        for (index, item) in result.items.iter().enumerate() {
            out.push_str("    {\n");
            out.push_str("      \"id\": ");
            out.push_str(&json_quote(&item.id));
            out.push_str(",\n      \"kind\": ");
            write_pretty(&item.kind, 3, &mut out);
            out.push_str(",\n      \"passed\": ");
            out.push_str(if item.passed { "true" } else { "false" });
            out.push_str(",\n      \"findings\": ");
            write_string_array(&item.findings, 3, &mut out);
            out.push_str("\n    }");
            if index + 1 < result.items.len() {
                out.push(',');
            }
            out.push('\n');
        }
        out.push_str("  ]");
    }
    out.push_str("\n}");
    out
}

struct Cli {
    help: bool,
    self_test: bool,
    manifest: Option<String>,
    report: Option<String>,
    json: Option<String>,
}

fn parse_args(args: &[String]) -> Result<Cli, String> {
    let mut cli = Cli {
        help: false,
        self_test: false,
        manifest: None,
        report: None,
        json: None,
    };
    let mut index = 0usize;
    while index < args.len() {
        let arg = match args.get(index) {
            Some(arg) => arg.as_str(),
            None => break,
        };
        if arg == "-h" || arg == "--help" {
            cli.help = true;
            index += 1;
        } else if arg == "--self-test" {
            cli.self_test = true;
            index += 1;
        } else if let Some(value) = arg.strip_prefix("--manifest=") {
            cli.manifest = Some(value.to_string());
            index += 1;
        } else if let Some(value) = arg.strip_prefix("--report=") {
            cli.report = Some(value.to_string());
            index += 1;
        } else if let Some(value) = arg.strip_prefix("--json=") {
            cli.json = Some(value.to_string());
            index += 1;
        } else if arg == "--manifest" || arg == "--report" || arg == "--json" {
            let value = match args.get(index + 1) {
                Some(value) => value.clone(),
                None => return Err(format!("argument {arg}: expected one argument")),
            };
            match arg {
                "--manifest" => cli.manifest = Some(value),
                "--report" => cli.report = Some(value),
                _ => cli.json = Some(value),
            }
            index += 2;
        } else {
            return Err(format!("unrecognized arguments: {arg}"));
        }
    }
    Ok(cli)
}

fn usage_error(message: &str) -> i32 {
    eprintln!(
        "usage: check_recovered_content.py [-h] [--self-test] [--manifest MANIFEST]\n\
                                 [--report REPORT] [--json JSON]"
    );
    eprintln!("check_recovered_content.py: error: {message}");
    2
}

fn print_help() {
    println!(
        "usage: check_recovered_content.py [-h] [--self-test] [--manifest MANIFEST]\n\
                                 [--report REPORT] [--json JSON]\n\n\
Verify recovered Office, Project and Mail metadata (#3737).\n\n\
options:\n\
  -h, --help            show this help message and exit\n\
  --self-test           prove the checks offline\n\
  --manifest MANIFEST   checkpoint + restored + export JSON record\n\
  --report REPORT       write a Markdown report\n\
  --json JSON           write the result as JSON"
    );
}

fn load(path: &str) -> Result<Value, String> {
    let file = Path::new(path);
    if !file.is_file() {
        return Err(format!("manifest not found: {path}"));
    }
    let bytes = fs::read(file).map_err(|error| format!("manifest is not valid JSON: {error}"))?;
    let text = String::from_utf8(bytes)
        .map_err(|error| format!("manifest is not valid JSON: {error}"))?;
    let record: Value = serde_json::from_str(&text)
        .map_err(|error| format!("manifest is not valid JSON: {error}"))?;
    if !record.is_object() {
        return Err("manifest must be a JSON object".to_string());
    }
    Ok(record)
}

pub(crate) fn run_cli(args: &[String]) -> i32 {
    let cli = match parse_args(args) {
        Ok(cli) => cli,
        Err(message) => return usage_error(&message),
    };
    if cli.help {
        print_help();
        return 0;
    }
    if cli.self_test {
        return if self_test() == 0 { 0 } else { 1 };
    }
    let manifest = match cli.manifest {
        Some(value) if !value.is_empty() => value,
        _ => return usage_error("--manifest is required (or use --self-test)"),
    };
    let result = match load(&manifest) {
        Ok(record) => evaluate(&record),
        Err(error) => {
            eprintln!("error: {error}");
            return 2;
        }
    };
    if let Some(json_path) = cli.json {
        if let Err(error) = fs::write(&json_path, result_to_json(&result)) {
            eprintln!("error: {error}");
            return 2;
        }
    }
    if let Some(report_path) = cli.report {
        let path = Path::new(&report_path);
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                if let Err(error) = fs::create_dir_all(parent) {
                    eprintln!("error: {error}");
                    return 2;
                }
            }
        }
        if let Err(error) = fs::write(path, render_report(&result)) {
            eprintln!("error: {error}");
            return 2;
        }
        println!("report: {report_path}");
    }
    let verdict = if result.passed { "PASS" } else { "FAIL" };
    println!(
        "recovered content: {verdict} ({} item(s), {} surface(s), {} attachment(s), {} finding(s))",
        result.counts.items,
        result.counts.surfaces,
        result.counts.attachments,
        result.findings.len()
    );
    for finding in &result.findings {
        eprintln!("FAIL: {finding}");
    }
    if result.passed { 0 } else { 1 }
}

#[cfg(test)]
#[path = "recovered_tests.rs"]
mod tests;
