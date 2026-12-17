//! Office large-file memory gate (#2530).
//!
//! Port of scripts/check_office_memory.py. Validates the `office_memory`
//! declaration in ops/office-slo.yaml and, when --snapshot is supplied,
//! enforces measured RSS ceilings and soak policy. Exit codes: 0 valid and all
//! measured budgets met, 1 a problem or breach, 2 unusable config/snapshot.

use serde_json::{json, Map, Value};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const KINDS: [&str; 3] = ["docx", "xlsx", "pptx"];
const RATCHET_CEILINGS_MB: [(&str, f64); 3] = [
    ("docs-large", 900.0),
    ("sheets-large", 1200.0),
    ("slides-large", 1100.0),
];
const MEASURED_FIELDS: [&str; 6] = [
    "peak_rss_mb",
    "baseline_rss_mb",
    "return_rss_mb",
    "cycles",
    "session_cache_growth_mb",
    "events_with_content",
];
const ACCEPTANCE_CASES: [(&str, f64, i64); 3] =
    [("docx", 25.0, 2530), ("xlsx", 25.0, 2530), ("pptx", 50.0, 2530)];
const MARKER: &str = "SYNTHETIC-CORPUS-GENERATEDBOTS-NOT-REAL-DATA";
const VOCABULARY: [&str; 7] = ["alpha", "bravo", "delta", "echo", "foxtrot", "gamma", "lambda"];

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn default_config() -> PathBuf {
    repo_root().join("ops").join("office-slo.yaml")
}

// ---------- YAML subset loader (mirrors slo_common.parse_simple_yaml) ----------

fn strip_comment(line: &str) -> String {
    let chars: Vec<char> = line.chars().collect();
    let mut out = String::new();
    let mut quoted = false;
    for (index, &ch) in chars.iter().enumerate() {
        if ch == '"' {
            quoted = !quoted;
        }
        if ch == '#' && !quoted && (index == 0 || matches!(chars[index - 1], ' ' | '\t')) {
            break;
        }
        out.push(ch);
    }
    out.trim_end().to_string()
}

fn scalar(token: &str) -> Value {
    let token = token.trim();
    let chars: Vec<char> = token.chars().collect();
    if chars.len() >= 2
        && chars[0] == chars[chars.len() - 1]
        && (chars[0] == '"' || chars[0] == '\'')
    {
        let inner: String = chars[1..chars.len() - 1].iter().collect();
        return Value::String(inner);
    }
    let lowered = token.to_lowercase();
    if lowered == "true" {
        return Value::Bool(true);
    }
    if lowered == "false" {
        return Value::Bool(false);
    }
    if lowered == "null" || lowered == "~" || token.is_empty() {
        return Value::Null;
    }
    if token.starts_with('[') && token.ends_with(']') {
        let inner = token[1..token.len() - 1].trim();
        if inner.is_empty() {
            return Value::Array(Vec::new());
        }
        return Value::Array(inner.split(',').map(scalar).collect());
    }
    if let Ok(value) = token.parse::<i64>() {
        return Value::Number(value.into());
    }
    if let Ok(value) = token.parse::<f64>() {
        if let Some(number) = serde_json::Number::from_f64(value) {
            return Value::Number(number);
        }
    }
    Value::String(token.to_string())
}

fn parse_block(
    lines: &[(usize, String)],
    index: &mut usize,
    indent: usize,
) -> Result<Value, String> {
    if *index >= lines.len() {
        return Ok(json!({}));
    }
    if lines[*index].1.starts_with("- ") {
        let mut items = Vec::new();
        while *index < lines.len()
            && lines[*index].0 == indent
            && lines[*index].1.starts_with("- ")
        {
            let content = lines[*index].1[2..].trim().to_string();
            *index += 1;
            let Some((key_part, value_part)) = content.split_once(':') else {
                items.push(scalar(&content));
                continue;
            };
            let key = key_part.trim().to_string();
            let mut item = Map::new();
            if !value_part.trim().is_empty() {
                item.insert(key, scalar(value_part));
            } else if *index < lines.len() && lines[*index].0 > indent {
                let nested_indent = lines[*index].0;
                let nested = parse_block(lines, index, nested_indent)?;
                item.insert(key, nested);
            } else {
                item.insert(key, Value::Null);
            }
            while *index < lines.len() && lines[*index].0 > indent {
                let nested_indent = lines[*index].0;
                let nested = parse_block(lines, index, nested_indent)?;
                if let Value::Object(map) = nested {
                    for (k, v) in map {
                        item.insert(k, v);
                    }
                } else {
                    break;
                }
            }
            items.push(Value::Object(item));
        }
        return Ok(Value::Array(items));
    }
    let mut mapping = Map::new();
    while *index < lines.len()
        && lines[*index].0 == indent
        && !lines[*index].1.starts_with("- ")
    {
        let line = lines[*index].1.clone();
        let Some((key_part, value_part)) = line.split_once(':') else {
            return Err(format!("expected 'key: value', got '{line}'"));
        };
        let key = key_part.trim().to_string();
        *index += 1;
        if !value_part.trim().is_empty() {
            mapping.insert(key, scalar(value_part));
        } else if *index < lines.len() && lines[*index].0 > indent {
            let nested_indent = lines[*index].0;
            let nested = parse_block(lines, index, nested_indent)?;
            mapping.insert(key, nested);
        } else {
            mapping.insert(key, Value::Null);
        }
    }
    Ok(Value::Object(mapping))
}

