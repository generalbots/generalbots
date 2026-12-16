//! Enforce the performance budgets from `ops/slo.yaml` (#2115).
//!
//! Port of scripts/check_slo.py plus the shared pieces in scripts/slo_common.py.

use serde_json::{Map, Value};
use std::env;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Clone, Debug, PartialEq)]
enum YVal {
    Null,
    Bool(bool),
    Int(i64),
    Num(f64),
    Str(String),
    List(Vec<YVal>),
    Obj(Vec<(String, YVal)>),
}

fn y_get<'a>(v: &'a YVal, key: &str) -> Option<&'a YVal> {
    match v {
        YVal::Obj(entries) => entries.iter().find(|(k, _)| k.as_str() == key).map(|(_, v)| v),
        _ => None,
    }
}

fn map_put(map: &mut Vec<(String, YVal)>, key: String, val: YVal) {
    if let Some(existing) = map.iter_mut().find(|(k, _)| k.as_str() == key.as_str()) {
        existing.1 = val;
    } else {
        map.push((key, val));
    }
}

fn strip_comment(line: &str) -> String {
    let chars: Vec<char> = line.chars().collect();
    let mut out = String::new();
    let mut quoted = false;
    for (index, &ch) in chars.iter().enumerate() {
        if ch == '"' {
            quoted = !quoted;
        }
        if ch == '#' && !quoted && (index == 0 || chars[index - 1] == ' ' || chars[index - 1] == '\t') {
            break;
        }
        out.push(ch);
    }
    out.trim_end().to_string()
}

fn scalar(token: &str) -> YVal {
    let token = token.trim();
    let chars: Vec<char> = token.chars().collect();
    if chars.len() >= 2 && chars[0] == chars[chars.len() - 1] && (chars[0] == '"' || chars[0] == '\'') {
        return YVal::Str(chars[1..chars.len() - 1].iter().collect());
    }
    let lowered = token.to_lowercase();
    if lowered == "true" {
        return YVal::Bool(true);
    }
    if lowered == "false" {
        return YVal::Bool(false);
    }
    if lowered == "null" || lowered == "~" || lowered.is_empty() {
        return YVal::Null;
    }
    if token.starts_with('[') && token.ends_with(']') {
        let inner = token[1..token.len() - 1].trim();
        if inner.is_empty() {
            return YVal::List(Vec::new());
        }
        return YVal::List(inner.split(',').map(scalar).collect());
    }
    if let Ok(i) = token.parse::<i64>() {
        return YVal::Int(i);
    }
    if let Ok(f) = token.parse::<f64>() {
        return YVal::Num(f);
    }
    YVal::Str(token.to_string())
}

struct Line {
    indent: usize,
    text: String,
}

fn parse_block(lines: &[Line], start: usize, indent: usize) -> Result<(YVal, usize), String> {
    if start >= lines.len() {
        return Ok((YVal::Obj(Vec::new()), start));
    }
    let mut index = start;
    if lines[start].text.starts_with("- ") {
        let mut items = Vec::new();
        while index < lines.len() && lines[index].indent == indent && lines[index].text.starts_with("- ") {
            let content = lines[index].text[2..].trim().to_string();
            index += 1;
            if !content.contains(':') {
                items.push(scalar(&content));
                continue;
            }
            let (key, value) = content.split_once(':').unwrap_or((&content, ""));
            let key = key.trim().to_string();
            let mut item: Vec<(String, YVal)> = Vec::new();
            if !value.trim().is_empty() {
                map_put(&mut item, key, scalar(value));
            } else if index < lines.len() && lines[index].indent > indent {
                let (nested, next) = parse_block(lines, index, lines[index].indent)?;
                map_put(&mut item, key, nested);
                index = next;
            } else {
                map_put(&mut item, key, YVal::Null);
            }
            while index < lines.len() && lines[index].indent > indent {
                let (nested, next) = parse_block(lines, index, lines[index].indent)?;
                index = next;
                match nested {
                    YVal::Obj(entries) => {
                        for (key, value) in entries {
                            map_put(&mut item, key, value);
                        }
                    }
                    _ => break,
                }
            }
            items.push(YVal::Obj(item));
        }
        return Ok((YVal::List(items), index));
    }
    let mut mapping: Vec<(String, YVal)> = Vec::new();
    while index < lines.len() && lines[index].indent == indent && !lines[index].text.starts_with("- ") {
        let (key, value) = match lines[index].text.split_once(':') {
            Some(pair) => pair,
            None => return Err(format!("expected 'key: value', got {:?}", lines[index].text)),
        };
        let key = key.trim().to_string();
        index += 1;
        if !value.trim().is_empty() {
            map_put(&mut mapping, key, scalar(value));
        } else if index < lines.len() && lines[index].indent > indent {
            let (nested, next) = parse_block(lines, index, lines[index].indent)?;
            map_put(&mut mapping, key, nested);
            index = next;
        } else {
            map_put(&mut mapping, key, YVal::Null);
        }
    }
    Ok((YVal::Obj(mapping), index))
}

