//! Enforce the performance budgets from `ops/slo.yaml` (#2115).
//!
//! Rust port of the retired `scripts/check_slo.py` plus `scripts/slo_common.py`
//! (#2115, #4161).

use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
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
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for (index, &ch) in chars.iter().enumerate() {
        if escaped {
            out.push(ch);
            escaped = false;
            continue;
        }
        match quote {
            Some('"') => {
                out.push(ch);
                if ch == '\\' {
                    escaped = true;
                } else if ch == '"' {
                    quote = None;
                }
                continue;
            }
            Some('\'') => {
                out.push(ch);
                if ch == '\'' {
                    quote = None;
                }
                continue;
            }
            _ => {}
        }
        if ch == '"' || ch == '\'' {
            quote = Some(ch);
            out.push(ch);
            continue;
        }
        if ch == '#' && (index == 0 || chars[index - 1] == ' ' || chars[index - 1] == '\t') {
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
    let (parsed, next) = parse_block(&lines, 0, first_indent)?;
    if next != lines.len() {
        return Err(format!(
            "unexpected indentation or trailing content near {:?}",
            lines[next].text
        ));
    }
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
        if parts[1].is_empty() || parts[2].is_empty() {
            return Err(format!("objective key '{key}' must have a non-empty id and field"));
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
        let threshold_ms = fields.iter().find(|(k, _)| k == "threshold_ms").map(|(_, v)| v);
        let threshold_us = fields.iter().find(|(k, _)| k == "threshold_us").map(|(_, v)| v);
        if !matches!(
            metric_kind.as_str(),
            "latency_histogram"
                | "error_rate"
                | "llm_first_token"
                | "llm_answer"
                | "ws_handshake"
                | "hotpath_latency"
        ) {
            return Err(format!(
                "objective {identifier} has unrecognized metric kind '{metric_kind}' (expected latency_histogram, error_rate, llm_first_token, llm_answer, ws_handshake or hotpath_latency)"
            ));
        }
        if let Some(target) = ratio {
            let r = to_f64(target)?;
            if !r.is_finite() || r <= 0.0 || r >= 1.0 {
                return Err(format!(
                    "objective {identifier} target must be a ratio in (0,1), got {}",
                    y_str(target)
                ));
            }
        }
        let hotpath = metric_kind == "hotpath_latency";
        let latency = hotpath
            || matches!(
                metric_kind.as_str(),
                "latency_histogram" | "llm_first_token" | "llm_answer"
            );
        let null = YVal::Null;
        if hotpath && threshold_us.is_none() {
            return Err(format!(
                "objective {identifier} is a hotpath_latency objective without threshold_us; a microsecond budget cannot be derived"
            ));
        }
        if hotpath && threshold_ms.is_some() {
            return Err(format!(
                "objective {identifier} is a hotpath_latency objective with threshold_ms; use threshold_us only"
            ));
        }
        if !hotpath && threshold_us.is_some() {
            return Err(format!(
                "objective {identifier} declares threshold_us but is not a hotpath_latency objective"
            ));
        }
        if latency && !hotpath && threshold_ms.is_none() {
            return Err(format!(
                "objective {identifier} is a latency objective without threshold_ms; a millisecond budget cannot be derived"
            ));
        }
        if latency && !hotpath {
            let limit = to_f64(threshold_ms.unwrap_or(&null))?;
            if !limit.is_finite() || limit <= 0.0 {
                return Err(format!(
                    "objective {identifier} threshold_ms must be a positive finite number"
                ));
            }
        }
        if hotpath {
            let limit = to_f64(threshold_us.unwrap_or(&null))?;
            if !limit.is_finite() || limit <= 0.0 {
                return Err(format!(
                    "objective {identifier} threshold_us must be a positive finite number"
                ));
            }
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
        let target = if hotpath {
            map_put(&mut entry, "stat".into(), YVal::Str("p95".into()));
            map_put(&mut entry, "unit".into(), YVal::Str("us".into()));
            to_f64(match threshold_us {
                Some(v) => v,
                None => &null,
            })?
        } else if latency {
            map_put(&mut entry, "stat".into(), YVal::Str("p95".into()));
            map_put(&mut entry, "unit".into(), YVal::Str("ms".into()));
            to_f64(match threshold_ms {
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
        None | Some(Value::Null) => return Ok(Value::Object(Map::new())),
        Some(v) if v.is_object() => v.clone(),
        Some(_) => return Err("snapshot 'cost' must be an object".to_string()),
    };
    let model = match cost.get("model") {
        Some(Value::String(value)) if !value.is_empty() => value.clone(),
        Some(Value::String(_)) => return Err("snapshot cost.model must not be empty".to_string()),
        Some(_) => return Err("snapshot cost.model must be a string".to_string()),
        None => return Err("snapshot cost.model is required".to_string()),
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
        Some(v) if matches!(v, YVal::Obj(_)) => v,
        Some(_) => {
            return Err(format!(
                "model '{model}' pricing entry in ops/slo.yaml must be a mapping"
            ))
        }
        None => {
            return Err(format!(
                "model '{model}' has no price in ops/slo.yaml; add it instead of guessing"
            ))
        }
    };
    if y_get(price, "input").is_none() && y_get(price, "output").is_none() {
        return Err(format!(
            "model '{model}' has neither input nor output price in ops/slo.yaml; add it instead of guessing"
        ));
    }
    let price_in = match y_get(price, "input") {
        Some(v) => to_f64(v)?,
        None => 0.0,
    };
    let price_out = match y_get(price, "output") {
        Some(v) => to_f64(v)?,
        None => 0.0,
    };
    if !price_in.is_finite() || price_in < 0.0 || !price_out.is_finite() || price_out < 0.0 {
        return Err(format!(
            "model '{model}' prices in ops/slo.yaml must be finite non-negative numbers"
        ));
    }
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
    if !tokens_in.is_finite() || tokens_in < 0.0 || !tokens_out.is_finite() || tokens_out < 0.0 {
        return Err("cost.tokens_in and cost.tokens_out must be finite non-negative numbers".to_string());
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

fn fmt_set(set: &BTreeSet<String>) -> String {
    set.iter().cloned().collect::<Vec<_>>().join(", ")
}

fn snapshot_profile(snapshot: &Value) -> Result<Option<&str>, String> {
    match snapshot.get("profile") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) if value.is_empty() => Ok(None),
        Some(Value::String(value)) => Ok(Some(value.as_str())),
        Some(other) => Err(format!(
            "snapshot profile must be a string, got {other}"
        )),
    }
}

fn slo_profile(slo: &YVal) -> String {
    match y_get(slo, "profile") {
        Some(value) if y_truthy(value) => y_str(value),
        _ => "local-mock".to_string(),
    }
}

fn snapshot_metadata(snapshot: &Value) -> Value {
    let mut out = Map::new();
    for key in [
        "profile",
        "source",
        "measured_at",
        "measured_at_epoch_s",
        "status",
        "window_days",
    ] {
        if let Some(value) = snapshot.get(key) {
            out.insert(key.to_string(), value.clone());
        }
    }
    let status_provisional = snapshot
        .get("status")
        .and_then(Value::as_str)
        .map(|status| status.eq_ignore_ascii_case("provisional"))
        .unwrap_or(false);
    let provisional_flag = snapshot
        .get("provisional")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    out.insert(
        "provisional".into(),
        Value::Bool(status_provisional || provisional_flag),
    );
    Value::Object(out)
}

fn validate_baseline_inputs(
    snapshot_source: &str,
    baseline_source: Option<&str>,
) -> Result<(), String> {
    let Some(baseline) = baseline_source else {
        return Ok(());
    };
    if snapshot_source == baseline {
        return Err(format!(
            "baseline {baseline} is the same input as the candidate snapshot; regression comparison needs a distinct candidate and reference"
        ));
    }
    if snapshot_source != "-" && baseline != "-" {
        if let (Ok(candidate), Ok(reference)) = (
            fs::canonicalize(snapshot_source),
            fs::canonicalize(baseline),
        ) {
            if candidate == reference {
                return Err(format!(
                    "baseline {baseline} resolves to the same file as the candidate snapshot; regression comparison needs a distinct candidate and reference"
                ));
            }
        }
    }
    Ok(())
}

fn report_ids(report: &Value, field: &str) -> BTreeSet<String> {
    report
        .get(field)
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(|value| value.to_string()))
                .collect()
        })
        .unwrap_or_default()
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
    let declared_profiles: BTreeSet<String> = slos
        .iter()
        .map(slo_profile)
        .filter(|profile| !profile.is_empty())
        .collect();
    let declared_classes: BTreeSet<String> = slos
        .iter()
        .filter_map(|slo| match y_get(slo, "class") {
            Some(value) if y_truthy(value) => Some(y_str(value)),
            _ => None,
        })
        .filter(|class| !class.is_empty())
        .collect();
    let candidate_profile = snapshot_profile(snapshot)?.map(|value| value.to_string());

    let mut selected_profile: Option<String> = None;
    match profile {
        Some(requested) => {
            if !declared_profiles.contains(requested) {
                return Err(format!(
                    "unknown profile '{requested}' (declared profiles: [{}])",
                    fmt_set(&declared_profiles)
                ));
            }
            if let Some(candidate) = &candidate_profile {
                if candidate.as_str() != requested {
                    return Err(format!(
                        "snapshot profile '{candidate}' is incompatible with requested profile '{requested}'"
                    ));
                }
            }
            selected_profile = Some(requested.to_string());
        }
        None => {
            if let Some(candidate) = &candidate_profile {
                if !declared_profiles.contains(candidate) {
                    return Err(format!(
                        "snapshot profile '{candidate}' is not declared in ops/slo.yaml (declared profiles: [{}])",
                        fmt_set(&declared_profiles)
                    ));
                }
                selected_profile = Some(candidate.clone());
            }
        }
    }
    let mut selected_class: Option<String> = None;
    if let Some(requested) = klass {
        if !declared_classes.contains(requested) {
            return Err(format!(
                "unknown class '{requested}' (declared classes: [{}])",
                fmt_set(&declared_classes)
            ));
        }
        selected_class = Some(requested.to_string());
    }
    if let Some(base) = baseline {
        let candidate = candidate_profile.as_deref().ok_or_else(|| {
            "regression comparison requires a candidate snapshot profile".to_string()
        })?;
        let reference = snapshot_profile(base)?.ok_or_else(|| {
            "regression comparison requires a baseline snapshot profile".to_string()
        })?;
        if candidate != reference {
            return Err(format!(
                "baseline profile '{reference}' is incompatible with candidate profile '{candidate}'"
            ));
        }
    }
    let selected: Vec<&YVal> = slos
        .iter()
        .filter(|slo| {
            if let Some(selected) = selected_profile.as_deref() {
                if slo_profile(slo) != selected {
                    return false;
                }
            }
            if let Some(selected) = selected_class.as_deref() {
                let slo_class = match y_get(slo, "class") {
                    Some(value) if y_truthy(value) => y_str(value),
                    _ => String::new(),
                };
                if slo_class != selected {
                    return false;
                }
            }
            true
        })
        .collect();
    if selected.is_empty() {
        return Err(format!(
            "selector profile={} class={} matched no SLO objectives (selected=0)",
            selected_profile.as_deref().unwrap_or("all"),
            selected_class.as_deref().unwrap_or("all"),
        ));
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
    if !max_reg.is_finite() || max_reg < 0.0 {
        return Err(format!(
            "max regression percentage must be a finite non-negative number, got {max_reg}"
        ));
    }
    let mut results: Vec<Value> = Vec::new();
    let mut breaches: Vec<Value> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let mut selected_ids: Vec<String> = Vec::new();
    let mut evaluated_ids: Vec<String> = Vec::new();
    let mut skipped_ids: Vec<String> = Vec::new();
    let mut checked: usize = 0;
    for slo in &selected {
        let slo_id = y_str_opt(y_get(slo, "id"));
        selected_ids.push(slo_id.clone());
        let profile_value = match y_get(slo, "profile") {
            Some(value) if y_truthy(value) => y_to_json(value),
            _ => Value::String(slo_profile(slo)),
        };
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
        if op != "lte" && op != "gte" {
            return Err(format!("unsupported op '{op}' for SLO {slo_id}; expected lte or gte"));
        }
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
                skipped_ids.push(slo_id.clone());
                if allow_missing {
                    warnings.push(format!("{slo_id}[{stat}]: skipped — {problem_text}"));
                    continue;
                }
                breaches.push(json_obj(vec![
                    ("kind", Value::String("missing".into())),
                    ("id", Value::String(slo_id.clone())),
                    ("source", Value::String(metric.clone())),
                    ("stat", Value::String(stat.clone())),
                    ("target", jnum(target)?),
                    ("value", Value::Null),
                    ("unit", y_get_json(slo, "unit")),
                    ("window", y_get_json(slo, "window")),
                    ("profile", profile_value.clone()),
                    ("class", y_get_json(slo, "class")),
                    ("detail", Value::String(problem_text)),
                ]));
                continue;
            }
        };
        checked += 1;
        evaluated_ids.push(slo_id.clone());
        let met = if op == "gte" { value >= target } else { value <= target };
        let entry = json_obj(vec![
            ("id", Value::String(slo_id.clone())),
            ("source", Value::String(metric.clone())),
            ("stat", Value::String(stat.clone())),
            ("op", Value::String(op.clone())),
            ("target", jnum(target)?),
            ("value", jnum(value)?),
            ("unit", y_get_json(slo, "unit")),
            ("window", y_get_json(slo, "window")),
            ("profile", profile_value),
            ("class", y_get_json(slo, "class")),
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
            if op == "lte" && base_value > 0.0 {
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
            } else if op == "lte" && base_value == 0.0 && value > 0.0 {
                let mut breach = entry.as_object().map(|o| o.clone()).unwrap_or_default();
                breach.insert("kind".into(), Value::String("regression".into()));
                breach.insert("baseline".into(), jnum(base_value)?);
                breach.insert("delta_pct".into(), Value::Null);
                breach.insert(
                    "detail".into(),
                    Value::String(format!(
                        "{} is above the baseline 0 (limit {:.0}%)",
                        py_float(value),
                        max_reg
                    )),
                );
                breaches.push(Value::Object(breach));
            }
        }
    }
    let selected_count = selected_ids.len();
    let evaluated_count = checked;
    let skipped_count = skipped_ids.len();
    let complete = selected_count > 0 && evaluated_count == selected_count && skipped_count == 0;
    let completeness = if evaluated_count == 0 {
        "empty"
    } else if complete {
        "complete"
    } else {
        "incomplete"
    };
    if evaluated_count == 0 {
        breaches.push(json_obj(vec![
            ("kind", Value::String("incomplete".into())),
            ("id", Value::String("<selection>".into())),
            ("stat", Value::String("value".into())),
            ("target", Value::Null),
            ("value", Value::Null),
            ("unit", Value::Null),
            ("window", Value::Null),
            (
                "detail",
                Value::String(format!(
                    "no selected SLO metric was measured (selected {selected_count}, skipped {skipped_count}); missing evidence cannot pass even in diagnostic mode"
                )),
            ),
        ]));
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
    if !alert_pct.is_finite() || alert_pct < 0.0 {
        return Err(format!(
            "cost_budgets.alert_at_pct must be a finite non-negative number, got {alert_pct}"
        ));
    }
    let snapshot_profile_value = snapshot.get("profile").cloned().unwrap_or(Value::Null);
    if let Some(conversation_budget) = y_get(budgets, "conversation_usd").filter(|v| y_truthy(*v)) {
        let budget = to_f64(conversation_budget)?;
        if !budget.is_finite() || budget < 0.0 {
            return Err(
                "cost_budgets.conversation_usd must be a finite non-negative number".to_string(),
            );
        }
        let (conversation, _) = resolve_metric(snapshot, "cost.conversation_usd", "value")?;
        if let Some(conversation) = conversation {
            if conversation > budget {
                breaches.push(json_obj(vec![
                    ("kind", Value::String("budget".into())),
                    ("id", Value::String("cost.conversation_usd".into())),
                    ("source", Value::String("cost.conversation_usd".into())),
                    ("stat", Value::String("value".into())),
                    ("op", Value::String("lte".into())),
                    ("target", jnum(budget)?),
                    ("value", jnum(conversation)?),
                    ("unit", Value::String("USD".into())),
                    ("window", Value::Null),
                    ("profile", snapshot_profile_value.clone()),
                    ("class", Value::String("cost".into())),
                    ("met", Value::Bool(false)),
                    (
                        "detail",
                        Value::String(format!(
                            "cost.conversation_usd {} exceeds the {} budget in cost_budgets",
                            py_float(conversation),
                            y_str(conversation_budget)
                        )),
                    ),
                ]));
            }
        }
    }
    let (tenant_day, _) = resolve_metric(snapshot, "cost.tenant_day_usd", "value")?;
    if let (Some(quota_value), Some(tenant_day)) = (quota, tenant_day) {
        let quota_num = to_f64(quota_value)?;
        if !quota_num.is_finite() || quota_num < 0.0 {
            return Err("cost_budgets.tenant_day_usd must be a finite non-negative number".to_string());
        }
        if tenant_day >= quota_num * alert_pct / 100.0 {
            warnings.push(format!(
                "cost.tenant_day_usd {} is past {:.0}% of the {} quota",
                py_float(tenant_day),
                alert_pct,
                y_str(quota_value)
            ));
        }
        if tenant_day > quota_num {
            breaches.push(json_obj(vec![
                ("kind", Value::String("budget".into())),
                ("id", Value::String("cost.tenant_day_usd".into())),
                ("source", Value::String("cost.tenant_day_usd".into())),
                ("stat", Value::String("value".into())),
                ("op", Value::String("lte".into())),
                ("target", jnum(quota_num)?),
                ("value", jnum(tenant_day)?),
                ("unit", Value::String("USD".into())),
                ("window", Value::Null),
                ("profile", snapshot_profile_value),
                ("class", Value::String("cost".into())),
                ("met", Value::Bool(false)),
                (
                    "detail",
                    Value::String(format!(
                        "cost.tenant_day_usd {} exceeds the {} hard quota in cost_budgets",
                        py_float(tenant_day),
                        y_str(quota_value)
                    )),
                ),
            ]));
        }
    }
    let cost_out = match snapshot.get("_cost") {
        Some(v) if j_truthy(v) => v.clone(),
        _ => Value::Object(Map::new()),
    };
    let comparison = if baseline.is_some() {
        "baseline-regression"
    } else {
        "threshold-validation"
    };
    Ok(json_obj(vec![
        ("ok", Value::Bool(breaches.is_empty())),
        ("config_version", match y_get(config, "version") { Some(v) => y_to_json(v), None => Value::Null }),
        ("profile", match selected_profile { Some(p) => Value::String(p), None => Value::Null }),
        ("class", match selected_class { Some(c) => Value::String(c), None => Value::Null }),
        ("comparison", Value::String(comparison.into())),
        ("selected", Value::from(selected_count as u64)),
        ("evaluated", Value::from(evaluated_count as u64)),
        ("skipped", Value::from(skipped_count as u64)),
        ("breached", Value::from(breaches.len() as u64)),
        ("complete", Value::Bool(complete)),
        ("completeness", Value::String(completeness.into())),
        ("selected_ids", Value::Array(selected_ids.into_iter().map(Value::String).collect())),
        ("evaluated_ids", Value::Array(evaluated_ids.into_iter().map(Value::String).collect())),
        ("skipped_ids", Value::Array(skipped_ids.into_iter().map(Value::String).collect())),
        ("snapshot", snapshot_metadata(snapshot)),
        ("baseline", match baseline { Some(base) => snapshot_metadata(base), None => Value::Null }),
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
    let class = match report.get("class") {
        Some(Value::String(s)) if !s.is_empty() => s.clone(),
        _ => "all".to_string(),
    };
    let selected = report.get("selected").map(j_str).unwrap_or_else(|| "None".to_string());
    let evaluated = report
        .get("evaluated")
        .or_else(|| report.get("checked"))
        .map(j_str)
        .unwrap_or_else(|| "None".to_string());
    let skipped = report.get("skipped").map(j_str).unwrap_or_else(|| "None".to_string());
    let completeness = report
        .get("completeness")
        .map(j_str)
        .unwrap_or_else(|| "None".to_string());
    let breach_list = report.get("breaches").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let breached = report
        .get("breached")
        .map(j_str)
        .unwrap_or_else(|| breach_list.len().to_string());
    let mut lines: Vec<String> = vec![format!(
        "SLO check: profile={profile} class={class} selected={selected} evaluated={evaluated} skipped={skipped} breached={breached} completeness={completeness}"
    )];
    if let Some(ids) = report.get("selected_ids").and_then(|v| v.as_array()) {
        let rendered: Vec<String> = ids.iter().map(j_str).collect();
        if !rendered.is_empty() {
            lines.push(format!("  selected IDs: {}", rendered.join(", ")));
        }
    }
    if let Some(slos) = report.get("slos").and_then(|v| v.as_array()) {
        for entry in slos {
            let status = if entry.get("met").and_then(|v| v.as_bool()).unwrap_or(false) { "PASS" } else { "FAIL" };
            let unit = match entry.get("unit") {
                Some(Value::String(s)) if !s.is_empty() => s.clone(),
                _ => String::new(),
            };
            lines.push(format!(
                "  {status} {}[{}] {} {} {} {} ({}) source={}",
                j_str(entry.get("id").unwrap_or(&Value::Null)),
                j_str(entry.get("stat").unwrap_or(&Value::Null)),
                j_str(entry.get("value").unwrap_or(&Value::Null)),
                j_str(entry.get("op").unwrap_or(&Value::Null)),
                j_str(entry.get("target").unwrap_or(&Value::Null)),
                unit,
                j_str(entry.get("window").unwrap_or(&Value::Null)),
                j_str(entry.get("source").unwrap_or(&Value::Null))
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

fn flat_objective_fields(text: &str) -> Result<BTreeMap<String, BTreeMap<String, String>>, String> {
    let mut grouped: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    for raw in text.lines() {
        let line = strip_comment(raw);
        let trimmed = line.trim();
        if trimmed.is_empty() || !trimmed.starts_with("objective.") {
            continue;
        }
        let (key, value) = trimmed
            .split_once(':')
            .ok_or_else(|| format!("expected 'key: value', got {trimmed:?}"))?;
        let key = key.trim();
        let rest = key
            .strip_prefix("objective.")
            .ok_or_else(|| format!("bad objective key {key:?}"))?;
        let (identifier, field) = rest
            .split_once('.')
            .ok_or_else(|| format!("bad objective key {key:?}"))?;
        if identifier.is_empty() || field.is_empty() {
            return Err(format!("bad objective key {key:?}"));
        }
        grouped
            .entry(identifier.to_string())
            .or_default()
            .insert(field.to_string(), value.trim().to_string());
    }
    Ok(grouped)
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
    let config_text = match fs::read_to_string(config_path) {
        Ok(text) => text,
        Err(e) => {
            eprintln!("self-test: cannot read {}: {e}", config_path.display());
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
    let parsed_ids: BTreeSet<String> = slos
        .iter()
        .map(|slo| y_str_opt(y_get(slo, "id")))
        .collect();
    match flat_objective_fields(&config_text) {
        Ok(flat_rows) => {
            let flat_ids: BTreeSet<String> = flat_rows.keys().cloned().collect();
            record(
                parsed_ids == flat_ids,
                "flat objective reader agrees with the YAML subset parser",
                &mut checks,
                &mut failures,
            );
            let flat_hotpath = flat_rows
                .values()
                .filter(|fields| {
                    fields.get("profile").map(|value| value == "hotpath").unwrap_or(false)
                })
                .count();
            record(
                flat_hotpath == 4,
                "flat objective reader sees all four hotpath objectives",
                &mut checks,
                &mut failures,
            );
        }
        Err(error) => record(
            false,
            &format!("flat objective reader failed: {error}"),
            &mut checks,
            &mut failures,
        ),
    }
    record(slos.len() >= 10, "config declares the SLO table", &mut checks, &mut failures);
    record(mock_zero, "mock model is priced at zero", &mut checks, &mut failures);
    let local: Vec<&YVal> = slos
        .iter()
        .filter(|slo| y_get(slo, "profile").map(y_str).unwrap_or_else(|| "None".to_string()) == "local-mock")
        .collect();
    let local_ids: BTreeSet<String> = local
        .iter()
        .map(|slo| y_str_opt(y_get(slo, "id")))
        .collect();
    let hotpath_slos: Vec<&YVal> = slos
        .iter()
        .filter(|slo| y_get(slo, "profile").map(y_str).unwrap_or_else(|| "None".to_string()) == "hotpath")
        .collect();
    record(!local.is_empty(), "config declares local-mock objectives", &mut checks, &mut failures);
    record(
        hotpath_slos.len() == 4,
        "config declares all four hotpath objectives",
        &mut checks,
        &mut failures,
    );
    let body: Result<(), String> = (|| {
        let tmp = TempDir::new()?;
        let passing = snapshot_at(&local, 0.5, "local-mock")?;
        let failing = snapshot_at(&local, 2.0, "local-mock")?;
        let passing_path = tmp.path.join("passing.json");
        let failing_path = tmp.path.join("failing.json");
        let passing_path_str = passing_path.to_string_lossy().to_string();
        let failing_path_str = failing_path.to_string_lossy().to_string();
        fs::write(&passing_path, serde_json::to_string(&passing).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        fs::write(&failing_path, serde_json::to_string(&failing).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        let ok_report = evaluate(&config, &load_snapshot(&passing_path_str)?, None, None, false, None, None)?;
        record(ok_report.get("ok").and_then(|v| v.as_bool()) == Some(true), "a snapshot under every budget passes", &mut checks, &mut failures);
        record(ok_report.get("checked").and_then(|v| v.as_u64()) == Some(local.len() as u64), "every local-mock SLO is evaluated", &mut checks, &mut failures);
        record(
            ok_report.get("selected").and_then(|v| v.as_u64()) == Some(local.len() as u64)
                && ok_report.get("evaluated").and_then(|v| v.as_u64()) == Some(local.len() as u64)
                && ok_report.get("skipped").and_then(|v| v.as_u64()) == Some(0)
                && ok_report.get("complete").and_then(|v| v.as_bool()) == Some(true)
                && report_ids(&ok_report, "evaluated_ids") == local_ids,
            "local-mock report tracks selected, evaluated, skipped and complete counts",
            &mut checks,
            &mut failures,
        );
        let bad_report = evaluate(&config, &load_snapshot(&failing_path_str)?, None, None, false, None, None)?;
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
        record(
            regression_report.get("comparison").and_then(|v| v.as_str()) == Some("baseline-regression")
                && regression_report.get("complete").and_then(|v| v.as_bool()) == Some(true),
            "regression comparison is separate from threshold validation",
            &mut checks,
            &mut failures,
        );
        let hotpath_profile_baseline = snapshot_at(&local, 0.5, "hotpath")?;
        record(
            evaluate(&config, &base_snapshot, Some(&hotpath_profile_baseline), None, false, None, None).is_err(),
            "baseline profile mismatch is rejected",
            &mut checks,
            &mut failures,
        );
        record(
            validate_baseline_inputs(&passing_path_str, Some(passing_path_str.as_str())).is_err(),
            "baseline must be a distinct input from the candidate",
            &mut checks,
            &mut failures,
        );
        record(
            validate_baseline_inputs(&passing_path_str, Some(failing_path_str.as_str())).is_ok(),
            "distinct candidate and baseline inputs are accepted",
            &mut checks,
            &mut failures,
        );

        // API class: both identifiers are evaluated below, at and above 500 ms.
        let api_expected: BTreeSet<String> = ["api_p95", "rest_p95"]
            .iter()
            .map(|id| id.to_string())
            .collect();
        let api_snapshot = |p95: f64| -> Result<Value, String> {
            Ok(json_obj(vec![
                ("profile", Value::String("local-mock".into())),
                (
                    "metrics",
                    json_obj(vec![(
                        "rest.api_ms",
                        json_obj(vec![("p95", jnum(p95)?)]),
                    )]),
                ),
            ]))
        };
        let api_below = evaluate(&config, &api_snapshot(499.0)?, None, None, false, None, Some("api"))?;
        record(
            api_below.get("ok").and_then(|v| v.as_bool()) == Some(true)
                && api_below.get("selected").and_then(|v| v.as_u64()) == Some(2)
                && api_below.get("evaluated").and_then(|v| v.as_u64()) == Some(2)
                && report_ids(&api_below, "selected_ids") == api_expected
                && report_ids(&api_below, "evaluated_ids") == api_expected,
            "API p95 below threshold evaluates api_p95 and rest_p95",
            &mut checks,
            &mut failures,
        );
        let api_at = evaluate(&config, &api_snapshot(500.0)?, None, None, false, None, Some("api"))?;
        record(
            api_at.get("ok").and_then(|v| v.as_bool()) == Some(true)
                && api_at.get("evaluated").and_then(|v| v.as_u64()) == Some(2)
                && report_ids(&api_at, "evaluated_ids") == api_expected,
            "API p95 exactly at threshold evaluates both API ids and passes",
            &mut checks,
            &mut failures,
        );
        let api_above = evaluate(&config, &api_snapshot(501.0)?, None, None, false, None, Some("api"))?;
        let api_above_breaches = api_above.get("breaches").and_then(|v| v.as_array()).cloned().unwrap_or_default();
        let api_breach_ids: BTreeSet<String> = api_above_breaches
            .iter()
            .filter(|breach| breach.get("kind").and_then(|v| v.as_str()) == Some("budget"))
            .filter_map(|breach| breach.get("id").and_then(|v| v.as_str()).map(|id| id.to_string()))
            .collect();
        record(
            api_above.get("ok").and_then(|v| v.as_bool()) == Some(false)
                && api_above.get("evaluated").and_then(|v| v.as_u64()) == Some(2)
                && api_breach_ids == api_expected,
            "API p95 above threshold fails both intended API ids",
            &mut checks,
            &mut failures,
        );

        // Hotpath profile: four microsecond budgets, complete metadata.
        let hotpath_metrics = json_obj(vec![
            ("hotpath.locale_parse_us", json_obj(vec![("p95", jnum(5.0)?)])),
            ("hotpath.locale_negotiate_us", json_obj(vec![("p95", jnum(4.0)?)])),
            ("hotpath.i18n_message_us", json_obj(vec![("p95", jnum(12.0)?)])),
            ("hotpath.regex_cache_us", json_obj(vec![("p95", jnum(8.0)?)])),
        ]);
        let hotpath_snapshot = json_obj(vec![
            ("profile", Value::String("hotpath".into())),
            ("source", Value::String("bottest/tests/slo_budget_test.rs".into())),
            ("measured_at_epoch_s", Value::from(1_700_000_000u64)),
            ("status", Value::String("provisional".into())),
            ("window_days", Value::from(0u64)),
            ("metrics", hotpath_metrics.clone()),
        ]);
        let hotpath_expected: BTreeSet<String> = [
            "hotpath_locale_parse_us",
            "hotpath_locale_negotiate_us",
            "hotpath_i18n_message_us",
            "hotpath_regex_cache_us",
        ]
        .iter()
        .map(|id| id.to_string())
        .collect();
        let hotpath_report = evaluate(&config, &hotpath_snapshot, None, None, false, Some("hotpath"), None)?;
        record(
            hotpath_report.get("ok").and_then(|v| v.as_bool()) == Some(true)
                && hotpath_report.get("selected").and_then(|v| v.as_u64()) == Some(4)
                && hotpath_report.get("evaluated").and_then(|v| v.as_u64()) == Some(4)
                && hotpath_report.get("skipped").and_then(|v| v.as_u64()) == Some(0)
                && hotpath_report.get("complete").and_then(|v| v.as_bool()) == Some(true)
                && report_ids(&hotpath_report, "evaluated_ids") == hotpath_expected,
            "hotpath profile evaluates all four configured microsecond budgets",
            &mut checks,
            &mut failures,
        );
        let hotpath_results = hotpath_report
            .get("slos")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        let hotpath_units: BTreeSet<String> = hotpath_results
            .iter()
            .filter_map(|entry| entry.get("unit").and_then(|v| v.as_str()).map(|unit| unit.to_string()))
            .collect();
        let hotpath_targets: BTreeSet<String> = hotpath_results
            .iter()
            .filter_map(|entry| entry.get("target").and_then(|v| v.as_f64()).map(|target| format!("{target:.0}")))
            .collect();
        record(
            hotpath_results.len() == 4
                && hotpath_units == BTreeSet::from(["us".to_string()])
                && hotpath_targets
                    == BTreeSet::from([
                        "10".to_string(),
                        "20".to_string(),
                        "30".to_string(),
                        "60".to_string(),
                    ]),
            "hotpath budgets appear in microseconds with the configured thresholds",
            &mut checks,
            &mut failures,
        );
        let hotpath_meta = hotpath_report.get("snapshot").cloned().unwrap_or(Value::Null);
        record(
            hotpath_meta.get("profile").and_then(|v| v.as_str()) == Some("hotpath")
                && hotpath_meta.get("source").and_then(|v| v.as_str())
                    == Some("bottest/tests/slo_budget_test.rs")
                && hotpath_meta.get("measured_at_epoch_s").and_then(|v| v.as_u64())
                    == Some(1_700_000_000)
                && hotpath_meta.get("status").and_then(|v| v.as_str()) == Some("provisional")
                && hotpath_meta.get("provisional").and_then(|v| v.as_bool()) == Some(true),
            "report carries snapshot profile, source, measurement time and provisional status",
            &mut checks,
            &mut failures,
        );
        let mut partial_hotpath_metrics = hotpath_metrics.clone();
        if let Some(metrics) = partial_hotpath_metrics.as_object_mut() {
            metrics.remove("hotpath.regex_cache_us");
        }
        let partial_hotpath_snapshot = json_obj(vec![
            ("profile", Value::String("hotpath".into())),
            ("metrics", partial_hotpath_metrics),
        ]);
        let partial_hotpath = evaluate(
            &config,
            &partial_hotpath_snapshot,
            None,
            None,
            true,
            Some("hotpath"),
            None,
        )?;
        let partial_hotpath_warned = partial_hotpath
            .get("warnings")
            .and_then(|v| v.as_array())
            .map(|warnings| {
                warnings.iter().any(|warning| {
                    warning
                        .as_str()
                        .map(|text| text.contains("hotpath_regex_cache_us") && text.contains("skipped"))
                        .unwrap_or(false)
                })
            })
            .unwrap_or(false);
        record(
            partial_hotpath.get("ok").and_then(|v| v.as_bool()) == Some(true)
                && partial_hotpath.get("evaluated").and_then(|v| v.as_u64()) == Some(3)
                && partial_hotpath.get("skipped").and_then(|v| v.as_u64()) == Some(1)
                && partial_hotpath.get("complete").and_then(|v| v.as_bool()) == Some(false)
                && partial_hotpath.get("completeness").and_then(|v| v.as_str()) == Some("incomplete")
                && partial_hotpath_warned
                && report_ids(&partial_hotpath, "skipped_ids")
                    == BTreeSet::from(["hotpath_regex_cache_us".to_string()]),
            "one unavailable hotpath measurement reports its reason and incomplete state",
            &mut checks,
            &mut failures,
        );

        let mut partial_metrics = passing
            .get("metrics")
            .cloned()
            .unwrap_or_else(|| Value::Object(Map::new()));
        if let Some(metrics) = partial_metrics.as_object_mut() {
            metrics.remove("queue.wait_ms");
        }
        let partial_snapshot = json_obj(vec![
            ("profile", Value::String("local-mock".into())),
            ("metrics", partial_metrics),
        ]);
        let partial_strict = evaluate(&config, &partial_snapshot, None, None, false, None, None)?;
        let partial_missing_has_detail = partial_strict
            .get("breaches")
            .and_then(|v| v.as_array())
            .map(|breaches| {
                breaches.iter().any(|breach| {
                    breach.get("kind").and_then(|v| v.as_str()) == Some("missing")
                        && breach
                            .get("detail")
                            .and_then(|v| v.as_str())
                            .map(|detail| detail.contains("not present"))
                            .unwrap_or(false)
                })
            })
            .unwrap_or(false);
        record(
            partial_strict.get("ok").and_then(|v| v.as_bool()) == Some(false)
                && partial_strict.get("evaluated").and_then(|v| v.as_u64())
                    == Some((local.len() - 1) as u64)
                && partial_strict.get("skipped").and_then(|v| v.as_u64()) == Some(1)
                && partial_strict.get("completeness").and_then(|v| v.as_str()) == Some("incomplete")
                && partial_missing_has_detail,
            "one unavailable local-mock measurement fails closed with a visible reason",
            &mut checks,
            &mut failures,
        );
        let partial_tolerant = evaluate(&config, &partial_snapshot, None, None, true, None, None)?;
        let partial_tolerant_warned = partial_tolerant
            .get("warnings")
            .and_then(|v| v.as_array())
            .map(|warnings| {
                warnings.iter().any(|warning| {
                    warning
                        .as_str()
                        .map(|text| text.contains("queue_p95") && text.contains("skipped"))
                        .unwrap_or(false)
                })
            })
            .unwrap_or(false);
        record(
            partial_tolerant.get("ok").and_then(|v| v.as_bool()) == Some(true)
                && partial_tolerant.get("skipped").and_then(|v| v.as_u64()) == Some(1)
                && partial_tolerant.get("complete").and_then(|v| v.as_bool()) == Some(false)
                && partial_tolerant.get("completeness").and_then(|v| v.as_str()) == Some("incomplete")
                && partial_tolerant_warned,
            "diagnostic mode keeps a partial measurement warning and incomplete state",
            &mut checks,
            &mut failures,
        );

        // Selector and input errors never pass with zero checks.
        record(
            evaluate(&config, &passing, None, None, false, None, Some("apii")).is_err(),
            "misspelled class selector is rejected",
            &mut checks,
            &mut failures,
        );
        record(
            evaluate(&config, &passing, None, None, false, Some("hotpth"), None).is_err(),
            "unknown profile selector is rejected",
            &mut checks,
            &mut failures,
        );
        record(
            evaluate(
                &config,
                &hotpath_snapshot,
                None,
                None,
                false,
                Some("hotpath"),
                Some("api"),
            )
            .is_err(),
            "empty profile and class intersection is rejected",
            &mut checks,
            &mut failures,
        );
        let unknown_profile_snapshot = json_obj(vec![
            ("profile", Value::String("staging".into())),
            (
                "metrics",
                passing
                    .get("metrics")
                    .cloned()
                    .unwrap_or_else(|| Value::Object(Map::new())),
            ),
        ]);
        record(
            evaluate(&config, &unknown_profile_snapshot, None, None, false, None, None).is_err(),
            "undeclared snapshot profile is rejected",
            &mut checks,
            &mut failures,
        );
        let malformed_snapshot = json_obj(vec![
            ("profile", Value::String("local-mock".into())),
            (
                "metrics",
                json_obj(vec![(
                    "rest.api_ms",
                    json_obj(vec![("p95", Value::String("slow".into()))]),
                )]),
            ),
        ]);
        record(
            evaluate(&config, &malformed_snapshot, None, None, false, None, Some("api")).is_err(),
            "malformed metric value is an input error, not an over-budget result",
            &mut checks,
            &mut failures,
        );
        record(
            api_above.get("ok").and_then(|v| v.as_bool()) == Some(false),
            "a valid over-budget value produces a failed comparison report",
            &mut checks,
            &mut failures,
        );
        record(
            evaluate(&config, &passing, None, None, false, Some(""), None).is_err(),
            "empty profile selector is rejected",
            &mut checks,
            &mut failures,
        );
        record(
            evaluate(&config, &passing, None, None, false, None, Some("")).is_err(),
            "empty class selector is rejected",
            &mut checks,
            &mut failures,
        );
        let bad_profile_snapshot = json_obj(vec![
            ("profile", Value::from(7u64)),
            ("metrics", Value::Object(Map::new())),
        ]);
        record(
            evaluate(&config, &bad_profile_snapshot, None, None, false, None, None).is_err(),
            "non-string snapshot profile is rejected",
            &mut checks,
            &mut failures,
        );
        record(
            parse_simple_yaml("version: 1\nstray: value\n  nested: nope\n").is_err(),
            "YAML subset parser rejects unconsumed indented content",
            &mut checks,
            &mut failures,
        );
        let quoted_hash = parse_simple_yaml("owner: 'on#call'\n")
            .ok()
            .and_then(|parsed| y_get(&parsed, "owner").map(y_str));
        record(
            quoted_hash == Some("on#call".to_string()),
            "YAML subset parser keeps a '#' inside single quotes",
            &mut checks,
            &mut failures,
        );
        let config_error = |yaml: &str| parse_simple_yaml(yaml).and_then(expand_objectives).is_err();
        record(
            config_error("objective.bad.metric: latnecy\nobjective.bad.target: 0.99\n"),
            "unrecognized metric kind is rejected",
            &mut checks,
            &mut failures,
        );
        record(
            config_error("objective.bad.metric: error_rate\nobjective.bad.target: 1.5\n"),
            "out-of-range target ratio is rejected",
            &mut checks,
            &mut failures,
        );
        record(
            config_error("objective.bad.metric: hotpath_latency\nobjective.bad.threshold_us: 10\nobjective.bad.threshold_ms: 10\n"),
            "hotpath objective with both microsecond and millisecond thresholds is rejected",
            &mut checks,
            &mut failures,
        );
        record(
            config_error("objective..target: 0.99\n"),
            "objective key with an empty identifier is rejected",
            &mut checks,
            &mut failures,
        );
        let bad_op_config = parse_simple_yaml(
            "slos:\n  - id: demo\n    target: 500\n    op: lt\n",
        )?;
        record(
            evaluate(
                &bad_op_config,
                &json_obj(vec![
                    ("profile", Value::String("local-mock".into())),
                    ("metrics", json_obj(vec![("demo", jnum(1.0)?)])),
                ]),
                None,
                None,
                false,
                None,
                None,
            )
            .is_err(),
            "unsupported comparison op is rejected",
            &mut checks,
            &mut failures,
        );
        let explicit_slos_config = parse_simple_yaml(
            "slos:\n  - id: demo\n    source: rest.api_ms\n    stat: p95\n    op: lte\n    target: 500\n",
        )?;
        let explicit_slos_report =
            evaluate(&explicit_slos_config, &passing, None, None, false, None, None)?;
        record(
            explicit_slos_report.get("ok").and_then(|v| v.as_bool()) == Some(true)
                && explicit_slos_report.get("selected").and_then(|v| v.as_u64()) == Some(1)
                && explicit_slos_report.get("profile").and_then(|v| v.as_str())
                    == Some("local-mock"),
            "explicit slos list without a profile defaults to local-mock",
            &mut checks,
            &mut failures,
        );
        let mut malformed_cost = json_obj(vec![
            ("metrics", Value::Object(Map::new())),
            ("cost", Value::String("gpt-4o-mini".into())),
        ]);
        record(
            apply_cost(&mut malformed_cost, &config).is_err(),
            "malformed snapshot cost block is rejected",
            &mut checks,
            &mut failures,
        );
        let bad_pricing_config = parse_simple_yaml("pricing:\n  models:\n    mock: free\n")?;
        let mut bad_pricing_snapshot = json_obj(vec![
            ("metrics", Value::Object(Map::new())),
            ("cost", json_obj(vec![
                ("model", Value::String("mock".into())),
                ("conversations", Value::from(1u64)),
                ("tokens_in", Value::from(1u64)),
                ("tokens_out", Value::from(1u64)),
            ])),
        ]);
        record(
            apply_cost(&mut bad_pricing_snapshot, &bad_pricing_config).is_err(),
            "non-mapping model price entry is rejected",
            &mut checks,
            &mut failures,
        );
        let zero_baseline = api_snapshot(0.0)?;
        let zero_candidate = api_snapshot(10.0)?;
        let zero_baseline_report = evaluate(
            &config,
            &zero_candidate,
            Some(&zero_baseline),
            None,
            false,
            None,
            Some("api"),
        )?;
        let zero_baseline_regression = zero_baseline_report
            .get("breaches")
            .and_then(|v| v.as_array())
            .map(|breaches| {
                breaches.iter().any(|breach| {
                    breach.get("kind").and_then(|v| v.as_str()) == Some("regression")
                        && breach.get("baseline").and_then(|v| v.as_f64()) == Some(0.0)
                })
            })
            .unwrap_or(false);
        record(
            zero_baseline_report.get("ok").and_then(|v| v.as_bool()) == Some(false)
                && zero_baseline_regression,
            "a rise from a zero baseline is reported as a regression breach",
            &mut checks,
            &mut failures,
        );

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
        let mut priced_over = priced.clone();
        if let Some(metrics) = priced_over.get_mut("metrics").and_then(|m| m.as_object_mut()) {
            metrics.insert("cost.conversation_usd".into(), jnum(0.02)?);
        }
        let priced_over_report = evaluate(&config, &priced_over, None, None, false, None, None)?;
        let conversation_breach = priced_over_report
            .get("breaches")
            .and_then(|v| v.as_array())
            .map(|breaches| {
                breaches.iter().any(|breach| {
                    breach.get("kind").and_then(|v| v.as_str()) == Some("budget")
                        && breach.get("id").and_then(|v| v.as_str())
                            == Some("cost.conversation_usd")
                })
            })
            .unwrap_or(false);
        record(
            priced_over_report.get("ok").and_then(|v| v.as_bool()) == Some(false)
                && conversation_breach,
            "cost per conversation above its budget fails closed",
            &mut checks,
            &mut failures,
        );
        let mut tenant_alert = priced.clone();
        if let Some(metrics) = tenant_alert.get_mut("metrics").and_then(|m| m.as_object_mut()) {
            metrics.insert("cost.tenant_day_usd".into(), jnum(8.0)?);
        }
        let tenant_alert_report = evaluate(&config, &tenant_alert, None, None, false, None, None)?;
        let tenant_alert_warned = tenant_alert_report
            .get("warnings")
            .and_then(|v| v.as_array())
            .map(|warnings| {
                warnings.iter().any(|warning| {
                    warning
                        .as_str()
                        .map(|text| text.contains("cost.tenant_day_usd") && text.contains("80%"))
                        .unwrap_or(false)
                })
            })
            .unwrap_or(false);
        record(
            tenant_alert_report.get("ok").and_then(|v| v.as_bool()) == Some(true)
                && tenant_alert_warned,
            "tenant daily cost exactly at the alert percentage warns without breaching",
            &mut checks,
            &mut failures,
        );
        let mut tenant_over = priced.clone();
        if let Some(metrics) = tenant_over.get_mut("metrics").and_then(|m| m.as_object_mut()) {
            metrics.insert("cost.tenant_day_usd".into(), jnum(11.0)?);
        }
        let tenant_over_report = evaluate(&config, &tenant_over, None, None, false, None, None)?;
        let tenant_breach = tenant_over_report
            .get("breaches")
            .and_then(|v| v.as_array())
            .map(|breaches| {
                breaches.iter().any(|breach| {
                    breach.get("kind").and_then(|v| v.as_str()) == Some("budget")
                        && breach.get("id").and_then(|v| v.as_str())
                            == Some("cost.tenant_day_usd")
                })
            })
            .unwrap_or(false);
        record(
            tenant_over_report.get("ok").and_then(|v| v.as_bool()) == Some(false)
                && tenant_breach,
            "tenant daily cost above the hard quota fails closed",
            &mut checks,
            &mut failures,
        );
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
        let missing_incomplete = missing_report
            .get("breaches")
            .and_then(|v| v.as_array())
            .map(|breaches| {
                breaches.iter().any(|breach| {
                    breach.get("kind").and_then(|v| v.as_str()) == Some("incomplete")
                })
            })
            .unwrap_or(false);
        record(
            missing_report.get("ok").and_then(|v| v.as_bool()) == Some(false)
                && missing_report.get("evaluated").and_then(|v| v.as_u64()) == Some(0)
                && missing_report.get("completeness").and_then(|v| v.as_str()) == Some("empty")
                && missing_incomplete,
            "missing metrics fail closed with empty completeness evidence",
            &mut checks,
            &mut failures,
        );
        let tolerant = evaluate(&config, &empty_metrics, None, None, true, None, None)?;
        let has_warnings = tolerant.get("warnings").and_then(|v| v.as_array()).map(|a| !a.is_empty()).unwrap_or(false);
        let tolerant_incomplete = tolerant
            .get("breaches")
            .and_then(|v| v.as_array())
            .map(|breaches| {
                breaches.iter().any(|breach| {
                    breach.get("kind").and_then(|v| v.as_str()) == Some("incomplete")
                })
            })
            .unwrap_or(false);
        record(
            tolerant.get("ok").and_then(|v| v.as_bool()) == Some(false)
                && tolerant.get("evaluated").and_then(|v| v.as_u64()) == Some(0)
                && tolerant.get("completeness").and_then(|v| v.as_str()) == Some("empty")
                && tolerant_incomplete
                && has_warnings,
            "--allow-missing still fails when every selected metric is missing",
            &mut checks,
            &mut failures,
        );

        let fixture_path = repo_root().join("perf").join("baselines").join("local-mock.json");
        let fixture_present = fixture_path.is_file();
        record(
            fixture_present,
            "committed local-mock fixture is present",
            &mut checks,
            &mut failures,
        );
        if fixture_present {
            let fixture = load_snapshot(&fixture_path.to_string_lossy())?;
            let fixture_report = evaluate(&config, &fixture, None, None, false, None, None)?;
            record(
                fixture_report.get("ok").and_then(|v| v.as_bool()) == Some(true)
                    && fixture_report.get("selected").and_then(|v| v.as_u64())
                        == Some(local.len() as u64)
                    && fixture_report.get("evaluated").and_then(|v| v.as_u64())
                        == Some(local.len() as u64)
                    && fixture_report.get("skipped").and_then(|v| v.as_u64()) == Some(0)
                    && fixture_report.get("completeness").and_then(|v| v.as_str())
                        == Some("complete")
                    && report_ids(&fixture_report, "evaluated_ids") == local_ids,
                "committed local-mock fixture evaluates the current objectives",
                &mut checks,
                &mut failures,
            );
            let fixture_meta = fixture_report.get("snapshot").cloned().unwrap_or(Value::Null);
            record(
                fixture_meta.get("profile").and_then(|v| v.as_str()) == Some("local-mock")
                    && fixture_meta.get("status").and_then(|v| v.as_str()) == Some("provisional")
                    && fixture_meta.get("provisional").and_then(|v| v.as_bool()) == Some(true)
                    && fixture_meta
                        .get("measured_at")
                        .and_then(|v| v.as_str())
                        .map(|value| !value.is_empty())
                        .unwrap_or(false)
                    && fixture_meta
                        .get("source")
                        .and_then(|v| v.as_str())
                        .map(|value| !value.is_empty())
                        .unwrap_or(false),
                "committed local-mock fixture retains measured time and provisional metadata",
                &mut checks,
                &mut failures,
            );
        }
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
    expect_ids: Vec<String>,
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
        expect_ids: Vec::new(),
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
            "--expect-id" => args.expect_ids.push(option_value(
                argv,
                &mut index,
                &inline,
                "--expect-id",
            )?),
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
        validate_baseline_inputs(&args.snapshot, args.baseline.as_deref())?;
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
        if !args.expect_ids.is_empty() {
            let evaluated_ids = report_ids(&report, "evaluated_ids");
            let missing: Vec<String> = args
                .expect_ids
                .iter()
                .filter(|expected| !evaluated_ids.contains(*expected))
                .cloned()
                .collect();
            if !missing.is_empty() {
                return Err(format!(
                    "expected SLO id(s) were not evaluated: {} (evaluated: [{}])",
                    missing.join(", "),
                    fmt_set(&evaluated_ids)
                ));
            }
        }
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