fn parse_simple_yaml(text: &str) -> Result<Value, String> {
    let mut lines: Vec<(usize, String)> = Vec::new();
    for raw in text.lines() {
        if raw.trim().is_empty() || raw.trim_start().starts_with('#') {
            continue;
        }
        let stripped = strip_comment(raw);
        if stripped.trim().is_empty() {
            continue;
        }
        let indent = stripped.len() - stripped.trim_start_matches(' ').len();
        lines.push((indent, stripped.trim().to_string()));
    }
    let mut index = 0usize;
    let first_indent = lines.first().map(|line| line.0).unwrap_or(0);
    let parsed = parse_block(&lines, &mut index, first_indent)?;
    if !parsed.is_object() {
        return Err("the SLO config must be a mapping at the top level".to_string());
    }
    Ok(parsed)
}

fn extract_section(text: &str, key: &str) -> Result<String, String> {
    let lines: Vec<&str> = text.lines().collect();
    let target = format!("{key}:");
    let starts: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| line.trim() == target.as_str())
        .map(|(index, _)| index)
        .collect();
    if starts.len() != 1 {
        return Err(format!("expected exactly one top-level '{key}' block"));
    }
    let start = starts[0];
    let mut stop = lines.len();
    for (offset, line) in lines.iter().enumerate().skip(start + 1) {
        let leading_space = line.chars().next().map(|ch| ch.is_whitespace()).unwrap_or(false);
        if !line.trim().is_empty() && !leading_space {
            stop = offset;
            break;
        }
    }
    Ok(lines[start..stop].join("\n"))
}

fn load_config(path: &Path) -> Result<Value, String> {
    let text = fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let section = extract_section(&text, "office_memory")?;
    let parsed = parse_simple_yaml(&section)?;
    match parsed.get("office_memory") {
        Some(Value::Object(map)) => Ok(Value::Object(map.clone())),
        _ => Err(format!("{}: missing 'office_memory' mapping", path.display())),
    }
}

fn load_snapshot(path: &Path) -> Result<Value, String> {
    let text = fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let snapshot: Value = serde_json::from_str(&text)
        .map_err(|error| format!("{}: invalid JSON: {error}", path.display()))?;
    let cases_ok = snapshot
        .get("cases")
        .map(Value::is_object)
        .unwrap_or(false);
    if !snapshot.is_object() || !cases_ok {
        return Err(format!("{}: expected an object with a 'cases' object", path.display()));
    }
    Ok(snapshot)
}

// ---------- Validation ----------

fn number_f64(value: Option<&Value>) -> Option<f64> {
    match value {
        Some(Value::Number(number)) => number.as_f64(),
        _ => None,
    }
}

fn number_eq_int(value: Option<&Value>, expected: i64) -> bool {
    number_f64(value).map(|n| n == expected as f64).unwrap_or(false)
}

fn is_bool(value: Option<&Value>, expected: bool) -> bool {
    matches!(value, Some(Value::Bool(flag)) if *flag == expected)
}

fn integer_value(value: Option<&Value>) -> Option<i64> {
    match value {
        Some(Value::Number(number)) => {
            if let Some(i) = number.as_i64() {
                Some(i)
            } else {
                number.as_u64().and_then(|u| i64::try_from(u).ok())
            }
        }
        _ => None,
    }
}

fn fmt_f64_py(value: f64) -> String {
    if value.is_nan() {
        return "nan".to_string();
    }
    if value.is_infinite() {
        return if value < 0.0 { "-inf".to_string() } else { "inf".to_string() };
    }
    let text = format!("{value}");
    if !text.contains('.') && !text.contains('e') && !text.contains('E') {
        format!("{text}.0")
    } else {
        text
    }
}

fn fmt_number(value: &Value) -> String {
    match value {
        Value::Number(number) => {
            if let Some(i) = number.as_i64() {
                i.to_string()
            } else if let Some(u) = number.as_u64() {
                u.to_string()
            } else if let Some(f) = number.as_f64() {
                fmt_f64_py(f)
            } else {
                number.to_string()
            }
        }
        other => fmt_py_value(other),
    }
}

fn fmt_py_value(value: &Value) -> String {
    match value {
        Value::Null => "None".to_string(),
        Value::Bool(true) => "True".to_string(),
        Value::Bool(false) => "False".to_string(),
        Value::String(text) => text.clone(),
        Value::Number(_) => fmt_number(value),
        other => other.to_string(),
    }
}

fn py_str_list(items: &[String]) -> String {
    let rendered: Vec<String> = items
        .iter()
        .map(|item| format!("'{}'", item.replace('\\', "\\\\").replace('\'', "\\'")))
        .collect();
    format!("[{}]", rendered.join(", "))
}