fn parse_simple_yaml(text: &str) -> Result<YVal, String> {
    let mut lines: Vec<Line> = Vec::new();
    for raw in text.lines() {
        if raw.trim().is_empty() || raw.trim_start().starts_with('#') {
            continue;
        }
        let stripped = strip_comment(raw);
        if stripped.trim().is_empty() {
            continue;
        }
        let indent = stripped.chars().take_while(|c| *c == ' ').count();
        lines.push(Line { indent, text: stripped.trim().to_string() });
    }
    let first_indent = lines.first().map(|l| l.indent).unwrap_or(0);
    let (parsed, _) = parse_block(&lines, 0, first_indent)?;
    match parsed {
        YVal::Obj(_) => Ok(parsed),
        _ => Err("the SLO config must be a mapping at the top level".to_string()),
    }
}

fn y_str(v: &YVal) -> String {
    match v {
        YVal::Null => "None".to_string(),
        YVal::Bool(b) => if *b { "True".to_string() } else { "False".to_string() },
        YVal::Int(i) => i.to_string(),
        YVal::Num(f) => py_float(*f),
        YVal::Str(s) => s.clone(),
        YVal::List(_) | YVal::Obj(_) => format!("{v:?}"),
    }
}

fn y_str_opt(v: Option<&YVal>) -> String {
    match v {
        Some(value) => y_str(value),
        None => "None".to_string(),
    }
}

fn y_truthy(v: &YVal) -> bool {
    match v {
        YVal::Null => false,
        YVal::Bool(b) => *b,
        YVal::Int(i) => *i != 0,
        YVal::Num(f) => *f != 0.0,
        YVal::Str(s) => !s.is_empty(),
        YVal::List(l) => !l.is_empty(),
        YVal::Obj(o) => !o.is_empty(),
    }
}

fn to_f64(v: &YVal) -> Result<f64, String> {
    match v {
        YVal::Bool(b) => Ok(if *b { 1.0 } else { 0.0 }),
        YVal::Int(i) => Ok(*i as f64),
        YVal::Num(f) => Ok(*f),
        YVal::Str(s) => s.trim().parse::<f64>().map_err(|_| format!("could not convert string to float: '{s}'")),
        _ => Err("could not convert value to float".to_string()),
    }
}

fn y_to_json(v: &YVal) -> Value {
    match v {
        YVal::Null => Value::Null,
        YVal::Bool(b) => Value::Bool(*b),
        YVal::Int(i) => Value::Number((*i).into()),
        YVal::Num(f) => serde_json::Number::from_f64(*f).map(Value::Number).unwrap_or(Value::Null),
        YVal::Str(s) => Value::String(s.clone()),
        YVal::List(items) => Value::Array(items.iter().map(y_to_json).collect()),
        YVal::Obj(entries) => {
            let mut map = Map::new();
            for (key, value) in entries {
                map.insert(key.clone(), y_to_json(value));
            }
            Value::Object(map)
        }
    }
}

fn expand_objectives(mut config: YVal) -> Result<YVal, String> {
    let existing = y_get(&config, "slos");
    if let Some(YVal::List(list)) = existing {
        if !list.is_empty() {
            return Ok(config);
        }
    }
    let mut grouped: Vec<(String, Vec<(String, YVal)>)> = Vec::new();
    let flat: Vec<(String, YVal)> = match &config {
        YVal::Obj(entries) => entries
            .iter()
            .filter(|(key, _)| key.starts_with("objective."))
            .cloned()
            .collect(),
        _ => Vec::new(),
    };
    if flat.is_empty() {
        return Ok(config);
    }
    for (key, value) in flat {
        let parts: Vec<&str> = key.splitn(3, '.').collect();
        if parts.len() < 3 {
            return Err(format!("not enough values to unpack from objective key '{key}'"));
        }
        let (identifier, field) = (parts[1].to_string(), parts[2].to_string());
        if let Some((_, fields)) = grouped.iter_mut().find(|(id, _)| id.as_str() == identifier.as_str()) {
            map_put(fields, field, value);
        } else {
            let mut fields = Vec::new();
            map_put(&mut fields, field, value);
            grouped.push((identifier, fields));
        }
    }
    let window_days = y_get(&config, "window_days").cloned().filter(y_truthy);
    let mut slos: Vec<YVal> = Vec::new();
    for (identifier, fields) in grouped {
        let metric_kind = match fields.iter().find(|(k, _)| k == "metric").map(|(_, v)| v) {
            Some(v) => y_str(v),
            None => String::new(),
        };
        let ratio = fields.iter().find(|(k, _)| k == "target").map(|(_, v)| v);
        let threshold = fields.iter().find(|(k, _)| k == "threshold_ms").map(|(_, v)| v);
        let latency = matches!(metric_kind.as_str(), "latency_histogram" | "llm_first_token" | "llm_answer");
        if latency && threshold.is_none() {
            return Err(format!(
                "objective {identifier} is a latency objective without threshold_ms; a millisecond budget cannot be derived"
            ));
        }
        if !latency && ratio.is_none() {
            return Err(format!(
                "objective {identifier} is a rate objective without target; an error budget cannot be derived"
            ));
        }
        let source = match fields.iter().find(|(k, _)| k == "source").map(|(_, v)| v) {
            Some(v) if y_truthy(v) => y_str(v),
            _ => identifier.clone(),
        };
        let mut entry: Vec<(String, YVal)> = vec![
            ("id".into(), YVal::Str(identifier.clone())),
            ("source".into(), YVal::Str(source)),
            ("stat".into(), YVal::Str("value".into())),
            ("op".into(), YVal::Str("lte".into())),
            ("profile".into(), YVal::Str("local-mock".into())),
            ("metric".into(), YVal::Str(metric_kind)),
        ];
        let null = YVal::Null;
        let target = if latency {
            map_put(&mut entry, "stat".into(), YVal::Str("p95".into()));
            map_put(&mut entry, "unit".into(), YVal::Str("ms".into()));
            to_f64(match threshold {
                Some(v) => v,
                None => &null,
            })?
        } else {
            map_put(&mut entry, "unit".into(), YVal::Str("%".into()));
            let r = to_f64(match ratio {
                Some(v) => v,
                None => &null,
            })?;
            round_digits((1.0 - r) * 100.0, 6)
        };
        map_put(&mut entry, "target".into(), YVal::Num(target));
        if let Some(r) = ratio {
            map_put(&mut entry, "ratio".into(), YVal::Num(to_f64(r)?));
        }
        for (key, value) in fields {
            if key != "target" {
                map_put(&mut entry, key, value);
            }
        }
        if let Some(value) = &window_days {
            if y_get(&YVal::Obj(entry.clone()), "window").is_none() {
                map_put(&mut entry, "window".into(), YVal::Str(format!("{}d", y_str(value))));
            }
        }
        slos.push(YVal::Obj(entry));
    }
    if let YVal::Obj(entries) = &mut config {
        map_put(entries, "slos".into(), YVal::List(slos));
    }
    Ok(config)
}

