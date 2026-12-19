use super::util::{
    curl_request, json_f64, json_i64, monotonic_secs, normalize_long_equals, py_dict_repr_pairs,
    py_float_repr, py_list_repr, py_str_value, py_truthy, take_value,
};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::env;
use std::fs;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

const CLASSES: [&str; 2] = ["interactive", "agent"];
const DEFAULT_DRIVE_PATH: &str = "/api/chat";
static NULL_VALUE: Value = Value::Null;

pub struct LlmArgs {
    pub base: String,
    pub token: String,
    pub drive_path: String,
    pub cycles: i64,
    pub min_admitted: i64,
    pub duration: f64,
    pub interval: f64,
    pub settle: f64,
    pub timeout: f64,
    pub metrics_path: String,
    pub profile: String,
    pub allow_refusals: bool,
    pub out: Option<String>,
    pub json: bool,
}

fn request(
    url: &str,
    token: &str,
    body: Option<&Value>,
    timeout: f64,
) -> Result<(u16, String), String> {
    let auth = format!("Bearer {}", token);
    let mut headers = vec![("Authorization", auth.as_str())];
    let content_type = "application/json";
    let data = match body {
        Some(value) => {
            headers.push(("Content-Type", content_type));
            Some(serde_json::to_vec(value).unwrap_or_default())
        }
        None => None,
    };
    let response = curl_request(url, &headers, data.as_deref(), timeout)?;
    Ok((
        response.status,
        String::from_utf8_lossy(&response.body).to_string(),
    ))
}

fn admission(base: &str, token: &str, timeout: f64) -> Result<Value, String> {
    let (status, text) = request(&format!("{}/ready", base), token, None, timeout)?;
    if status != 200 {
        return Err(format!("/ready answered {}", status));
    }
    let payload: Value = serde_json::from_str(&text)
        .map_err(|e| format!("cannot parse /ready JSON: {}", e))?;
    match payload.get("llm_admission") {
        Some(value) if value.is_object() && value.get("slots").is_some() => Ok(value.clone()),
        _ => Err("/ready has no llm_admission block (built without the llm feature?)".to_string()),
    }
}

fn metric_key(name: &str, labels: &[(String, String)]) -> String {
    let mut key = name.to_string();
    key.push('\u{1f}');
    for (k, v) in labels {
        key.push_str(k);
        key.push('=');
        key.push_str(v);
        key.push('\u{1f}');
    }
    key
}

fn parse_metrics(text: &str) -> HashMap<(String, Vec<(String, String)>), f64> {
    let mut series: HashMap<(String, Vec<(String, String)>), f64> = HashMap::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (name_and_labels, value_text) = match line.rsplit_once(' ') {
            Some((left, right)) => (left, right),
            None => ("", line),
        };
        let number = match value_text.trim().parse::<f64>() {
            Ok(value) => value,
            Err(_) => continue,
        };
        let mut name = name_and_labels.to_string();
        let mut labels: Vec<(String, String)> = Vec::new();
        if name_and_labels.contains('{') {
            if let Some((head, tail)) = name_and_labels.split_once('{') {
                name = head.to_string();
                let trimmed = tail.trim_end_matches('}');
                let mut pairs: BTreeMap<String, String> = BTreeMap::new();
                for part in trimmed.split(',') {
                    if let Some((key, raw_value)) = part.split_once('=') {
                        pairs.insert(
                            key.trim().to_string(),
                            raw_value.trim().trim_matches('"').to_string(),
                        );
                    }
                }
                labels = pairs.into_iter().collect();
            }
        }
        series.insert((name, labels), number);
    }
    series
}

fn metrics_json(series: &HashMap<(String, Vec<(String, String)>), f64>) -> Value {
    let mut map = Map::new();
    for ((name, labels), value) in series {
        map.insert(
            metric_key(name, labels),
            serde_json::Number::from_f64(*value)
                .map(Value::Number)
                .unwrap_or(Value::Null),
        );
    }
    Value::Object(map)
}

fn metrics(base: &str, token: &str, path: &str, timeout: f64) -> Value {
    for candidate in [path, "/api/metrics"] {
        let response = match request(&format!("{}{}", base, candidate), token, None, timeout) {
            Ok(response) => response,
            Err(_) => continue,
        };
        if response.0 == 200 && response.1.contains("gb_llm_slots_active") {
            return metrics_json(&parse_metrics(&response.1));
        }
    }
    Value::Null
}