fn validate_config(config: &Value) -> Vec<String> {
    let mut problems = Vec::new();
    if !number_eq_int(config.get("issue"), 2530) {
        problems.push("office_memory.issue must be 2530".to_string());
    }
    let corpus = config.get("corpus");
    let admission = config.get("admission");
    let ceilings = config.get("rss_ceilings_mb");
    let soak = config.get("soak");
    let events = config.get("events");
    if !corpus.map(Value::is_object).unwrap_or(false) {
        problems.push("office_memory.corpus is missing".to_string());
    }
    if !admission.map(Value::is_object).unwrap_or(false) {
        problems.push("office_memory.admission is missing".to_string());
    }
    if !ceilings.map(Value::is_object).unwrap_or(false) {
        problems.push("office_memory.rss_ceilings_mb is missing".to_string());
    }
    if !soak.map(Value::is_object).unwrap_or(false) {
        problems.push("office_memory.soak is missing".to_string());
    }
    if !events.map(Value::is_object).unwrap_or(false) {
        problems.push("office_memory.events is missing".to_string());
    }
    if !corpus.map(Value::is_object).unwrap_or(false)
        || !admission.map(Value::is_object).unwrap_or(false)
        || !ceilings.map(Value::is_object).unwrap_or(false)
        || !soak.map(Value::is_object).unwrap_or(false)
        || !events.map(Value::is_object).unwrap_or(false)
    {
        return problems;
    }
    let empty = Map::new();
    let corpus = corpus.and_then(Value::as_object).unwrap_or(&empty);
    let admission = admission.and_then(Value::as_object).unwrap_or(&empty);
    let ceilings = ceilings.and_then(Value::as_object).unwrap_or(&empty);
    let soak = soak.and_then(Value::as_object).unwrap_or(&empty);
    let events = events.and_then(Value::as_object).unwrap_or(&empty);

    if !is_bool(corpus.get("synthetic_only"), true) {
        problems.push("corpus.synthetic_only must be true (no real client data)".to_string());
    }
    if !integer_value(corpus.get("seed")).map(|seed| seed >= 0).unwrap_or(false) {
        problems.push("corpus.seed must be a non-negative integer".to_string());
    }
    let low_value = number_f64(corpus.get("min_size_mb"));
    let high_value = number_f64(corpus.get("max_size_mb"));
    let bounds = match (low_value, high_value) {
        (Some(low), Some(high)) if low > 0.0 && low < high => Some((low, high)),
        _ => None,
    };
    if bounds.is_none() {
        problems.push("corpus.min_size_mb/max_size_mb must be positive and ordered".to_string());
    } else if let Some((low, high)) = bounds {
        if low != 5.0 || high != 100.0 {
            problems.push("corpus size policy must be the declared 5-100 MB range".to_string());
        }
    }

    let cases = match corpus.get("cases") {
        Some(Value::Array(items)) if !items.is_empty() => items,
        _ => {
            problems.push("corpus.cases must be a non-empty list".to_string());
            return problems;
        }
    };
    let mut ids: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for case in cases {
        let Some(record) = case.as_object() else {
            problems.push("every corpus case must be a mapping".to_string());
            continue;
        };
        let identifier = record.get("id");
        let kind = record.get("kind");
        let size = record.get("size_mb");
        let id_display = identifier.map(fmt_py_value).unwrap_or_else(|| "None".to_string());
        if let Some(id) = identifier.and_then(Value::as_str).filter(|s| !s.is_empty()) {
            if ids.contains(id) {
                problems.push(format!("duplicate corpus case id: {id}"));
            } else {
                ids.insert(id.to_string());
            }
        } else {
            problems.push("every corpus case needs a non-empty id".to_string());
        }
        let kind_ok = kind
            .and_then(Value::as_str)
            .map(|text| KINDS.contains(&text))
            .unwrap_or(false);
        if !kind_ok {
            problems.push(format!(
                "case {id_display}: kind must be one of ('docx', 'xlsx', 'pptx')"
            ));
        }
        let size_ok = match (number_f64(size), bounds) {
            (None, _) => false,
            (Some(_), None) => true,
            (Some(value), Some((low, high))) => value >= low && value <= high,
        };
        if !size_ok {
            problems.push(format!("case {id_display}: size_mb outside the corpus policy"));
        }
    }

    let ceiling_keys: std::collections::BTreeSet<String> =
        ceilings.keys().cloned().collect();
    if ceiling_keys != ids {
        let keys: Vec<String> = ceiling_keys.iter().cloned().collect();
        let id_list: Vec<String> = ids.iter().cloned().collect();
        problems.push(format!(
            "rss_ceilings_mb keys {} must match case ids {}",
            py_str_list(&keys),
            py_str_list(&id_list)
        ));
    }
    for (identifier, ceiling) in ceilings {
        let positive = number_f64(Some(ceiling)).map(|value| value > 0.0).unwrap_or(false);
        if !positive {
            problems.push(format!("ceiling for {identifier} must be a positive number"));
        }
    }
    for (identifier, expected) in RATCHET_CEILINGS_MB {
        match ceilings.get(identifier).and_then(|value| number_f64(Some(value))) {
            Some(actual) if actual > expected => problems.push(format!(
                "rss_ceilings_mb.{identifier} loosened: {} MB exceeds shrink-only ratchet {} MB",
                fmt_f64_py(actual),
                fmt_f64_py(expected)
            )),
            Some(_) => {}
            None => problems.push(format!(
                "rss_ceilings_mb.{identifier} has no shrink-only ratchet ceiling"
            )),
        }
    }

    match admission.get("peak_multiplier").and_then(Value::as_object) {
        Some(multipliers) => {
            let declared: std::collections::BTreeSet<&str> =
                multipliers.keys().map(String::as_str).collect();
            let expected: std::collections::BTreeSet<&str> = KINDS.iter().copied().collect();
            if declared != expected {
                problems.push("admission.peak_multiplier must declare every Office kind".to_string());
            } else {
                for (kind, multiplier) in multipliers {
                    let positive = number_f64(Some(multiplier))
                        .map(|value| value > 0.0)
                        .unwrap_or(false);
                    if !positive {
                        problems.push(format!(
                            "admission.peak_multiplier.{kind} must be positive"
                        ));
                    }
                }
            }
        }
        None => problems.push("admission.peak_multiplier must declare every Office kind".to_string()),
    }
    if !number_eq_int(admission.get("max_concurrent_per_class"), 1) {
        problems.push(
            "admission.max_concurrent_per_class must be 1 (one heavy job per class)".to_string(),
        );
    }
    if !is_bool(admission.get("queue_observable"), true) {
        problems.push("admission.queue_observable must be true".to_string());
    }

    if !number_eq_int(soak.get("cycles"), 20) {
        problems.push("soak.cycles must be 20".to_string());
    }
    if !number_f64(soak.get("rss_return_tolerance_pct"))
        .map(|value| value > 0.0)
        .unwrap_or(false)
    {
        problems.push("soak.rss_return_tolerance_pct must be positive".to_string());
    }
    if !number_f64(soak.get("max_session_cache_growth_mb"))
        .map(|value| value >= 0.0)
        .unwrap_or(false)
    {
        problems.push("soak.max_session_cache_growth_mb must be non-negative".to_string());
    }
    if soak.get("evidence").and_then(Value::as_str) != Some("runtime-uat-required") {
        problems.push("soak.evidence must be 'runtime-uat-required' (no fabricated PASS)".to_string());
    }
    if !is_bool(events.get("structured"), true) {
        problems.push("events.structured must be true".to_string());
    }
    if !is_bool(events.get("include_document_content"), false) {
        problems.push("events.include_document_content must be false".to_string());
    }
    problems
}