fn load_config(path: &Path) -> Result<YVal, String> {
    let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let parsed = parse_simple_yaml(&text)?;
    expand_objectives(parsed)
}

fn load_snapshot(source: &str) -> Result<Value, String> {
    let (raw, label) = if source == "-" {
        let mut raw = String::new();
        io::stdin().read_to_string(&mut raw).map_err(|e| e.to_string())?;
        (raw, "<stdin>".to_string())
    } else {
        let path = Path::new(source);
        if !path.is_file() {
            return Err(format!("snapshot not found: {source}"));
        }
        (fs::read_to_string(path).map_err(|e| e.to_string())?, source.to_string())
    };
    let snapshot: Value = serde_json::from_str(&raw)
        .map_err(|e| format!("snapshot {label} is not valid JSON: {e}"))?;
    let has_metrics = snapshot.get("metrics").map(|m| m.is_object()).unwrap_or(false);
    if !snapshot.is_object() || !has_metrics {
        return Err(format!("snapshot {label} has no 'metrics' object"));
    }
    Ok(snapshot)
}

fn py_float(value: f64) -> String {
    if value.is_finite() && value.fract() == 0.0 && value.abs() < 1e16 {
        format!("{value:.1}")
    } else {
        format!("{value}")
    }
}

fn round_digits(value: f64, digits: i32) -> f64 {
    let factor = 10f64.powi(digits);
    (value * factor).round() / factor
}

fn jnum(value: f64) -> Result<Value, String> {
    serde_json::Number::from_f64(value)
        .map(Value::Number)
        .ok_or_else(|| format!("non-finite number: {value}"))
}

fn value_to_f64(v: &Value) -> Result<f64, String> {
    match v {
        Value::Bool(b) => Ok(if *b { 1.0 } else { 0.0 }),
        Value::Number(n) => n.as_f64().ok_or_else(|| "number out of range".to_string()),
        Value::String(s) => s.trim().parse::<f64>().map_err(|_| format!("could not convert string to float: '{s}'")),
        _ => Err("could not convert value to float".to_string()),
    }
}

fn value_to_i64(v: &Value) -> Result<i64, String> {
    match v {
        Value::Bool(b) => Ok(if *b { 1 } else { 0 }),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Ok(i)
            } else if let Some(f) = n.as_f64() {
                Ok(f.trunc() as i64)
            } else {
                Err("invalid integer".to_string())
            }
        }
        Value::String(s) => s.trim().parse::<i64>().map_err(|_| format!("invalid literal for int() with base 10: '{s}'")),
        _ => Err("could not convert value to int".to_string()),
    }
}

fn j_str(v: &Value) -> String {
    match v {
        Value::Null => "None".to_string(),
        Value::Bool(b) => if *b { "True".to_string() } else { "False".to_string() },
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                i.to_string()
            } else if let Some(u) = n.as_u64() {
                u.to_string()
            } else if let Some(f) = n.as_f64() {
                py_float(f)
            } else {
                n.to_string()
            }
        }
        Value::String(s) => s.clone(),
        other => format!("{other}"),
    }
}