fn round3(value: f64) -> f64 {
    (value * 1000.0).round() / 1000.0
}

fn sample(base: &str, token: &str, metrics_path: &str, timeout: f64) -> Result<Value, String> {
    let t_s = round3(monotonic_secs());
    let llm = admission(base, token, timeout)?;
    let metrics_value = metrics(base, token, metrics_path, timeout);
    Ok(json!({
        "t_s": t_s,
        "llm": llm,
        "metrics": metrics_value,
    }))
}

fn field_i64(value: &Value, key: &str, default: i64) -> i64 {
    match value.get(key) {
        Some(v) => json_i64(v),
        None => default,
    }
}

fn block<'a>(value: &'a Value, key: &str) -> &'a Value {
    match value.get(key) {
        Some(v) if py_truthy(v) => v,
        _ => &NULL_VALUE,
    }
}

fn totals(llm: &Value) -> (i64, i64) {
    let mut active = 0;
    let mut queued = 0;
    for key in CLASSES {
        let b = block(llm, key);
        active += match b.get("active") {
            Some(v) if py_truthy(v) => json_i64(v),
            _ => 0,
        };
        queued += match b.get("queued") {
            Some(v) if py_truthy(v) => json_i64(v),
            _ => 0,
        };
    }
    (active, queued)
}

fn active_count(llm: &Value) -> i64 {
    totals(llm).0
}

fn drive(base: &str, token: &str, path: &str, message: &str, timeout: f64) -> Value {
    let started = Instant::now();
    let body = json!({"message": message});
    let (status, text) = match request(&format!("{}{}", base, path), token, Some(&body), timeout) {
        Ok((status, text)) => (status as i64, text),
        Err(error) => {
            let label = if error == "TimeoutError" {
                "TimeoutError"
            } else {
                "URLError"
            };
            (0, label.to_string())
        }
    };
    let ms = (started.elapsed().as_secs_f64() * 1000.0).round() as i64;
    let detail = if status != 200 {
        text.chars().take(200).collect::<String>()
    } else {
        String::new()
    };
    json!({"status": status, "ms": ms, "detail": detail})
}