// ---------- Snapshot evaluation and reporting ----------

fn evaluate_snapshot(config: &Value, snapshot: &Value) -> Result<Value, String> {
    let ceilings = config
        .get("rss_ceilings_mb")
        .and_then(Value::as_object)
        .ok_or_else(|| "rss_ceilings_mb is missing".to_string())?;
    let soak = config
        .get("soak")
        .and_then(Value::as_object)
        .ok_or_else(|| "soak is missing".to_string())?;
    let tolerance = number_f64(soak.get("rss_return_tolerance_pct"))
        .ok_or_else(|| "soak.rss_return_tolerance_pct is not numeric".to_string())?;
    let max_growth = number_f64(soak.get("max_session_cache_growth_mb"))
        .ok_or_else(|| "soak.max_session_cache_growth_mb is not numeric".to_string())?;
    let required_cycles = number_f64(soak.get("cycles"))
        .ok_or_else(|| "soak.cycles is not numeric".to_string())? as i64;
    let measured = snapshot
        .get("cases")
        .and_then(Value::as_object)
        .ok_or_else(|| "snapshot cases is not an object".to_string())?;
    let mut results: Vec<Value> = Vec::new();
    let mut breaches: Vec<Value> = Vec::new();
    let mut entries: Vec<(&String, &Value)> = ceilings.iter().collect();
    entries.sort_by(|left, right| left.0.cmp(right.0));

    for (identifier, ceiling_value) in entries {
        let entry = match measured.get(identifier).and_then(Value::as_object) {
            Some(record) => record,
            None => {
                breaches.push(json!({"case": identifier, "detail": "no measured case data"}));
                continue;
            }
        };
        let mut problems: Vec<String> = Vec::new();
        let mut values: std::collections::BTreeMap<&str, f64> = std::collections::BTreeMap::new();
        for field in MEASURED_FIELDS {
            match number_f64(entry.get(field)) {
                Some(value) => {
                    values.insert(field, value);
                }
                None => problems.push(format!("missing numeric {field}")),
            }
        }
        if !problems.is_empty() {
            breaches.push(json!({"case": identifier, "detail": problems.join("; ")}));
            continue;
        }
        let peak = values.get("peak_rss_mb").copied().unwrap_or(0.0);
        let baseline = values.get("baseline_rss_mb").copied().unwrap_or(0.0);
        let returned = values.get("return_rss_mb").copied().unwrap_or(0.0);
        let cycles = values.get("cycles").copied().unwrap_or(0.0);
        let growth = values
            .get("session_cache_growth_mb")
            .copied()
            .unwrap_or(0.0);
        let events = values.get("events_with_content").copied().unwrap_or(0.0);
        let ceiling = number_f64(Some(ceiling_value))
            .ok_or_else(|| format!("ceiling for {identifier} is not numeric"))?;
        if peak > ceiling {
            problems.push(format!(
                "peak RSS {} MB exceeds ceiling {} MB",
                fmt_f64_py(peak),
                fmt_number(ceiling_value)
            ));
        }
        if cycles < required_cycles as f64 {
            problems.push(format!(
                "only {} soak cycles, need {required_cycles}",
                cycles as i64
            ));
        }
        if baseline > 0.0 {
            let allowed = baseline * (1.0 + tolerance / 100.0);
            if returned > allowed {
                problems.push(format!(
                    "RSS returned to {} MB, over {:.1} MB ({:.0}% of {} MB)",
                    fmt_f64_py(returned),
                    allowed,
                    tolerance,
                    fmt_f64_py(baseline)
                ));
            }
        } else {
            problems.push("baseline_rss_mb must be positive".to_string());
        }
        if growth > max_growth {
            problems.push(format!(
                "session cache grew {} MB, over {} MB",
                fmt_f64_py(growth),
                fmt_f64_py(max_growth)
            ));
        }
        if events != 0.0 {
            problems.push("a structured event included document content".to_string());
        }
        let met = problems.is_empty();
        results.push(json!({
            "case": identifier,
            "peak_rss_mb": peak,
            "ceiling_mb": ceiling,
            "cycles": cycles as i64,
            "met": met,
        }));
        if !met {
            breaches.push(json!({"case": identifier, "detail": problems.join("; ")}));
        }
    }

    let ok = breaches.is_empty();
    Ok(json!({
        "ok": ok,
        "checked": results.len(),
        "cases": results,
        "breaches": breaches,
        "verdict": if ok { "PASS" } else { "FAIL" },
    }))
}