fn apply_cost(snapshot: &mut Value, config: &YVal) -> Result<Value, String> {
    let cost = match snapshot.get("cost") {
        Some(v) if v.is_object() => v.clone(),
        _ => return Ok(Value::Object(Map::new())),
    };
    let model = match cost.get("model") {
        Some(v) => j_str(v),
        None => String::new(),
    };
    let empty = YVal::Obj(Vec::new());
    let pricing = match y_get(config, "pricing") {
        Some(v) if y_truthy(v) => v,
        _ => &empty,
    };
    let models = match y_get(pricing, "models") {
        Some(v) if y_truthy(v) => v,
        _ => &empty,
    };
    let price = match y_get(models, &model) {
        Some(v) if y_truthy(v) => v,
        Some(_) => &empty,
        None => {
            return Err(format!(
                "model '{model}' has no price in ops/slo.yaml; add it instead of guessing"
            ))
        }
    };
    let price_in = match y_get(price, "input") {
        Some(v) => to_f64(v)?,
        None => 0.0,
    };
    let price_out = match y_get(price, "output") {
        Some(v) => to_f64(v)?,
        None => 0.0,
    };
    let conversations = match cost.get("conversations") {
        Some(v) => value_to_i64(v)?,
        None => 0,
    };
    let tokens_in = match cost.get("tokens_in") {
        Some(v) => value_to_f64(v)?,
        None => 0.0,
    };
    let tokens_out = match cost.get("tokens_out") {
        Some(v) => value_to_f64(v)?,
        None => 0.0,
    };
    if conversations <= 0 {
        return Err("cost.conversations must be a positive integer".to_string());
    }
    let per_conversation = (tokens_in / conversations as f64) / 1_000_000.0 * price_in
        + (tokens_out / conversations as f64) / 1_000_000.0 * price_out;
    if !snapshot.get("metrics").map(|m| m.is_object()).unwrap_or(false) {
        if let Some(obj) = snapshot.as_object_mut() {
            obj.insert("metrics".into(), Value::Object(Map::new()));
        }
    }
    if let Some(metrics) = snapshot.get_mut("metrics").and_then(|m| m.as_object_mut()) {
        metrics.insert("cost.conversation_usd".into(), jnum(per_conversation)?);
        if let Some(day) = cost.get("cost.tenant_day_usd") {
            metrics.insert("cost.tenant_day_usd".into(), jnum(value_to_f64(day)?)?);
        }
    }
    let mut out = Map::new();
    out.insert("model".into(), Value::String(model));
    out.insert("conversations".into(), Value::Number(conversations.into()));
    out.insert("tokens_in".into(), jnum(tokens_in)?);
    out.insert("tokens_out".into(), jnum(tokens_out)?);
    out.insert("conversation_usd".into(), jnum(round_digits(per_conversation, 8))?);
    out.insert("price_in_per_million".into(), jnum(price_in)?);
    out.insert("price_out_per_million".into(), jnum(price_out)?);
    Ok(Value::Object(out))
}

fn resolve_metric(
    snapshot: &Value,
    metric: &str,
    stat: &str,
) -> Result<(Option<f64>, Option<String>), String> {
    let metrics = match snapshot.get("metrics").and_then(|m| m.as_object()) {
        Some(m) => m,
        None => return Ok((None, Some("metric not present in the snapshot".to_string()))),
    };
    let raw = match metrics.get(metric) {
        Some(v) => v,
        None => return Ok((None, Some("metric not present in the snapshot".to_string()))),
    };
    if let Some(obj) = raw.as_object() {
        if let Some(v) = obj.get(stat) {
            return Ok((Some(value_to_f64(v)?), None));
        }
        if stat == "value" {
            if let Some(v) = obj.get("value") {
                return Ok((Some(value_to_f64(v)?), None));
            }
        }
        let mut keys: Vec<String> = obj.keys().cloned().collect();
        keys.sort();
        let rendered: Vec<String> = keys.iter().map(|k| format!("'{k}'")).collect();
        return Ok((
            None,
            Some(format!(
                "stat '{stat}' not measured (available: [{}])",
                rendered.join(", ")
            )),
        ));
    }
    if stat != "value" && stat != "max" {
        return Ok((None, Some(format!("scalar metric cannot answer stat '{stat}'"))));
    }
    Ok((Some(value_to_f64(raw)?), None))
}

fn j_truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map(|f| f != 0.0).unwrap_or(true),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

fn y_get_json(v: &YVal, key: &str) -> Value {
    match y_get(v, key) {
        Some(value) => y_to_json(value),
        None => Value::Null,
    }
}