fn round1(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

fn run(args: &LlmArgs) -> Result<Value, String> {
    let base = args.base.trim_end_matches('/').to_string();
    let started = Instant::now();
    let before = sample(&base, &args.token, &args.metrics_path, args.timeout)?;
    let mut cycles: Vec<Value> = Vec::new();
    let mut samples: Vec<Value> = vec![before];
    if args.cycles > 0 {
        for index in 1..=args.cycles {
            let cycle = drive(
                &base,
                &args.token,
                &args.drive_path,
                &format!("soak {}: reply with one short sentence.", index),
                args.timeout,
            );
            let status = cycle.get("status").map(json_i64).unwrap_or(0);
            let ms = cycle.get("ms").map(json_i64).unwrap_or(0);
            eprintln!(
                "[llm-soak] turn {}/{} -> {} in {} ms",
                index, args.cycles, status, ms
            );
            cycles.push(cycle);
            let next = sample(&base, &args.token, &args.metrics_path, args.timeout)?;
            samples.push(next);
        }
    } else if args.duration > 0.0 {
        let deadline = Instant::now() + Duration::from_secs_f64(args.duration);
        while Instant::now() < deadline {
            let wait = if args.interval > 0.2 { args.interval } else { 0.2 };
            thread::sleep(Duration::from_secs_f64(wait));
            let next = sample(&base, &args.token, &args.metrics_path, args.timeout)?;
            samples.push(next);
            eprintln!("[llm-soak] observed sample {}", samples.len() - 1);
        }
    }
    if args.settle > 0.0 {
        let settled = Instant::now() + Duration::from_secs_f64(args.settle);
        while Instant::now() < settled {
            let current = match samples.last() {
                Some(sample) => sample.get("llm").cloned().unwrap_or(Value::Null),
                None => Value::Null,
            };
            let (active, queued) = totals(&current);
            if active == 0 && queued == 0 {
                break;
            }
            thread::sleep(Duration::from_secs(1));
            let next = sample(&base, &args.token, &args.metrics_path, args.timeout)?;
            samples.push(next);
        }
    }
    let final_sample = sample(&base, &args.token, &args.metrics_path, args.timeout)?;
    samples.push(final_sample);
    Ok(json!({
        "issue": 3279,
        "profile": args.profile.clone(),
        "measurement_mode": "measured",
        "base": base,
        "drive_path": if args.cycles > 0 { Value::String(args.drive_path.clone()) } else { Value::Null },
        "cycles": Value::Array(cycles),
        "duration_s": round1(started.elapsed().as_secs_f64()),
        "samples": Value::Array(samples),
    }))
}

fn criterion(name: &str, status: &str, observed: String, limit: &str) -> Value {
    json!({"name": name, "status": status, "observed": observed, "limit": limit})
}

fn samples_of(series: &Value) -> Vec<&Value> {
    series
        .get("samples")
        .and_then(Value::as_array)
        .map(|a| a.iter().collect())
        .unwrap_or_default()
}

fn evaluate(series: &Value, args: &LlmArgs) -> Value {
    let samples = samples_of(series);
    if samples.len() < 2 {
        return json!({"ok": false, "unusable": "need a baseline and a final sample", "criteria": []});
    }
    let first = samples[0].get("llm").cloned().unwrap_or(Value::Null);
    let last = samples[samples.len() - 1]
        .get("llm")
        .cloned()
        .unwrap_or(Value::Null);
    let cycles = series
        .get("cycles")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut criteria: Vec<Value> = Vec::new();
    if !cycles.is_empty() {
        let bad: Vec<&Value> = cycles
            .iter()
            .filter(|c| c.get("status").map(json_i64).unwrap_or(0) != 200)
            .collect();
        let status = if bad.is_empty() { "PASS" } else { "FAIL" };
        let mut observed = format!(
            "{}/{} turns answered 2xx",
            cycles.len() - bad.len(),
            cycles.len()
        );
        if let Some(first_bad) = bad.first() {
            let code = first_bad.get("status").map(|v| py_str_value(v)).unwrap_or_default();
            let detail = first_bad
                .get("detail")
                .and_then(Value::as_str)
                .unwrap_or("");
            observed.push_str(&format!(", first {}: {}", code, detail));
        }
        criteria.push(criterion(
            "turns_answered",
            status,
            observed,
            "every driven turn answers 2xx",
        ));
    } else {
        criteria.push(criterion(
            "turns_answered",
            "SKIP",
            "observer mode (--cycles 0)".to_string(),
            "needs driven turns",
        ));
    }
    let admitted = field_i64(&last, "admitted_total", 0)
        - field_i64(&first, "admitted_total", 0);
    let released = field_i64(&last, "released_total", 0)
        - field_i64(&first, "released_total", 0);
    let has_released = last.as_object().map(|o| o.contains_key("released_total")).unwrap_or(false);
    if !has_released {
        criteria.push(criterion(
            "permits_returned",
            "SKIP",
            "llm_admission.released_total is absent".to_string(),
            "server does not expose the permit ledger",
        ));
        criteria.push(criterion(
            "permit_ledger",
            "SKIP",
            "llm_admission.released_total is absent".to_string(),
            "server does not expose the permit ledger",
        ));
    } else {
        criteria.push(criterion(
            "permits_returned",
            if admitted == released { "PASS" } else { "FAIL" },
            format!("admitted +{}, released +{}", admitted, released),
            "released_total grows by exactly as much as admitted_total",
        ));
        let idle: Vec<&Value> = samples
            .iter()
            .filter_map(|s| s.get("llm"))
            .filter(|llm| active_count(llm) == 0)
            .collect();
        let drift: Vec<i64> = idle
            .iter()
            .map(|llm| {
                field_i64(llm, "admitted_total", 0) - field_i64(llm, "released_total", 0)
            })
            .collect();
        let worst = if drift.is_empty() {
            0
        } else {
            let mut value = drift[0];
            for item in drift.iter().skip(1) {
                if item.abs() > value.abs() {
                    value = *item;
                }
            }
            value
        };
        criteria.push(criterion(
            "permit_ledger",
            if worst.abs() <= 0 { "PASS" } else { "FAIL" },
            format!(
                "worst admitted-released = {} over {} samples with no generation running",
                worst,
                idle.len()
            ),
            "admitted_total - released_total == interactive.active + agent.active",
        ));
    }
    let (active, queued) = totals(&last);
    criteria.push(criterion(
        "drained",
        if active == 0 && queued == 0 { "PASS" } else { "FAIL" },
        format!(
            "active {}, queued {} in the sample after the --settle window",
            active, queued
        ),
        "no generation holds or waits for a slot when the run ends",
    ));
    let refused = field_i64(&last, "refused_total", 0)
        - field_i64(&first, "refused_total", 0);
    let expected = args.allow_refusals;
    let queue_full = field_i64(&last, "refused_queue_full", 0)
        - field_i64(&first, "refused_queue_full", 0);
    let wait_timeout = field_i64(&last, "refused_wait_timeout", 0)
        - field_i64(&first, "refused_wait_timeout", 0);
    criteria.push(criterion(
        "no_refusals",
        if expected || refused == 0 { "PASS" } else { "FAIL" },
        format!(
            "refused_total +{} (queue_full +{}, wait_timeout +{})",
            refused, queue_full, wait_timeout
        ),
        if expected {
            "refusals expected on an overload run"
        } else {
            "refused_total does not increase while the engine has capacity"
        },
    ));
    let slots = field_i64(&last, "slots", 0);
    let over: Vec<Value> = samples
        .iter()
        .filter(|s| {
            let (total, _) = totals(s.get("llm").unwrap_or(&NULL_VALUE));
            total > slots && slots > 0
        })
        .map(|s| s.get("t_s").cloned().unwrap_or(Value::Null))
        .collect();
    let mut deep: Vec<Value> = Vec::new();
    for sample in &samples {
        let llm = sample.get("llm").unwrap_or(&NULL_VALUE);
        for name in CLASSES {
            let b = block(llm, name);
            let limit = match b.get("queue_limit") {
                Some(v) if py_truthy(v) => json_i64(v),
                _ => 0,
            };
            let q = match b.get("queued") {
                Some(v) if py_truthy(v) => json_i64(v),
                _ => 0,
            };
            if limit > 0 && q > limit {
                deep.push(sample.get("t_s").cloned().unwrap_or(Value::Null));
            }
        }
    }
    criteria.push(criterion(
        "capacity",
        if slots == 0 {
            "SKIP"
        } else if !over.is_empty() || !deep.is_empty() {
            "FAIL"
        } else {
            "PASS"
        },
        format!(
            "slots {}, {} samples above the slot count, {} samples above a class queue limit",
            slots,
            over.len(),
            deep.len()
        ),
        "active <= slots and queued <= queue_limit for every sample",
    ));
    let metrics_value = last.get("metrics").cloned().unwrap_or(Value::Null);
    if !py_truthy(&metrics_value) {
        criteria.push(criterion(
            "metrics_agree",
            "SKIP",
            "no /metrics or /api/metrics series".to_string(),
            "the Prometheus surface is scraped",
        ));
    } else {
        let metrics_obj = metrics_value.as_object();
        let mut expected_series: Vec<(String, Vec<(String, String)>, f64)> = Vec::new();
        expected_series.push((
            "gb_llm_slots_total".to_string(),
            Vec::new(),
            slots as f64,
        ));
        for name in CLASSES {
            let b = block(&last, name);
            let active_value = match b.get("active") {
                Some(v) if py_truthy(v) => json_f64(v),
                _ => 0.0,
            };
            let queued_value = match b.get("queued") {
                Some(v) if py_truthy(v) => json_f64(v),
                _ => 0.0,
            };
            let labels = vec![("class".to_string(), name.to_string())];
            expected_series.push((
                "gb_llm_slots_active".to_string(),
                labels.clone(),
                active_value,
            ));
            expected_series.push(("gb_llm_queue_depth".to_string(), labels, queued_value));
        }
        let mut mismatched: Vec<String> = Vec::new();
        let mut missing: Vec<String> = Vec::new();
        for (name, labels, value) in &expected_series {
            let key = metric_key(name, labels);
            match metrics_obj.and_then(|o| o.get(&key)) {
                Some(actual_value) => {
                    let actual = json_f64(actual_value);
                    if actual != *value {
                        mismatched.push(format!(
                            "{}{}: /metrics {} vs /ready {}",
                            name,
                            py_dict_repr_pairs(labels),
                            py_float_repr(actual),
                            py_float_repr(*value)
                        ));
                    }
                }
                None => missing.push(name.clone()),
            }
        }
        let matched = expected_series
            .len()
            .saturating_sub(mismatched.len())
            .saturating_sub(missing.len());
        let mut observed = format!(
            "{}/{} series match",
            matched,
            expected_series.len()
        );
        if !missing.is_empty() {
            let unique: BTreeSet<String> = missing.iter().cloned().collect();
            let list: Vec<String> = unique.into_iter().collect();
            observed.push_str(&format!(", missing {}", py_list_repr(&list)));
        }
        let status = if !mismatched.is_empty() {
            "FAIL"
        } else if !missing.is_empty() {
            "SKIP"
        } else {
            "PASS"
        };
        criteria.push(criterion(
            "metrics_agree",
            status,
            observed,
            "/metrics and /ready report the same in-use and queued counts",
        ));
    }
    if cycles.is_empty() {
        let limit = format!(
            "at least {} generations went through the gate",
            args.min_admitted
        );
        if admitted < args.min_admitted {
            criteria.push(criterion(
                "observed_traffic",
                if args.min_admitted != 0 { "FAIL" } else { "SKIP" },
                format!("admitted_total +{} in the window", admitted),
                &limit,
            ));
        } else {
            criteria.push(criterion(
                "observed_traffic",
                "PASS",
                format!("admitted_total +{}", admitted),
                &limit,
            ));
        }
    }
    let ok = criteria.iter().all(|entry| {
        entry.get("status").and_then(Value::as_str) != Some("FAIL")
    });
    let skipped: Vec<String> = criteria
        .iter()
        .filter(|entry| entry.get("status").and_then(Value::as_str) == Some("SKIP"))
        .filter_map(|entry| entry.get("name").and_then(Value::as_str).map(|s| s.to_string()))
        .collect();
    let claim_ready = ok && skipped.is_empty();
    json!({
        "ok": ok,
        "issue": 3279,
        "profile": series.get("profile").cloned().unwrap_or(Value::Null),
        "measurement_mode": "measured",
        "claim_ready": claim_ready,
        "skipped": skipped,
        "unusable": Value::Null,
        "criteria": criteria,
    })
}

fn render(report: &Value) -> String {
    if let Some(unusable) = report.get("unusable") {
        if py_truthy(unusable) {
            return format!("llm admission soak: UNUSABLE {}", py_str_value(unusable));
        }
    }
    let profile = match report.get("profile") {
        Some(v) if py_truthy(v) => py_str_value(v),
        _ => "unknown".to_string(),
    };
    let criteria_len = report
        .get("criteria")
        .and_then(Value::as_array)
        .map(|a| a.len())
        .unwrap_or(0);
    let mut lines = vec![format!(
        "llm admission soak: profile={} criteria={}",
        profile, criteria_len
    )];
    if let Some(criteria) = report.get("criteria").and_then(Value::as_array) {
        for entry in criteria {
            let status = entry.get("status").and_then(Value::as_str).unwrap_or("");
            let name = entry.get("name").and_then(Value::as_str).unwrap_or("");
            let observed = entry.get("observed").and_then(Value::as_str).unwrap_or("");
            let limit = entry.get("limit").and_then(Value::as_str).unwrap_or("");
            lines.push(format!(
                "  {:<4} {:<16} {} · {}",
                status, name, observed, limit
            ));
        }
    }
    let ok = report.get("ok").map(py_truthy).unwrap_or(false);
    lines.push(format!("RESULT: {}", if ok { "ok" } else { "FAILED" }));
    let claim = report.get("claim_ready").map(py_truthy).unwrap_or(false);
    lines.push(format!(
        "CLAIM: {}",
        if claim {
            "measured permit accounting verified"
        } else {
            "UNVERIFIED (skipped runtime criteria)"
        }
    ));
    lines.join("\n")
}

fn parse_args(raw_args: Vec<String>) -> Result<LlmArgs, String> {
    let args = normalize_long_equals(raw_args);
    let mut parsed = LlmArgs {
        base: "http://localhost:8080".to_string(),
        token: String::new(),
        drive_path: DEFAULT_DRIVE_PATH.to_string(),
        cycles: 20,
        min_admitted: 1,
        duration: 60.0,
        interval: 2.0,
        settle: 30.0,
        timeout: 180.0,
        metrics_path: "/metrics".to_string(),
        profile: "unknown".to_string(),
        allow_refusals: false,
        out: None,
        json: false,
    };
    let mut token_option: Option<String> = None;
    let mut i = 0usize;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--allow-refusals" => parsed.allow_refusals = true,
            "--json" => parsed.json = true,
            "--base" => parsed.base = take_value(&args, &mut i, arg)?,
            "--token" => token_option = Some(take_value(&args, &mut i, arg)?),
            "--drive-path" => parsed.drive_path = take_value(&args, &mut i, arg)?,
            "--cycles" => {
                let value = take_value(&args, &mut i, arg)?;
                parsed.cycles = value.parse::<i64>().map_err(|_| format!("argument --cycles: invalid int value: '{}'", value))?;
            }
            "--min-admitted" => {
                let value = take_value(&args, &mut i, arg)?;
                parsed.min_admitted = value.parse::<i64>().map_err(|_| format!("argument --min-admitted: invalid int value: '{}'", value))?;
            }
            "--duration" => {
                let value = take_value(&args, &mut i, arg)?;
                parsed.duration = value.parse::<f64>().map_err(|_| format!("argument --duration: invalid float value: '{}'", value))?;
            }
            "--interval" => {
                let value = take_value(&args, &mut i, arg)?;
                parsed.interval = value.parse::<f64>().map_err(|_| format!("argument --interval: invalid float value: '{}'", value))?;
            }
            "--settle" => {
                let value = take_value(&args, &mut i, arg)?;
                parsed.settle = value.parse::<f64>().map_err(|_| format!("argument --settle: invalid float value: '{}'", value))?;
            }
            "--timeout" => {
                let value = take_value(&args, &mut i, arg)?;
                parsed.timeout = value.parse::<f64>().map_err(|_| format!("argument --timeout: invalid float value: '{}'", value))?;
            }
            "--metrics-path" => parsed.metrics_path = take_value(&args, &mut i, arg)?,
            "--profile" => parsed.profile = take_value(&args, &mut i, arg)?,
            "--out" => parsed.out = Some(take_value(&args, &mut i, arg)?),
            _ => return Err(format!("unrecognized arguments: {}", arg)),
        }
        i += 1;
    }
    parsed.token = match token_option {
        Some(value) if !value.is_empty() => value,
        _ => env::var("GB_TOKEN").unwrap_or_default(),
    };
    Ok(parsed)
}