fn render(report: &Value) -> String {
    let checked = report.get("checked").and_then(Value::as_u64).unwrap_or(0);
    let breaches = report
        .get("breaches")
        .and_then(Value::as_array)
        .map(Vec::len)
        .unwrap_or(0);
    let mut lines = vec![format!(
        "Office RSS gate: checked={checked} breaches={breaches}"
    )];
    if let Some(cases) = report.get("cases").and_then(Value::as_array) {
        for case in cases {
            let met = case.get("met").and_then(Value::as_bool).unwrap_or(false);
            let status = if met { "PASS" } else { "FAIL" };
            let name = case.get("case").and_then(Value::as_str).unwrap_or("");
            let peak = case.get("peak_rss_mb").and_then(Value::as_f64).unwrap_or(0.0);
            let ceiling = case.get("ceiling_mb").and_then(Value::as_f64).unwrap_or(0.0);
            let cycles = case.get("cycles").and_then(Value::as_i64).unwrap_or(0);
            lines.push(format!(
                "  {status} {name}: peak {} MB (ceiling {} MB), {cycles} soak cycles",
                fmt_f64_py(peak),
                fmt_f64_py(ceiling)
            ));
        }
    }
    if let Some(items) = report.get("breaches").and_then(Value::as_array) {
        for breach in items {
            let name = breach.get("case").and_then(Value::as_str).unwrap_or("");
            let detail = breach.get("detail").and_then(Value::as_str).unwrap_or("");
            lines.push(format!("  BREACH {name}: {detail}"));
        }
    }
    let verdict = report
        .get("verdict")
        .and_then(Value::as_str)
        .unwrap_or("FAIL");
    lines.push(format!("RESULT: {verdict}"));
    lines.join("\n")
}

// ---------- Synthetic corpus helpers (self-test only) ----------

fn resolve_size_mb(value: f64) -> Result<f64, String> {
    if !(value >= 5.0 && value <= 100.0) {
        return Err(format!(
            "size {} MB is outside the #2530 corpus policy [5, 100] MB",
            fmt_f64_py(value)
        ));
    }
    Ok(value)
}

fn members(kind: &str) -> Option<&'static [&'static str; 5]> {
    match kind {
        "docx" => Some(&[
            "[Content_Types].xml",
            "_rels/.rels",
            "docProps/core.xml",
            "word/document.xml",
            "word/media/corpus.bin",
        ]),
        "xlsx" => Some(&[
            "[Content_Types].xml",
            "_rels/.rels",
            "xl/workbook.xml",
            "xl/worksheets/sheet1.xml",
            "xl/media/corpus.bin",
        ]),
        "pptx" => Some(&[
            "[Content_Types].xml",
            "_rels/.rels",
            "ppt/presentation.xml",
            "ppt/slides/slide1.xml",
            "ppt/media/corpus.bin",
        ]),
        _ => None,
    }
}

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn bytes(&mut self, len: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(len);
        while out.len() < len {
            let block = self.next_u64().to_le_bytes();
            let take = (len - out.len()).min(block.len());
            out.extend_from_slice(&block[..take]);
        }
        out
    }
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0xedb8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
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
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut message = data.to_vec();
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in message.chunks(64) {
        let mut w = [0u32; 64];
        for (index, word) in w.iter_mut().take(16).enumerate() {
            let offset = index * 4;
            *word = u32::from_be_bytes([
                chunk[offset],
                chunk[offset + 1],
                chunk[offset + 2],
                chunk[offset + 3],
            ]);
        }
        for index in 16..64 {
            let s0 = w[index - 15].rotate_right(7)
                ^ w[index - 15].rotate_right(18)
                ^ (w[index - 15] >> 3);
            let s1 = w[index - 2].rotate_right(17)
                ^ w[index - 2].rotate_right(19)
                ^ (w[index - 2] >> 10);
            w[index] = w[index - 16]
                .wrapping_add(s0)
                .wrapping_add(w[index - 7])
                .wrapping_add(s1);
        }
        let mut a = h[0];
        let mut b = h[1];
        let mut c = h[2];
        let mut d = h[3];
        let mut e = h[4];
        let mut f = h[5];
        let mut g = h[6];
        let mut hh = h[7];
        for index in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[index])
                .wrapping_add(w[index]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    h.iter().map(|word| format!("{word:08x}")).collect()
}

fn xml_parts(kind: &str, names: &[&str; 5], rng: &mut Rng, rows: usize) -> Vec<Vec<u8>> {
    let mut parts = Vec::new();
    for name in &names[..4] {
        let mut body = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<!-- {MARKER} -->\n"
        );
        for row in 0..rows {
            let pick = (rng.next_u64() % VOCABULARY.len() as u64) as usize;
            let word = VOCABULARY.get(pick).copied().unwrap_or("alpha");
            body.push_str(&format!(
                "<{kind}Part name=\"{name}\" row=\"{row}\">{MARKER} {row} {word}</{kind}Part>\n"
            ));
        }
        parts.push(body.into_bytes());
    }
    parts
}