fn evaluate(
    config: &YVal,
    snapshot: &Value,
    baseline: Option<&Value>,
    max_regression_pct: Option<f64>,
    allow_missing: bool,
    profile: Option<&str>,
    klass: Option<&str>,
) -> Result<Value, String> {
    let slos = match y_get(config, "slos") {
        Some(YVal::List(list)) if !list.is_empty() => list.clone(),
        _ => return Err("ops/slo.yaml declares no slos".to_string()),
    };
    let mut selected_profile = profile.map(|p| p.to_string());
    if selected_profile.is_none() {
        let declared: Vec<String> = slos
            .iter()
            .filter_map(|slo| y_get(slo, "profile").map(y_str))
            .collect();
        if let Some(Value::String(candidate)) = snapshot.get("profile") {
            if declared.iter().any(|d| d == candidate) {
                selected_profile = Some(candidate.clone());
            }
        }
    }
    let max_reg = match max_regression_pct {
        Some(v) => v,
        None => {
            let empty = YVal::Obj(Vec::new());
            let policy = match y_get(config, "baseline_policy") {
                Some(v) if y_truthy(v) => v,
                _ => &empty,
            };
            match y_get(policy, "regression_max_pct") {
                Some(v) => to_f64(v)?,
                None => 20.0,
            }
        }
    };
    let mut results: Vec<Value> = Vec::new();
    let mut breaches: Vec<Value> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let mut checked: usize = 0;
    for slo in &slos {
        if let Some(p) = selected_profile.as_deref() {
            if !p.is_empty() && y_str_opt(y_get(slo, "profile")) != p {
                continue;
            }
        }
        if let Some(k) = klass {
            if !k.is_empty() && y_str_opt(y_get(slo, "class")) != k {
                continue;
            }
        }
        let slo_id = y_str_opt(y_get(slo, "id"));
        let metric = match y_get(slo, "source") {
            Some(v) if y_truthy(v) => y_str(v),
            _ => slo_id.clone(),
        };
        let stat = match y_get(slo, "stat") {
            Some(v) => y_str(v),
            None => "value".to_string(),
        };
        let op = match y_get(slo, "op") {
            Some(v) => y_str(v),
            None => "lte".to_string(),
        };
        let null = YVal::Null;
        let target = to_f64(match y_get(slo, "target") {
            Some(v) => v,
            None => &null,
        })?;
        let (value, problem) = resolve_metric(snapshot, &metric, &stat)?;
        let value = match value {
            Some(v) => v,
            None => {
                let problem_text = problem.unwrap_or_else(|| "None".to_string());
                if allow_missing {
                    warnings.push(format!("{slo_id}[{stat}]: skipped — {problem_text}"));
                    continue;
                }
                breaches.push(json_obj(vec![
                    ("kind", Value::String("missing".into())),
                    ("id", Value::String(slo_id.clone())),
                    ("stat", Value::String(stat.clone())),
                    ("target", jnum(target)?),
                    ("value", Value::Null),
                    ("unit", y_get_json(slo, "unit")),
                    ("window", y_get_json(slo, "window")),
                    ("detail", Value::String(problem_text)),
                ]));
                continue;
            }
        };
        checked += 1;
        let met = if op == "gte" { value >= target } else { value <= target };
        let entry = json_obj(vec![
            ("id", Value::String(slo_id.clone())),
            ("stat", Value::String(stat.clone())),
            ("op", Value::String(op.clone())),
            ("target", jnum(target)?),
            ("value", jnum(value)?),
            ("unit", y_get_json(slo, "unit")),
            ("window", y_get_json(slo, "window")),
            ("profile", y_get_json(slo, "profile")),
            ("met", Value::Bool(met)),
        ]);
        results.push(entry.clone());
        if !met {
            let mut breach = entry.as_object().map(|o| o.clone()).unwrap_or_default();
            breach.insert("kind".into(), Value::String("budget".into()));
            breach.insert(
                "detail".into(),
                Value::String(format!("{} {op} {} is false", py_float(value), py_float(target))),
            );
            breaches.push(Value::Object(breach));
        }
        if let Some(base) = baseline {
            let (base_value, base_problem) = resolve_metric(base, &metric, &stat)?;
            let base_value = match base_value {
                Some(v) => v,
                None => {
                    warnings.push(format!(
                        "{slo_id}[{stat}]: no baseline ({})",
                        base_problem.unwrap_or_else(|| "None".to_string())
                    ));
                    continue;
                }
            };
            if base_value > 0.0 && op == "lte" {
                let delta_pct = (value - base_value) / base_value * 100.0;
                if delta_pct > max_reg {
                    let mut breach = entry.as_object().map(|o| o.clone()).unwrap_or_default();
                    breach.insert("kind".into(), Value::String("regression".into()));
                    breach.insert("baseline".into(), jnum(base_value)?);
                    breach.insert("delta_pct".into(), jnum(round_digits(delta_pct, 2))?);
                    breach.insert(
                        "detail".into(),
                        Value::String(format!(
                            "{} is {:.1}% over the baseline {} (limit {:.0}%)",
                            py_float(value),
                            delta_pct,
                            py_float(base_value),
                            max_reg
                        )),
                    );
                    breaches.push(Value::Object(breach));
                }
            }
        }
    }
    let empty = YVal::Obj(Vec::new());
    let budgets = match y_get(config, "cost_budgets") {
        Some(v) if y_truthy(v) => v,
        _ => &empty,
    };
    let quota = y_get(budgets, "tenant_day_usd").filter(|v| y_truthy(*v));
    let alert_pct = match y_get(budgets, "alert_at_pct") {
        Some(v) => to_f64(v)?,
        None => 80.0,
    };
    let (tenant_day, _) = resolve_metric(snapshot, "cost.tenant_day_usd", "value")?;
    if let (Some(quota_value), Some(tenant_day)) = (quota, tenant_day) {
        let quota_num = to_f64(quota_value)?;
        if tenant_day > quota_num * alert_pct / 100.0 {
            warnings.push(format!(
                "cost.tenant_day_usd {} is past {:.0}% of the {} quota",
                py_float(tenant_day),
                alert_pct,
                y_str(quota_value)
            ));
        }
    }
    let cost_out = match snapshot.get("_cost") {
        Some(v) if j_truthy(v) => v.clone(),
        _ => Value::Object(Map::new()),
    };
    Ok(json_obj(vec![
        ("ok", Value::Bool(breaches.is_empty())),
        ("config_version", match y_get(config, "version") { Some(v) => y_to_json(v), None => Value::Null }),
        ("profile", match selected_profile { Some(p) => Value::String(p), None => Value::Null }),
        ("checked", Value::from(checked as u64)),
        ("max_regression_pct", jnum(max_reg)?),
        ("breaches", Value::Array(breaches)),
        ("warnings", Value::Array(warnings.into_iter().map(Value::String).collect())),
        ("slos", Value::Array(results)),
        ("cost", cost_out),
    ]))
}