pub fn soak_llm_admission_main(raw_args: Vec<String>) -> i32 {
    let args = match parse_args(raw_args) {
        Ok(args) => args,
        Err(msg) => {
            eprintln!("soak_gate.py --llm-soak: error: {}", msg);
            return 2;
        }
    };
    if args.token.is_empty() {
        eprintln!("llm soak: --token or GB_TOKEN is required");
        return 2;
    }
    let series = match run(&args) {
        Ok(series) => series,
        Err(error) => {
            eprintln!("llm soak: cannot read the gate: {}", error);
            return 2;
        }
    };
    if let Some(out) = &args.out {
        let path = Path::new(out);
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(path, serde_json::to_string_pretty(&series).unwrap_or_default());
        let count = series
            .get("samples")
            .and_then(Value::as_array)
            .map(|a| a.len())
            .unwrap_or(0);
        eprintln!("llm soak: wrote {} samples to {}", count, out);
    }
    let report = evaluate(&series, &args);
    let unusable = report.get("unusable").map(py_truthy).unwrap_or(false);
    if unusable {
        println!("{}", render(&report));
        return 2;
    }
    if args.json {
        println!("{}", serde_json::to_string_pretty(&report).unwrap_or_default());
    } else {
        println!("{}", render(&report));
    }
    if report.get("ok").map(py_truthy).unwrap_or(false) {
        0
    } else {
        1
    }
}