fn build_zip(names: &[&str; 5], parts: &[Vec<u8>], blob: &[u8]) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    let mut central: Vec<u8> = Vec::new();
    let mut offsets: Vec<u32> = Vec::new();
    for (index, name) in names.iter().enumerate() {
        let data: &[u8] = match parts.get(index) {
            Some(part) => part.as_slice(),
            None => blob,
        };
        offsets.push(out.len() as u32);
        let crc = crc32(data);
        let size = data.len() as u32;
        out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&33u16.to_le_bytes());
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(data);
    }
    let central_offset = out.len() as u32;
    for (index, name) in names.iter().enumerate() {
        let data: &[u8] = match parts.get(index) {
            Some(part) => part.as_slice(),
            None => blob,
        };
        let crc = crc32(data);
        let size = data.len() as u32;
        central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&33u16.to_le_bytes());
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&(name.len() as u16).to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&(0o644u32 << 16).to_le_bytes());
        let offset = offsets.get(index).copied().unwrap_or(0);
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name.as_bytes());
    }
    let central_size = central.len() as u32;
    out.extend_from_slice(&central);
    let count = names.len() as u16;
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&central_size.to_le_bytes());
    out.extend_from_slice(&central_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

fn build_payload(kind: &str, target: usize, seed: i64, path: &Path) -> Result<String, String> {
    if !KINDS.contains(&kind) {
        return Err(format!("unsupported kind '{kind}'; expected one of docx/xlsx/pptx"));
    }
    if target < 4096 {
        return Err(format!(
            "target_bytes {target} is too small for an OOXML skeleton"
        ));
    }
    if seed < 0 {
        return Err("seed must be non-negative".to_string());
    }
    let names = members(kind).ok_or_else(|| format!("unsupported kind {kind}"))?;
    let rows = (target / 8192).clamp(4, 400);
    let mut rng = Rng::new(seed as u64);
    let parts = xml_parts(kind, names, &mut rng, rows);
    let overhead: usize = names.iter().map(|name| 76 + 2 * name.len()).sum::<usize>() + 22;
    let fixed: usize = parts.iter().map(Vec::len).sum::<usize>() + overhead;
    if target <= fixed {
        return Err(format!(
            "target_bytes {target} cannot hold the {kind} skeleton"
        ));
    }
    let blob = rng.bytes(target - fixed);
    let bytes = build_zip(names, &parts, &blob);
    if bytes.len() != target {
        return Err(format!("wrote {} bytes, expected {target}", bytes.len()));
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    fs::write(path, &bytes).map_err(|error| format!("{}: {error}", path.display()))?;
    let actual = fs::metadata(path)
        .map_err(|error| format!("{}: {error}", path.display()))?
        .len() as usize;
    if actual != target {
        return Err(format!("{}: wrote {actual} bytes, expected {target}", path.display()));
    }
    Ok(sha256_hex(&bytes))
}

// ---------- Self-test ----------

struct SelfTest {
    checks: usize,
    failures: Vec<String>,
}

impl SelfTest {
    fn new() -> Self {
        Self {
            checks: 0,
            failures: Vec::new(),
        }
    }

    fn check(&mut self, condition: bool, label: &str) {
        self.checks += 1;
        if !condition {
            self.failures.push(label.to_string());
        }
    }

    fn rejects<T>(&mut self, label: &str, result: Result<T, String>) {
        self.check(result.is_err(), label);
    }
}

fn with_case_field(good: &Value, first: &str, field: &str, value: Value) -> Result<Value, String> {
    let mut clone = good.clone();
    let cases = clone
        .get_mut("cases")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| "good snapshot has no cases object".to_string())?;
    let entry = cases
        .get_mut(first)
        .and_then(Value::as_object_mut)
        .ok_or_else(|| format!("good snapshot has no case {first}"))?;
    entry.insert(field.to_string(), value);
    Ok(clone)
}

fn breach_contains(report: &Value, needle: &str) -> bool {
    report
        .get("breaches")
        .and_then(Value::as_array)
        .map(|breaches| {
            breaches.iter().any(|breach| {
                breach
                    .get("detail")
                    .and_then(Value::as_str)
                    .map(|detail| detail.contains(needle))
                    .unwrap_or(false)
            })
        })
        .unwrap_or(false)
}

fn report_ok(report: &Value) -> bool {
    report.get("ok").and_then(Value::as_bool).unwrap_or(false)
}

fn run_self_test_checks(config_path: &Path, st: &mut SelfTest) -> Result<(), String> {
    let config = load_config(config_path)?;
    st.check(
        validate_config(&config).is_empty(),
        "real ops/office-slo.yaml is valid",
    );
    let ceilings = config
        .get("rss_ceilings_mb")
        .and_then(Value::as_object)
        .ok_or_else(|| "rss_ceilings_mb is missing".to_string())?;
    let mut good_cases = Map::new();
    let mut sorted_ids: Vec<String> = Vec::new();
    for (identifier, ceiling) in ceilings {
        let value = number_f64(Some(ceiling))
            .ok_or_else(|| format!("ceiling for {identifier} is not numeric"))?;
        good_cases.insert(
            identifier.clone(),
            json!({
                "peak_rss_mb": value * 0.9,
                "baseline_rss_mb": 600.0,
                "return_rss_mb": 620.0,
                "cycles": 20,
                "session_cache_growth_mb": 1.0,
                "events_with_content": 0,
            }),
        );
        sorted_ids.push(identifier.clone());
    }
    sorted_ids.sort();
    let mut good_snapshot = Map::new();
    good_snapshot.insert("cases".to_string(), Value::Object(good_cases));
    let good = Value::Object(good_snapshot);
    st.check(
        report_ok(&evaluate_snapshot(&config, &good)?),
        "measured snapshot inside ceilings passes",
    );
    let first = sorted_ids
        .first()
        .cloned()
        .ok_or_else(|| "config declares no rss ceilings".to_string())?;
    let first_ceiling = ceilings
        .get(&first)
        .and_then(|value| number_f64(Some(value)))
        .ok_or_else(|| format!("ceiling for {first} is not numeric"))?;

    let over = with_case_field(&good, &first, "peak_rss_mb", json!(first_ceiling + 1.0))?;
    let over_report = evaluate_snapshot(&config, &over)?;
    st.check(
        !report_ok(&over_report) && breach_contains(&over_report, "exceeds ceiling"),
        "over-ceiling RSS fails",
    );

    let mut missing = good.clone();
    missing
        .get_mut("cases")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| "good snapshot has no cases object".to_string())?
        .remove(&first);
    let missing_report = evaluate_snapshot(&config, &missing)?;
    st.check(
        !report_ok(&missing_report) && breach_contains(&missing_report, "no measured case data"),
        "missing case evidence fails",
    );

    let short = with_case_field(&good, &first, "cycles", json!(19))?;
    st.check(
        !report_ok(&evaluate_snapshot(&config, &short)?),
        "short soak fails",
    );
    let leaky = with_case_field(&good, &first, "session_cache_growth_mb", json!(999))?;
    st.check(
        !report_ok(&evaluate_snapshot(&config, &leaky)?),
        "session cache growth fails",
    );
    let drifted = with_case_field(&good, &first, "return_rss_mb", json!(2000))?;
    st.check(
        !report_ok(&evaluate_snapshot(&config, &drifted)?),
        "RSS not returning to baseline fails",
    );
    let leaky_events = with_case_field(&good, &first, "events_with_content", json!(1))?;
    st.check(
        !report_ok(&evaluate_snapshot(&config, &leaky_events)?),
        "content in events fails",
    );

    let mut bad_size = config.clone();
    let bad_case = bad_size
        .get_mut("corpus")
        .and_then(Value::as_object_mut)
        .and_then(|corpus| corpus.get_mut("cases"))
        .and_then(Value::as_array_mut)
        .and_then(|cases| cases.first_mut())
        .ok_or_else(|| "corpus has no first case".to_string())?;
    bad_case
        .as_object_mut()
        .ok_or_else(|| "corpus case is not an object".to_string())?
        .insert("size_mb".to_string(), json!(101));
    st.check(
        !validate_config(&bad_size).is_empty(),
        "out-of-policy corpus size is rejected",
    );

    let mut bad_ceiling = config.clone();
    bad_ceiling
        .get_mut("rss_ceilings_mb")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| "rss_ceilings_mb is missing".to_string())?
        .remove(&first);
    st.check(
        !validate_config(&bad_ceiling).is_empty(),
        "missing ceiling is rejected",
    );

    let mut loosened = config.clone();
    loosened
        .get_mut("rss_ceilings_mb")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| "rss_ceilings_mb is missing".to_string())?
        .insert("docs-large".to_string(), json!(901.0));
    let loosened_problems = validate_config(&loosened);
    st.check(
        loosened_problems
            .iter()
            .any(|problem| problem.contains("loosened")),
        "loosened ceiling fails the shrink-only ratchet",
    );

    let mut tightened = config.clone();
    tightened
        .get_mut("rss_ceilings_mb")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| "rss_ceilings_mb is missing".to_string())?
        .insert("docs-large".to_string(), json!(899.0));
    st.check(
        validate_config(&tightened).is_empty(),
        "lowered ceiling is accepted by the shrink-only ratchet",
    );

    st.check(
        resolve_size_mb(25.0).map(|size| size == 25.0).unwrap_or(false),
        "generator accepts a 25 MB case",
    );
    for (size, label) in [
        (0.0, "generator rejects 0 MB"),
        (101.0, "generator rejects 101 MB"),
        (f64::NAN, "generator rejects nan MB"),
    ] {
        st.rejects(label, resolve_size_mb(size));
    }
    let acceptance_ok = ACCEPTANCE_CASES.iter().all(|(_, size, _)| {
        resolve_size_mb(*size)
            .map(|resolved| resolved == *size)
            .unwrap_or(false)
    });
    st.check(
        acceptance_ok,
        "generator acceptance table matches the corpus policy",
    );

    let folder = env::temp_dir().join(format!("office-memory-selftest-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    let outcome = (|| -> Result<(), String> {
        let missing_path = folder.join("absent.yaml");
        st.rejects("missing config fails closed", load_config(&missing_path));

        let seed = config
            .get("corpus")
            .and_then(|corpus| corpus.get("seed"))
            .and_then(|value| integer_value(Some(value)))
            .ok_or_else(|| "corpus.seed is not an integer".to_string())?;
        let sha_a = build_payload("xlsx", 65536, seed, &folder.join("a.xlsx"))?;
        let sha_b = build_payload("xlsx", 65536, seed, &folder.join("b.xlsx"))?;
        st.check(sha_a == sha_b, "same seed -> identical SHA-256");

        let bad_json = folder.join("bad.json");
        fs::write(&bad_json, "{not json").map_err(|error| error.to_string())?;
        st.rejects("malformed snapshot JSON rejected", load_snapshot(&bad_json));
        let no_cases = folder.join("no-cases.json");
        fs::write(&no_cases, "{\"cases\": []}").map_err(|error| error.to_string())?;
        st.rejects(
            "snapshot without a cases mapping rejected",
            load_snapshot(&no_cases),
        );
        let mut case_map = Map::new();
        case_map.insert(first.clone(), Value::String("not-an-object".to_string()));
        let mut snapshot_wrapper = Map::new();
        snapshot_wrapper.insert("cases".to_string(), Value::Object(case_map));
        let snapshot = Value::Object(snapshot_wrapper);
        let malformed = evaluate_snapshot(&config, &snapshot)?;
        st.check(
            !report_ok(&malformed) && breach_contains(&malformed, "no measured case data"),
            "malformed snapshot case fails closed",
        );
        Ok(())
    })();
    let _ = fs::remove_dir_all(&folder);
    outcome
}