fn json_obj(entries: Vec<(&str, Value)>) -> Value {
    let mut map = Map::new();
    for (key, value) in entries {
        map.insert(key.to_string(), value);
    }
    Value::Object(map)
}

fn render_text(report: &Value) -> String {
    let profile = match report.get("profile") {
        Some(Value::String(s)) if !s.is_empty() => s.clone(),
        _ => "all".to_string(),
    };
    let checked = report.get("checked").map(j_str).unwrap_or_else(|| "None".to_string());
    let breach_list = report.get("breaches").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let mut lines: Vec<String> = vec![format!(
        "SLO check: profile={profile} checked={checked} breaches={}",
        breach_list.len()
    )];
    if let Some(slos) = report.get("slos").and_then(|v| v.as_array()) {
        for entry in slos {
            let status = if entry.get("met").and_then(|v| v.as_bool()).unwrap_or(false) { "PASS" } else { "FAIL" };
            let unit = match entry.get("unit") {
                Some(Value::String(s)) if !s.is_empty() => s.clone(),
                _ => String::new(),
            };
            lines.push(format!(
                "  {status} {}[{}] {} {} {} {} ({})",
                j_str(entry.get("id").unwrap_or(&Value::Null)),
                j_str(entry.get("stat").unwrap_or(&Value::Null)),
                j_str(entry.get("value").unwrap_or(&Value::Null)),
                j_str(entry.get("op").unwrap_or(&Value::Null)),
                j_str(entry.get("target").unwrap_or(&Value::Null)),
                unit,
                j_str(entry.get("window").unwrap_or(&Value::Null))
            ));
        }
    }
    if let Some(warnings) = report.get("warnings").and_then(|v| v.as_array()) {
        for warning in warnings {
            lines.push(format!("  WARN {}", j_str(warning)));
        }
    }
    for breach in &breach_list {
        lines.push(format!(
            "  BREACH {}: {}[{}] {}",
            j_str(breach.get("kind").unwrap_or(&Value::Null)),
            j_str(breach.get("id").unwrap_or(&Value::Null)),
            j_str(breach.get("stat").unwrap_or(&Value::Null)),
            j_str(breach.get("detail").unwrap_or(&Value::Null))
        ));
    }
    let ok = report.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
    lines.push(format!("RESULT: {}", if ok { "ok" } else { "FAILED" }));
    lines.join("\n")
}

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new() -> Result<Self, String> {
        let base = env::temp_dir();
        let pid = std::process::id();
        for attempt in 0..1000 {
            let path = base.join(format!("slo-selftest-{pid}-{attempt}"));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self { path }),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.to_string()),
            }
        }
        Err("cannot create temporary directory".to_string())
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn snapshot_at(local: &[&YVal], factor: f64, profile: &str) -> Result<Value, String> {
    let mut budgets: Vec<(String, Vec<(String, f64)>)> = Vec::new();
    for slo in local {
        let source = y_str_opt(y_get(slo, "source"));
        let stat = y_str_opt(y_get(slo, "stat"));
        let null = YVal::Null;
        let target = to_f64(match y_get(slo, "target") {
            Some(v) => v,
            None => &null,
        })?;
        if let Some((_, entries)) = budgets.iter_mut().find(|(s, _)| s.as_str() == source.as_str()) {
            entries.push((stat, target));
        } else {
            budgets.push((source, vec![(stat, target)]));
        }
    }
    let mut metrics = Map::new();
    for (source, entries) in budgets {
        let scaled: Vec<f64> = entries.iter().map(|(_, limit)| round_digits(limit * factor, 6)).collect();
        let value = if factor <= 1.0 {
            scaled.iter().cloned().fold(f64::INFINITY, f64::min)
        } else {
            scaled.iter().cloned().fold(f64::NEG_INFINITY, f64::max)
        };
        let mut stats: Vec<String> = Vec::new();
        for (stat, _) in &entries {
            if stat != "value" && !stats.contains(stat) {
                stats.push(stat.clone());
            }
        }
        let metric_value = if stats.is_empty() {
            jnum(value)?
        } else {
            let mut map = Map::new();
            for stat in stats {
                map.insert(stat, jnum(value)?);
            }
            Value::Object(map)
        };
        metrics.insert(source, metric_value);
    }
    Ok(json_obj(vec![
        ("profile", Value::String(profile.to_string())),
        ("metrics", Value::Object(metrics)),
    ]))
}

fn record(condition: bool, label: &str, checks: &mut usize, failures: &mut Vec<String>) {
    *checks += 1;
    if !condition {
        failures.push(label.to_string());
    }
}