fn self_test(config_path: &Path) -> i32 {
    let mut st = SelfTest::new();
    match run_self_test_checks(config_path, &mut st) {
        Ok(()) => {
            println!("self-test: {}/{} checks passed", st.checks, st.checks);
            if !st.failures.is_empty() {
                for label in &st.failures {
                    eprintln!("  FAIL {label}");
                }
                return 1;
            }
            0
        }
        Err(error) => {
            eprintln!("self-test: unexpected error: {error}");
            1
        }
    }
}

// ---------- CLI ----------

struct Args {
    config: PathBuf,
    snapshot: Option<PathBuf>,
    json: bool,
    self_test: bool,
    help: bool,
}

const USAGE: &str = "usage: check-office-memory [-h] [--config CONFIG] [--snapshot SNAPSHOT] [--check] [--json] [--self-test]";

fn parse_args(argv: &[String]) -> Result<Args, String> {
    let mut args = Args {
        config: default_config(),
        snapshot: None,
        json: false,
        self_test: false,
        help: false,
    };
    let mut index = 0usize;
    while index < argv.len() {
        let arg = &argv[index];
        if arg == "-h" || arg == "--help" {
            args.help = true;
        } else if arg == "--self-test" {
            args.self_test = true;
        } else if arg == "--json" {
            args.json = true;
        } else if arg == "--check" {
            // accepted for CLI parity; declaration is always checked
        } else if arg == "--config" || arg == "--snapshot" {
            let name = arg.as_str();
            let Some(value) = argv.get(index + 1) else {
                return Err(format!("argument {name}: expected one argument"));
            };
            index += 1;
            if name == "--config" {
                args.config = PathBuf::from(value.as_str());
            } else {
                args.snapshot = Some(PathBuf::from(value.as_str()));
            }
        } else if let Some(value) = arg.strip_prefix("--config=") {
            args.config = PathBuf::from(value);
        } else if let Some(value) = arg.strip_prefix("--snapshot=") {
            args.snapshot = Some(PathBuf::from(value));
        } else {
            return Err(format!("unrecognized arguments: {arg}"));
        }
        index += 1;
    }
    Ok(args)
}

fn json_string(value: &str) -> String {
    match serde_json::to_string(value) {
        Ok(text) => text,
        Err(_) => format!("{value:?}"),
    }
}

fn main() -> ExitCode {
    let argv: Vec<String> = env::args().skip(1).collect();
    let args = match parse_args(&argv) {
        Ok(args) => args,
        Err(error) => {
            eprintln!("{USAGE}");
            eprintln!("check-office-memory: error: {error}");
            return ExitCode::from(2);
        }
    };
    if args.help {
        println!("{USAGE}");
        println!();
        println!("Office large-file memory gate (#2530).");
        return ExitCode::SUCCESS;
    }
    if args.self_test {
        return if self_test(&args.config) == 0 {
            ExitCode::SUCCESS
        } else {
            ExitCode::from(1)
        };
    }
    let config = match load_config(&args.config) {
        Ok(config) => config,
        Err(error) => {
            eprintln!("error: {error}");
            return ExitCode::from(2);
        }
    };
    let problems = validate_config(&config);
    if !problems.is_empty() {
        for problem in problems {
            eprintln!("  PROBLEM {problem}");
        }
        eprintln!("RESULT: FAIL (invalid declaration)");
        return ExitCode::from(1);
    }
    let snapshot_path = match args.snapshot {
        Some(path) => path,
        None => {
            if args.json {
                let cases: Vec<String> = match config.get("rss_ceilings_mb").and_then(Value::as_object) {
                    Some(ceilings) => {
                        let mut keys: Vec<String> = ceilings.keys().cloned().collect();
                        keys.sort();
                        keys.iter().map(|key| json_string(key)).collect()
                    }
                    None => Vec::new(),
                };
                println!(
                    "{{\"cases\": [{}], \"declaration\": \"PASS\", \"runtime\": \"UNVERIFIED\"}}",
                    cases.join(", ")
                );
            } else {
                println!(
                    "Office memory gate: corpus declaration and RSS ceilings valid; runtime soak UNVERIFIED (supply --snapshot with measured RSS)"
                );
            }
            return ExitCode::SUCCESS;
        }
    };
    let snapshot = match load_snapshot(&snapshot_path) {
        Ok(snapshot) => snapshot,
        Err(error) => {
            eprintln!("error: {error}");
            return ExitCode::from(2);
        }
    };
    let report = match evaluate_snapshot(&config, &snapshot) {
        Ok(report) => report,
        Err(error) => {
            eprintln!("error: {error}");
            return ExitCode::from(2);
        }
    };
    if args.json {
        match serde_json::to_string_pretty(&report) {
            Ok(text) => println!("{text}"),
            Err(error) => {
                eprintln!("error: {error}");
                return ExitCode::from(2);
            }
        }
    } else {
        println!("{}", render(&report));
    }
    if report_ok(&report) {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}