fn self_test(config_path: &Path) -> i32 {
    let config = match load_config(config_path) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("self-test: cannot load {}: {e}", config_path.display());
            return 1;
        }
    };
    let fallback = match load_config(config_path) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("self-test: cannot load {}: {e}", config_path.display());
            return 1;
        }
    };
    let slos_opt = match y_get(&config, "slos") {
        Some(YVal::List(list)) => Some(list.clone()),
        _ => None,
    };
    if slos_opt.is_none() {
        eprintln!("self-test: cannot load {}: 'slos'", config_path.display());
        return 1;
    }
    let mock_zero = (|| -> Result<bool, String> {
        let pricing = y_get(&config, "pricing").ok_or_else(|| "pricing".to_string())?;
        let models = y_get(pricing, "models").ok_or_else(|| "models".to_string())?;
        let mock = y_get(models, "mock").ok_or_else(|| "mock".to_string())?;
        let input = y_get(mock, "input").ok_or_else(|| "input".to_string())?;
        Ok(to_f64(input)? == 0.0)
    })();
    let mock_zero = match mock_zero {
        Ok(v) => v,
        Err(e) => {
            eprintln!("self-test: cannot load {}: {e}", config_path.display());
            return 1;
        }
    };
    let slos = slos_opt.unwrap_or_default();
    let mut checks: usize = 0;
    let mut failures: Vec<String> = Vec::new();
    record(config == fallback, "fallback YAML parser disagrees with PyYAML", &mut checks, &mut failures);
    record(slos.len() >= 10, "config declares the SLO table", &mut checks, &mut failures);
    record(mock_zero, "mock model is priced at zero", &mut checks, &mut failures);
    let local: Vec<&YVal> = slos
        .iter()
        .filter(|slo| y_get(slo, "profile").map(y_str).unwrap_or_else(|| "None".to_string()) == "local-mock")
        .collect();
    let body: Result<(), String> = (|| {
        let tmp = TempDir::new()?;
        let passing = snapshot_at(&local, 0.5, "local-mock")?;
        let failing = snapshot_at(&local, 2.0, "local-mock")?;
        let passing_path = tmp.path.join("passing.json");
        let failing_path = tmp.path.join("failing.json");
        fs::write(&passing_path, serde_json::to_string(&passing).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        fs::write(&failing_path, serde_json::to_string(&failing).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        let ok_report = evaluate(&config, &load_snapshot(&passing_path.to_string_lossy())?, None, None, false, None, None)?;
        record(ok_report.get("ok").and_then(|v| v.as_bool()) == Some(true), "a snapshot under every budget passes", &mut checks, &mut failures);
        record(ok_report.get("checked").and_then(|v| v.as_u64()) == Some(local.len() as u64), "every local-mock SLO is evaluated", &mut checks, &mut failures);
        let bad_report = evaluate(&config, &load_snapshot(&failing_path.to_string_lossy())?, None, None, false, None, None)?;
        record(bad_report.get("ok").and_then(|v| v.as_bool()) == Some(false), "a snapshot over every budget fails", &mut checks, &mut failures);
        let bad_breaches = bad_report.get("breaches").and_then(|v| v.as_array()).map(|a| a.len()).unwrap_or(0);
        record(bad_breaches >= local.len(), "each breached SLO is reported", &mut checks, &mut failures);
        let reg_snapshot = snapshot_at(&local, 0.7, "local-mock")?;
        let base_snapshot = snapshot_at(&local, 0.5, "local-mock")?;
        let regression_report = evaluate(&config, &reg_snapshot, Some(&base_snapshot), None, false, None, None)?;
        let reg_breaches = regression_report.get("breaches").and_then(|v| v.as_array()).cloned().unwrap_or_default();
        let has_regression = reg_breaches.iter().any(|b| b.get("kind").and_then(|v| v.as_str()) == Some("regression"));
        record(has_regression, "a 40% rise over the baseline is a regression breach", &mut checks, &mut failures);
        let has_budget = reg_breaches.iter().any(|b| b.get("kind").and_then(|v| v.as_str()) == Some("budget"));
        record(!has_budget, "the regression fixture stays inside the absolute budget", &mut checks, &mut failures);
        let mut priced = json_obj(vec![
            ("profile", Value::String("local-mock".into())),
            ("metrics", passing.get("metrics").cloned().unwrap_or_else(|| Value::Object(Map::new()))),
            ("cost", json_obj(vec![
                ("model", Value::String("gpt-4o-mini".into())),
                ("conversations", Value::from(100u64)),
                ("tokens_in", Value::from(1_000_000u64)),
                ("tokens_out", Value::from(1_000_000u64)),
            ])),
        ]);
        apply_cost(&mut priced, &config)?;
        let expected = round_digits((1_000_000.0 / 100.0) / 1_000_000.0 * (0.15 + 0.60), 8);
        let actual = priced
            .get("metrics")
            .and_then(|m| m.get("cost.conversation_usd"))
            .and_then(|v| v.as_f64())
            .unwrap_or(f64::NAN);
        record((actual - expected).abs() < 1e-9, "cost per conversation follows the price table", &mut checks, &mut failures);
        let priced_report = evaluate(&config, &priced, None, None, false, None, None)?;
        record(priced_report.get("ok").and_then(|v| v.as_bool()) == Some(true), "a priced run inside the cost budget passes", &mut checks, &mut failures);
        let mut unknown = json_obj(vec![
            ("profile", Value::String("local-mock".into())),
            ("metrics", passing.get("metrics").cloned().unwrap_or_else(|| Value::Object(Map::new()))),
            ("cost", json_obj(vec![
                ("model", Value::String("unpriced-model".into())),
                ("conversations", Value::from(1u64)),
                ("tokens_in", Value::from(1u64)),
                ("tokens_out", Value::from(1u64)),
            ])),
        ]);
        record(apply_cost(&mut unknown, &config).is_err(), "an unpriced model is refused", &mut checks, &mut failures);
        let empty_metrics = json_obj(vec![
            ("profile", Value::String("local-mock".into())),
            ("metrics", Value::Object(Map::new())),
        ]);
        let missing_report = evaluate(&config, &empty_metrics, None, None, false, None, None)?;
        record(missing_report.get("ok").and_then(|v| v.as_bool()) == Some(false), "missing metrics fail closed", &mut checks, &mut failures);
        let tolerant = evaluate(&config, &empty_metrics, None, None, true, None, None)?;
        let has_warnings = tolerant.get("warnings").and_then(|v| v.as_array()).map(|a| !a.is_empty()).unwrap_or(false);
        record(tolerant.get("ok").and_then(|v| v.as_bool()) == Some(true) && has_warnings, "--allow-missing downgrades to warnings", &mut checks, &mut failures);
        Ok(())
    })();
    if let Err(e) = body {
        eprintln!("self-test: {e}");
        return 1;
    }
    for failure in &failures {
        eprintln!("self-test FAILED: {failure}");
    }
    println!("self-test: {}/{} checks passed", checks - failures.len(), checks);
    if failures.is_empty() { 0 } else { 1 }
}

struct Args {
    config: String,
    snapshot: String,
    baseline: Option<String>,
    max_regression_pct: Option<f64>,
    profile: Option<String>,
    klass: Option<String>,
    allow_missing: bool,
    json: bool,
    self_test: bool,
}

fn repo_root() -> PathBuf {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::canonicalize(&base).unwrap_or(base)
}

fn option_value(
    argv: &[String],
    index: &mut usize,
    inline: &Option<String>,
    flag: &str,
) -> Result<String, String> {
    if let Some(v) = inline {
        return Ok(v.clone());
    }
    *index += 1;
    match argv.get(*index) {
        Some(v) => Ok(v.clone()),
        None => Err(format!("argument {flag}: expected one value")),
    }
}

fn parse_args(argv: &[String]) -> Result<Args, String> {
    let default_config = repo_root().join("ops").join("slo.yaml").to_string_lossy().to_string();
    let mut args = Args {
        config: default_config,
        snapshot: "-".to_string(),
        baseline: None,
        max_regression_pct: None,
        profile: None,
        klass: None,
        allow_missing: false,
        json: false,
        self_test: false,
    };
    let mut index = 0;
    while index < argv.len() {
        let current = match argv.get(index) {
            Some(s) => s.as_str(),
            None => break,
        };
        let (name, inline) = match current.split_once('=') {
            Some((n, v)) => (n, Some(v.to_string())),
            None => (current, None),
        };
        match name {
            "--config" => args.config = option_value(argv, &mut index, &inline, "--config")?,
            "--snapshot" => args.snapshot = option_value(argv, &mut index, &inline, "--snapshot")?,
            "--baseline" => {
                args.baseline = Some(option_value(argv, &mut index, &inline, "--baseline")?)
            }
            "--max-regression-pct" => {
                let value = option_value(argv, &mut index, &inline, "--max-regression-pct")?;
                let parsed = value
                    .parse::<f64>()
                    .map_err(|_| format!("argument --max-regression-pct: invalid float value: '{value}'"))?;
                args.max_regression_pct = Some(parsed);
            }
            "--profile" => args.profile = Some(option_value(argv, &mut index, &inline, "--profile")?),
            "--class" => args.klass = Some(option_value(argv, &mut index, &inline, "--class")?),
            "--allow-missing" if inline.is_none() => args.allow_missing = true,
            "--json" if inline.is_none() => args.json = true,
            "--self-test" if inline.is_none() => args.self_test = true,
            other => return Err(format!("unrecognized arguments: {other}")),
        }
        index += 1;
    }
    Ok(args)
}

fn run(argv: &[String]) -> i32 {
    let args = match parse_args(argv) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("check_slo: {e}");
            return 2;
        }
    };
    if args.self_test {
        return self_test(Path::new(&args.config));
    }
    let outcome: Result<(Value, bool), String> = (|| {
        let config = load_config(Path::new(&args.config))?;
        let mut snapshot = load_snapshot(&args.snapshot)?;
        let cost = apply_cost(&mut snapshot, &config)?;
        if let Some(obj) = snapshot.as_object_mut() {
            obj.insert("_cost".into(), cost);
        }
        let baseline = match &args.baseline {
            Some(path) => Some(load_snapshot(path)?),
            None => None,
        };
        let report = evaluate(
            &config,
            &snapshot,
            baseline.as_ref(),
            args.max_regression_pct,
            args.allow_missing,
            args.profile.as_deref(),
            args.klass.as_deref(),
        )?;
        let ok = report.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
        Ok((report, ok))
    })();
    let (report, ok) = match outcome {
        Ok(v) => v,
        Err(e) => {
            eprintln!("check_slo: {e}");
            return 2;
        }
    };
    if args.json {
        match serde_json::to_string_pretty(&report) {
            Ok(text) => println!("{text}"),
            Err(e) => {
                eprintln!("check_slo: {e}");
                return 2;
            }
        }
    } else {
        println!("{}", render_text(&report));
    }
    if ok { 0 } else { 1 }
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    ExitCode::from(run(&args) as u8)
}
