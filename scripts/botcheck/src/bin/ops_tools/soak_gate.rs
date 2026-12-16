use super::soak_llm::soak_llm_admission_main;
use super::util::{
    curl_request, json_f64, json_i64, normalize_long_equals, py_str_value, py_truthy,
    take_value,
};
use serde_json::{json, Map, Value};
use std::env;
use std::fs;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

const DEFAULT_MIN_SAMPLES: usize = 12;
const SMOKE_MIN_SAMPLES: usize = 3;
const WORKLOAD_FIELDS: [&str; 5] = [
    "registered_accounts",
    "established_sessions",
    "active_editors",
    "edits_per_second",
    "hottest_document_bytes",
];

struct SoakArgs {
    sample: Option<String>,
    collect: bool,
    base: String,
    token: String,
    pid: Option<i64>,
    duration: f64,
    interval: f64,
    profile: String,
    workload_profile: Option<String>,
    registered_accounts: i64,
    established_sessions: i64,
    active_editors: i64,
    edits_per_second: f64,
    hottest_document_bytes: i64,
    min_samples: i64,
    json: bool,
    self_test: bool,
}

fn round1(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

fn fetch_json(url: &str, token: &str, timeout: f64) -> Result<Value, String> {
    let auth = format!("Bearer {}", token);
    let headers = [("Authorization", auth.as_str())];
    let response = curl_request(url, &headers, None, timeout).map_err(|error| {
        if error == "TimeoutError" {
            "TimeoutError".to_string()
        } else {
            "URLError".to_string()
        }
    })?;
    if response.status < 200 || response.status >= 300 {
        return Err("HTTPError".to_string());
    }
    let text = String::from_utf8_lossy(&response.body);
    serde_json::from_str(&text).map_err(|_| "ValueError".to_string())
}

fn proc_metrics(pid: i64) -> (Option<i64>, Option<i64>) {
    let status = match fs::read_to_string(format!("/proc/{}/status", pid)) {
        Ok(text) => text,
        Err(_) => return (None, None),
    };
    let mut rss: Option<i64> = None;
    for line in status.lines() {
        if line.starts_with("VmRSS:") {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 2 && parts[1].chars().all(|c| c.is_ascii_digit()) {
                rss = parts[1].parse::<i64>().ok();
            }
        }
    }
    let fds = fs::read_dir(format!("/proc/{}/fd", pid))
        .map(|entries| entries.count() as i64)
        .ok();
    (rss, fds)
}

fn collect(args: &SoakArgs) -> Result<Value, String> {
    let base = args.base.trim_end_matches('/').to_string();
    let mut samples: Vec<Value> = Vec::new();
    let started = Instant::now();
    let mut failures: i64 = 0;
    loop {
        let elapsed = started.elapsed().as_secs_f64();
        let t_s = round1(elapsed);
        let mut sample = Map::new();
        sample.insert("t_s".to_string(), json!(t_s));
        let fetched = (|| -> Result<(Value, Value), String> {
            let ready = fetch_json(&format!("{}/ready", base), &args.token, 10.0)?;
            let budget = fetch_json(
                &format!("{}/api/database/pool-budget", base),
                &args.token,
                10.0,
            )?;
            Ok((ready, budget))
        })();
        match fetched {
            Ok((ready, budget)) => {
                sample.insert("ready".to_string(), ready);
                sample.insert("budget".to_string(), budget);
                if let Some(pid) = args.pid {
                    let (rss, fds) = proc_metrics(pid);
                    sample.insert(
                        "rss_kb".to_string(),
                        rss.map(Value::from).unwrap_or(Value::Null),
                    );
                    sample.insert(
                        "fds".to_string(),
                        fds.map(Value::from).unwrap_or(Value::Null),
                    );
                }
                let value = Value::Object(sample);
                samples.push(value);
                eprintln!("[soak] {:.0}s sample {}", t_s, samples.len());
            }
            Err(kind) => {
                failures += 1;
                sample.insert("error".to_string(), Value::String(kind));
            }
        }
        if args.duration <= 0.0 || elapsed >= args.duration {
            break;
        }
        let wait = if args.interval > 0.2 { args.interval } else { 0.2 };
        thread::sleep(Duration::from_secs_f64(wait));
    }
    if samples.is_empty() {
        return Err("soak: no successful poll; check --base, --token and the server".to_string());
    }
    if failures > samples.len() as i64 {
        return Err(format!(
            "soak: {} failed polls against {} good ones",
            failures,
            samples.len()
        ));
    }
    Ok(json!({
        "issue": 3283,
        "profile": args.profile.clone(),
        "measurement_mode": "measured",
        "interval_s": args.interval,
        "duration_s": args.duration,
        "pid": args.pid.map(Value::from).unwrap_or(Value::Null),
        "failures": failures,
        "samples": Value::Array(samples),
    }))
}

fn workload_criterion(series: &Value) -> Value {
    let workload = match series.get("workload") {
        Some(v) if py_truthy(v) => v.clone(),
        _ => json!({}),
    };
    let workload_obj = workload.as_object();
    let profile_value = match series.get("workload_profile") {
        Some(v) if py_truthy(v) => Some(v.clone()),
        _ => match workload.get("profile") {
            Some(v) if py_truthy(v) => Some(v.clone()),
            _ => None,
        },
    };
    let profile = profile_value.map(|v| py_str_value(&v)).unwrap_or_default();
    let required: Vec<(&str, i64)> = match profile.as_str() {
        "A" => vec![("registered_accounts", 10_000)],
        "B" => vec![("established_sessions", 10_000)],
        "C" => vec![
            ("established_sessions", 10_000),
            ("active_editors", 2_000),
        ],
        "D" => vec![("active_editors", 10_000)],
        _ => {
            return json!({
                "name": "workload_contract",
                "status": "FAIL",
                "observed": "profile is missing or unknown",
                "limit": "profile A/B/C/D plus population and edit-rate fields",
            })
        }
    };
    let missing: Vec<&str> = WORKLOAD_FIELDS
        .iter()
        .filter(|name| {
            !workload_obj
                .map(|o| o.contains_key(**name))
                .unwrap_or(false)
        })
        .copied()
        .collect();
    if !missing.is_empty() {
        return json!({
            "name": "workload_contract",
            "status": "FAIL",
            "observed": format!("missing {}", missing.join(", ")),
            "limit": "registered accounts, sessions, active editors, edits/sec and hottest document",
        });
    }
    let mut invalid: Vec<&str> = Vec::new();
    for name in WORKLOAD_FIELDS {
        let value = workload_obj.and_then(|o| o.get(name));
        let bad = match value {
            Some(Value::Bool(_)) | None => true,
            Some(Value::Number(n)) => {
                let f = n.as_f64().unwrap_or(f64::NAN);
                !f.is_finite() || f < 0.0
            }
            Some(_) => true,
        };
        if bad {
            invalid.push(name);
        }
    }
    if !invalid.is_empty() {
        return json!({
            "name": "workload_contract",
            "status": "FAIL",
            "observed": format!("invalid {}", invalid.join(", ")),
            "limit": "all workload measurements are finite non-negative numbers",
        });
    }
    let mut undersized: Vec<String> = Vec::new();
    for (name, minimum) in &required {
        let value = workload_obj.and_then(|o| o.get(*name));
        let number = value.map(json_f64).unwrap_or(0.0);
        if number < *minimum as f64 {
            undersized.push(format!(
                "{}={} < {}",
                name,
                value.map(py_str_value).unwrap_or_else(|| "None".to_string()),
                minimum
            ));
        }
    }
    if !undersized.is_empty() {
        return json!({
            "name": "workload_contract",
            "status": "FAIL",
            "observed": undersized.join("; "),
            "limit": format!("profile {} reaches its declared population", profile),
        });
    }
    let established = workload_obj
        .and_then(|o| o.get("established_sessions"))
        .map(py_str_value)
        .unwrap_or_else(|| "None".to_string());
    let editors = workload_obj
        .and_then(|o| o.get("active_editors"))
        .map(py_str_value)
        .unwrap_or_else(|| "None".to_string());
    let edits = workload_obj
        .and_then(|o| o.get("edits_per_second"))
        .map(py_str_value)
        .unwrap_or_else(|| "None".to_string());
    json!({
        "name": "workload_contract",
        "status": "PASS",
        "observed": format!(
            "profile {}: {} sessions, {} active editors, {} edits/sec",
            profile, established, editors, edits
        ),
        "limit": "population dimensions are recorded separately from registered accounts",
    })
}

fn num_or_zero(value: Option<&Value>) -> f64 {
    match value {
        Some(v) if py_truthy(v) => json_f64(v),
        _ => 0.0,
    }
}

fn int_or_zero(value: Option<&Value>) -> i64 {
    match value {
        Some(v) if py_truthy(v) => json_i64(v),
        _ => 0,
    }
}

fn get_truthy<'a>(value: &'a Value, key: &str, null: &'a Value) -> &'a Value {
    match value.get(key) {
        Some(v) if py_truthy(v) => v,
        _ => null,
    }
}

fn median(values: &[f64]) -> f64 {
    let mut sorted = values.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let len = sorted.len();
    if len == 0 {
        return 0.0;
    }
    if len % 2 == 1 {
        sorted.get(len / 2).copied().unwrap_or(0.0)
    } else {
        let a = sorted.get(len / 2 - 1).copied().unwrap_or(0.0);
        let b = sorted.get(len / 2).copied().unwrap_or(0.0);
        (a + b) / 2.0
    }
}

fn window(values: &[f64], first: bool) -> Vec<f64> {
    let size = (values.len() / 10).max(1);
    if first {
        values.iter().take(size).copied().collect()
    } else {
        let start = values.len().saturating_sub(size);
        values.iter().skip(start).copied().collect()
    }
}

fn slope(points: &[(f64, f64)]) -> f64 {
    if points.len() < 2 {
        return 0.0;
    }
    let len = points.len() as f64;
    let mean_x = points.iter().map(|(x, _)| *x).sum::<f64>() / len;
    let mean_y = points.iter().map(|(_, y)| *y).sum::<f64>() / len;
    let denominator: f64 = points.iter().map(|(x, _)| (x - mean_x) * (x - mean_x)).sum();
    if denominator == 0.0 {
        return 0.0;
    }
    points
        .iter()
        .map(|(x, y)| (x - mean_x) * (y - mean_y))
        .sum::<f64>()
        / denominator
}

fn first_failure(samples: &[&Value], null: &Value) -> Value {
    let first = match samples.first() {
        Some(s) => *s,
        None => return Value::Null,
    };
    let base = get_truthy(first, "budget", null);
    let base_llm = get_truthy(get_truthy(first, "ready", null), "llm_admission", null);
    for sample in samples.iter().skip(1) {
        let ready = get_truthy(sample, "ready", null);
        let budget = get_truthy(sample, "budget", null);
        let status_ok = ready.get("status").and_then(Value::as_str) == Some("ok");
        let capacity = budget.get("tenant_capacity").filter(|v| !v.is_null());
        let pool_max = budget.get("max_tenant_pools").filter(|v| !v.is_null());
        let llm = get_truthy(ready, "llm_admission", null);
        let checks: Vec<(bool, &str)> = vec![
            (!status_ok, "ready_status"),
            (
                capacity.is_some()
                    && num_or_zero(budget.get("peak_tenant_connections"))
                        > capacity.map(json_f64).unwrap_or(0.0),
                "db_capacity",
            ),
            (
                pool_max.is_some()
                    && num_or_zero(budget.get("tenant_pools"))
                        > pool_max.map(json_f64).unwrap_or(0.0),
                "db_capacity",
            ),
            (
                num_or_zero(budget.get("refusals")) > num_or_zero(base.get("refusals")),
                "db_refusals",
            ),
            (
                num_or_zero(budget.get("checkout_failures"))
                    > num_or_zero(base.get("checkout_failures")),
                "db_refusals",
            ),
            (
                num_or_zero(llm.get("refused_total"))
                    > num_or_zero(base_llm.get("refused_total")),
                "llm_refusals",
            ),
        ];
        for (crossed, name) in checks {
            if crossed {
                return json!({
                    "name": name,
                    "t_s": sample.get("t_s").cloned().unwrap_or(Value::Null),
                });
            }
        }
    }
    Value::Null
}

fn evaluate(series: &Value, min_samples: usize) -> Value {
    let samples: Vec<&Value> = series
        .get("samples")
        .and_then(Value::as_array)
        .map(|a| a.iter().collect())
        .unwrap_or_default();
    let measurement_mode = series
        .get("measurement_mode")
        .cloned()
        .unwrap_or_else(|| Value::String("simulated".to_string()));
    let valid_mode = matches!(measurement_mode.as_str(), Some("measured") | Some("simulated"));
    if !valid_mode {
        let unusable = format!(
            "invalid measurement_mode {}; expected measured or simulated",
            super::util::py_repr_value(&measurement_mode)
        );
        return json!({
            "ok": false,
            "claim_ready": false,
            "measurement_mode": measurement_mode,
            "unverified": true,
            "skipped": [],
            "unusable": unusable,
            "profile": series.get("profile").cloned().unwrap_or(Value::Null),
            "criteria": [],
        });
    }
    if samples.is_empty() || samples.len() < min_samples {
        return json!({
            "ok": false,
            "unusable": format!("{} samples, need {}", samples.len(), min_samples),
            "criteria": [],
        });
    }
    let mut criteria: Vec<Value> = Vec::new();
    criteria.push(workload_criterion(series));
    let null = Value::Null;
    let last = samples[samples.len() - 1];
    let ready = get_truthy(last, "ready", &null);
    let budget = get_truthy(last, "budget", &null);

    let mut bad_status: Vec<Value> = Vec::new();
    for sample in samples.iter().skip(1) {
        let ready_s = get_truthy(sample, "ready", &null);
        let status = ready_s.get("status");
        if status.and_then(Value::as_str) != Some("ok") {
            bad_status.push(sample.get("t_s").cloned().unwrap_or(Value::Null));
        }
    }
    let status_observed = if !bad_status.is_empty() {
        format!(
            "{} samples not ok (first at {}s)",
            bad_status.len(),
            bad_status
                .first()
                .map(py_str_value)
                .unwrap_or_else(|| "None".to_string())
        )
    } else {
        format!("all {} samples ok", samples.len() - 1)
    };
    criteria.push(json!({
        "name": "ready_status",
        "status": if bad_status.is_empty() { "PASS" } else { "FAIL" },
        "observed": status_observed,
        "limit": "every sample after the first reports status ok",
    }));

    let poll_failures = int_or_zero(series.get("failures"));
    criteria.push(json!({
        "name": "poll_errors",
        "status": if poll_failures == 0 { "PASS" } else { "FAIL" },
        "observed": format!("{} failed live polls", poll_failures),
        "limit": "no /ready or /api/database/pool-budget poll fails",
    }));

    let first_budget = get_truthy(samples[0], "budget", &null);
    let refusals = int_or_zero(budget.get("refusals")) - int_or_zero(first_budget.get("refusals"));
    let failures = int_or_zero(budget.get("checkout_failures"))
        - int_or_zero(first_budget.get("checkout_failures"));
    criteria.push(json!({
        "name": "db_refusals",
        "status": if refusals <= 0 && failures <= 0 { "PASS" } else { "FAIL" },
        "observed": format!("refusals +{}, checkout_failures +{}", refusals, failures),
        "limit": "no connection-budget refusal and no checkout failure",
    }));

    let capacity = budget.get("tenant_capacity").filter(|v| !v.is_null());
    let mut overflow: Vec<Value> = Vec::new();
    let mut pool_overflow: Vec<Value> = Vec::new();
    for sample in &samples {
        let sb = get_truthy(sample, "budget", &null);
        if let Some(cap) = capacity {
            if num_or_zero(sb.get("peak_tenant_connections")) > json_f64(cap) {
                overflow.push(sample.get("t_s").cloned().unwrap_or(Value::Null));
            }
        }
        if let Some(pool_max) = sb.get("max_tenant_pools").filter(|v| !v.is_null()) {
            if num_or_zero(sb.get("tenant_pools")) > json_f64(pool_max) {
                pool_overflow.push(sample.get("t_s").cloned().unwrap_or(Value::Null));
            }
        }
    }
    let capacity_status = if capacity.is_none() {
        "SKIP"
    } else if overflow.is_empty() && pool_overflow.is_empty() {
        "PASS"
    } else {
        "FAIL"
    };
    let capacity_observed = format!(
        "peak {} of {} connections, {} of {} pools",
        budget
            .get("peak_tenant_connections")
            .map(py_str_value)
            .unwrap_or_else(|| "None".to_string()),
        capacity.map(py_str_value).unwrap_or_else(|| "None".to_string()),
        budget
            .get("tenant_pools")
            .map(py_str_value)
            .unwrap_or_else(|| "None".to_string()),
        budget
            .get("max_tenant_pools")
            .map(py_str_value)
            .unwrap_or_else(|| "None".to_string()),
    );
    criteria.push(json!({
        "name": "db_capacity",
        "status": capacity_status,
        "observed": capacity_observed,
        "limit": "peak_tenant_connections <= tenant_capacity and tenant_pools <= max_tenant_pools",
    }));

    let llm_last = ready
        .get("llm_admission")
        .and_then(|v| v.get("refused_total"))
        .filter(|v| !v.is_null());
    let llm_first = samples[0]
        .get("ready")
        .and_then(|v| v.get("llm_admission"))
        .and_then(|v| v.get("refused_total"))
        .filter(|v| !v.is_null());
    let (llm_status, llm_observed) = match (llm_last, llm_first) {
        (Some(a), Some(b)) => {
            let delta = json_i64(a) - json_i64(b);
            (
                if delta <= 0 { "PASS" } else { "FAIL" },
                format!("refused_total +{}", delta),
            )
        }
        _ => ("SKIP", "no llm_admission block".to_string()),
    };
    criteria.push(json!({
        "name": "llm_refusals",
        "status": llm_status,
        "observed": llm_observed,
        "limit": "llm_admission.refused_total does not increase",
    }));

    let llm = get_truthy(ready, "llm_admission", &null);
    let llm_active = int_or_zero(llm.get("interactive").and_then(|b| b.get("active")))
        + int_or_zero(llm.get("agent").and_then(|b| b.get("active")));
    let llm_queued = int_or_zero(llm.get("interactive").and_then(|b| b.get("queued")))
        + int_or_zero(llm.get("agent").and_then(|b| b.get("queued")));
    criteria.push(json!({
        "name": "llm_drained",
        "status": if !py_truthy(llm) {
            "SKIP"
        } else if llm_active == 0 && llm_queued == 0 {
            "PASS"
        } else {
            "FAIL"
        },
        "observed": format!(
            "active {}, queued {} in the last sample",
            llm_active, llm_queued
        ),
        "limit": "no local generation is running or waiting when the run ends",
    }));

    let admission = get_truthy(ready, "admission", &null);
    let busy: i64 = admission
        .get("active")
        .and_then(Value::as_array)
        .map(|a| a.iter().map(json_i64).sum())
        .unwrap_or(0);
    let waiting: i64 = admission
        .get("queued")
        .and_then(Value::as_array)
        .map(|a| a.iter().map(json_i64).sum())
        .unwrap_or(0);
    criteria.push(json!({
        "name": "memory_drained",
        "status": if !py_truthy(admission) {
            "SKIP"
        } else if busy == 0 && waiting == 0 {
            "PASS"
        } else {
            "FAIL"
        },
        "observed": format!(
            "active {}, queued {} import/upload classes",
            busy, waiting
        ),
        "limit": "no import/upload holds a slot when the run ends",
    }));

    let rss: Vec<(f64, f64)> = samples
        .iter()
        .filter_map(|sample| {
            let rss_value = sample.get("rss_kb")?;
            if !py_truthy(rss_value) {
                return None;
            }
            let t_s = sample.get("t_s").map(json_f64).unwrap_or(0.0);
            Some((t_s, json_f64(rss_value)))
        })
        .collect();
    if rss.len() >= 2 {
        let values: Vec<f64> = rss.iter().map(|(_, v)| *v).collect();
        let first = median(&window(&values, true));
        let final_value = median(&window(&values, false));
        let growth = if first != 0.0 {
            (final_value - first) / first * 100.0
        } else {
            0.0
        };
        criteria.push(json!({
            "name": "rss_growth",
            "status": if growth <= 5.0 { "PASS" } else { "FAIL" },
            "observed": format!(
                "first-window {:.0} MiB, last-window {:.0} MiB ({:+.1} %)",
                first / 1024.0,
                final_value / 1024.0,
                growth
            ),
            "limit": "last-window median <= first-window median + 5.0 %",
        }));
        let last_t = rss.last().map(|(t, _)| *t).unwrap_or(0.0);
        let projected = if last_t != 0.0 {
            slope(&rss) * last_t / first * 100.0
        } else {
            0.0
        };
        criteria.push(json!({
            "name": "rss_trend",
            "status": if projected <= 5.0 { "PASS" } else { "FAIL" },
            "observed": format!("least-squares projection over the run {:+.1} %", projected),
            "limit": "projected growth <= 5.0 % (no monotonic climb)",
        }));
    } else {
        criteria.push(json!({
            "name": "rss_growth",
            "status": "SKIP",
            "observed": "no rss_kb in the series",
            "limit": "--pid not supplied",
        }));
        criteria.push(json!({
            "name": "rss_trend",
            "status": "SKIP",
            "observed": "no rss_kb in the series",
            "limit": "--pid not supplied",
        }));
    }

    let fds: Vec<(f64, f64)> = samples
        .iter()
        .filter_map(|sample| {
            let fd_value = sample.get("fds")?;
            if !py_truthy(fd_value) {
                return None;
            }
            let t_s = sample.get("t_s").map(json_f64).unwrap_or(0.0);
            Some((t_s, json_f64(fd_value)))
        })
        .collect();
    if fds.len() >= 2 {
        let delta = fds[fds.len() - 1].1 - fds[0].1;
        criteria.push(json!({
            "name": "fd_growth",
            "status": if delta <= 32.0 { "PASS" } else { "FAIL" },
            "observed": format!(
                "{:.0} -> {:.0} descriptors ({:+.0})",
                fds[0].1,
                fds[fds.len() - 1].1,
                delta
            ),
            "limit": "last minus first <= 32",
        }));
    } else {
        criteria.push(json!({
            "name": "fd_growth",
            "status": "SKIP",
            "observed": "no fds in the series",
            "limit": "--pid not supplied",
        }));
    }

    let ok = criteria.iter().all(|entry| {
        entry.get("status").and_then(Value::as_str) != Some("FAIL")
    });
    let measured = measurement_mode.as_str() == Some("measured");
    let skipped: Vec<String> = criteria
        .iter()
        .filter(|entry| entry.get("status").and_then(Value::as_str) == Some("SKIP"))
        .filter_map(|entry| entry.get("name").and_then(Value::as_str).map(|s| s.to_string()))
        .collect();
    json!({
        "ok": ok,
        "claim_ready": ok && measured && skipped.is_empty(),
        "measurement_mode": measurement_mode,
        "unverified": !measured || !skipped.is_empty(),
        "skipped": skipped,
        "unusable": Value::Null,
        "profile": series.get("profile").cloned().unwrap_or(Value::Null),
        "criteria": criteria,
        "first_failure": first_failure(&samples, &null),
    })
}

fn render(report: &Value) -> String {
    if let Some(unusable) = report.get("unusable") {
        if py_truthy(unusable) {
            return format!("soak gate: UNUSABLE {}", py_str_value(unusable));
        }
    }
    let profile = match report.get("profile") {
        Some(v) if py_truthy(v) => py_str_value(v),
        _ => "unknown".to_string(),
    };
    let criteria = report
        .get("criteria")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mode = match report.get("measurement_mode") {
        Some(v) => py_str_value(v),
        None => "simulated".to_string(),
    };
    let mut lines = vec![format!(
        "soak gate: profile={} criteria={} mode={}",
        profile,
        criteria.len(),
        mode
    )];
    for entry in &criteria {
        let status = entry.get("status").and_then(Value::as_str).unwrap_or("");
        let name = entry.get("name").and_then(Value::as_str).unwrap_or("");
        let observed = entry.get("observed").and_then(Value::as_str).unwrap_or("");
        let limit = entry.get("limit").and_then(Value::as_str).unwrap_or("");
        lines.push(format!(
            "  {:<4} {:<14} {} · {}",
            status, name, observed, limit
        ));
    }
    if let Some(first) = report.get("first_failure") {
        if py_truthy(first) {
            let name = first.get("name").and_then(Value::as_str).unwrap_or("");
            let t_s = first
                .get("t_s")
                .map(py_str_value)
                .unwrap_or_else(|| "None".to_string());
            lines.push(format!("  FIRST FAILURE {} at {}s", name, t_s));
        }
    }
    let ok = report.get("ok").map(py_truthy).unwrap_or(false);
    lines.push(format!("RESULT: {}", if ok { "ok" } else { "FAILED" }));
    let claim_ready = report.get("claim_ready").map(py_truthy).unwrap_or(false);
    if claim_ready {
        lines.push("CLAIM: measured capacity envelope verified".to_string());
    } else {
        let reason = if report.get("measurement_mode").and_then(Value::as_str) != Some("measured") {
            "simulated/offline series"
        } else {
            "runtime criteria skipped"
        };
        lines.push(format!("CLAIM: UNVERIFIED ({})", reason));
    }
    lines.join("\n")
}

fn self_test() -> i32 {
    let build_sample = |t: f64,
                        rss: Option<f64>,
                        fds: Option<i64>,
                        status: &str,
                        refusals: i64,
                        refused_llm: i64,
                        active: i64,
                        peak: i64,
                        pools: i64| -> Value {
        json!({
            "t_s": t,
            "rss_kb": rss.map(Value::from).unwrap_or(Value::Null),
            "fds": fds.map(Value::from).unwrap_or(Value::Null),
            "ready": {
                "status": status,
                "admission": {
                    "active": [active, 0, 0, 0, 0, 0],
                    "queued": [0, 0, 0, 0, 0, 0],
                },
                "llm_admission": {
                    "interactive": {"active": active, "queued": 0},
                    "agent": {"active": 0, "queued": 0},
                    "refused_total": refused_llm,
                },
            },
            "budget": {
                "tenant_capacity": 45,
                "tenant_pools": pools,
                "max_tenant_pools": 24,
                "peak_tenant_connections": peak,
                "refusals": refusals,
                "checkout_failures": 0,
            },
        })
    };
    let n = 24usize;
    let workload = json!({
        "profile": "C",
        "registered_accounts": 10_000,
        "established_sessions": 10_000,
        "active_editors": 2_000,
        "edits_per_second": 400,
        "hottest_document_bytes": 50 * 1024 * 1024,
    });
    let clean_samples: Vec<Value> = (0..n)
        .map(|i| {
            build_sample(
                i as f64 * 5.0,
                Some((512000 + (i % 2) * 512) as f64),
                Some(210),
                "ok",
                0,
                0,
                0,
                7,
                2,
            )
        })
        .collect();
    let clean = json!({
        "profile": "laptop",
        "workload_profile": "C",
        "workload": workload,
        "samples": clean_samples,
    });
    let leaky = json!({
        "profile": "laptop",
        "samples": (0..n).map(|i| build_sample(
            i as f64 * 5.0,
            Some(512000.0 * (1.0 + i as f64 / 100.0)),
            Some(210),
            "ok", 0, 0, 0, 7, 2,
        )).collect::<Vec<_>>(),
    });
    let fds_series = json!({
        "profile": "laptop",
        "samples": (0..n).map(|i| build_sample(
            i as f64 * 5.0,
            Some(512000.0),
            Some(210 + i as i64 * 3),
            "ok", 0, 0, 0, 7, 2,
        )).collect::<Vec<_>>(),
    });
    let saturated = json!({
        "profile": "8vcpu",
        "samples": (0..n).map(|i| build_sample(
            i as f64 * 5.0, Some(512000.0), Some(210), "ok", 0, 0, 0, 60, 2,
        )).collect::<Vec<_>>(),
    });
    let refused = json!({
        "profile": "2vcpu",
        "samples": (0..n).map(|i| build_sample(
            i as f64 * 5.0, Some(512000.0), Some(210), "ok", i as i64, i as i64, 0, 7, 2,
        )).collect::<Vec<_>>(),
    });
    let stuck = json!({
        "profile": "laptop",
        "samples": (0..n).map(|i| build_sample(
            i as f64 * 5.0, Some(512000.0), Some(210), "ok", 0, 0,
            if i == n - 1 { 1 } else { 0 }, 7, 2,
        )).collect::<Vec<_>>(),
    });
    let degraded = json!({
        "profile": "laptop",
        "samples": (0..n).map(|i| build_sample(
            i as f64 * 5.0, Some(512000.0), Some(210),
            if i == n - 1 { "degraded" } else { "ok" },
            0, 0, 0, 7, 2,
        )).collect::<Vec<_>>(),
    });
    let clean_for_poll: Vec<Value> = (0..n)
        .map(|i| build_sample(i as f64 * 5.0, Some(512000.0), Some(210), "ok", 0, 0, 0, 7, 2))
        .collect();
    let poll_error = json!({
        "profile": "laptop",
        "failures": 1,
        "samples": clean_for_poll,
    });
    let short_samples: Vec<Value> = clean
        .get("samples")
        .and_then(Value::as_array)
        .map(|a| a.iter().take(2).cloned().collect())
        .unwrap_or_default();
    let short = json!({"profile": "laptop", "samples": short_samples});
    let expectations: Vec<(&str, &Value, i32)> = vec![
        ("clean soak", &clean, 0),
        ("rss leak", &leaky, 1),
        ("fd leak", &fds_series, 1),
        ("db saturation", &saturated, 1),
        ("refusals", &refused, 1),
        ("queue stuck", &stuck, 1),
        ("degraded last", &degraded, 1),
        ("poll error", &poll_error, 1),
        ("too few samples", &short, 1),
    ];
    let mut failures: Vec<String> = Vec::new();
    for (label, series, expected_failed) in expectations {
        let report = evaluate(series, DEFAULT_MIN_SAMPLES);
        let unusable = report.get("unusable").map(py_truthy).unwrap_or(false);
        let ok = report.get("ok").map(py_truthy).unwrap_or(false);
        let failed = if unusable || !ok { 1 } else { 0 };
        if failed != expected_failed {
            failures.push(format!(
                "{}: expected {}",
                label,
                if expected_failed != 0 { "FAIL" } else { "PASS" }
            ));
        }
        if unusable && label != "too few samples" {
            failures.push(format!(
                "{}: unexpected UNUSABLE {}",
                label,
                report.get("unusable").map(py_str_value).unwrap_or_default()
            ));
        }
    }
    let simulated_report = evaluate(&clean, DEFAULT_MIN_SAMPLES);
    if simulated_report.get("measurement_mode").and_then(Value::as_str) != Some("simulated")
        || simulated_report.get("claim_ready").map(py_truthy).unwrap_or(false)
    {
        failures.push("simulated series: must remain explicitly unverified".to_string());
    }
    let mut measured_clean = clean.clone();
    if let Some(obj) = measured_clean.as_object_mut() {
        obj.insert("measurement_mode".to_string(), json!("measured"));
    }
    let measured_report = evaluate(&measured_clean, DEFAULT_MIN_SAMPLES);
    if !measured_report.get("claim_ready").map(py_truthy).unwrap_or(false) {
        failures.push("complete measured series: should be claim-ready".to_string());
    }
    let mut invalid_mode = clean.clone();
    if let Some(obj) = invalid_mode.as_object_mut() {
        obj.insert("measurement_mode".to_string(), json!("hardware-ish"));
    }
    let invalid_report = evaluate(&invalid_mode, DEFAULT_MIN_SAMPLES);
    if !invalid_report.get("unusable").map(py_truthy).unwrap_or(false)
        || invalid_report.get("claim_ready").map(py_truthy).unwrap_or(false)
    {
        failures.push("invalid measurement mode: must fail closed".to_string());
    }
    for failure in &failures {
        println!("SELF-TEST FAIL {}", failure);
    }
    println!("RESULT: {}", if failures.is_empty() { "ok" } else { "FAILED" });
    if failures.is_empty() { 0 } else { 1 }
}

fn build_workload(args: &SoakArgs, profile: &str) -> Value {
    json!({
        "profile": profile,
        "registered_accounts": args.registered_accounts,
        "established_sessions": args.established_sessions,
        "active_editors": args.active_editors,
        "edits_per_second": args.edits_per_second,
        "hottest_document_bytes": args.hottest_document_bytes,
    })
}

fn parse_args(raw_args: Vec<String>) -> Result<SoakArgs, String> {
    let args = normalize_long_equals(raw_args);
    let mut parsed = SoakArgs {
        sample: None,
        collect: false,
        base: "http://localhost:8080".to_string(),
        token: env::var("GB_TOKEN").unwrap_or_default(),
        pid: None,
        duration: 60.0,
        interval: 5.0,
        profile: "unknown".to_string(),
        workload_profile: None,
        registered_accounts: 0,
        established_sessions: 0,
        active_editors: 0,
        edits_per_second: 0.0,
        hottest_document_bytes: 0,
        min_samples: DEFAULT_MIN_SAMPLES as i64,
        json: false,
        self_test: false,
    };
    let mut i = 0usize;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--collect" => parsed.collect = true,
            "--json" => parsed.json = true,
            "--self-test" => parsed.self_test = true,
            "--sample" => parsed.sample = Some(take_value(&args, &mut i, arg)?),
            "--base" => parsed.base = take_value(&args, &mut i, arg)?,
            "--token" => parsed.token = take_value(&args, &mut i, arg)?,
            "--profile" => parsed.profile = take_value(&args, &mut i, arg)?,
            "--workload-profile" => {
                let value = take_value(&args, &mut i, arg)?;
                if !["A", "B", "C", "D"].contains(&value.as_str()) {
                    return Err(format!(
                        "argument --workload-profile: invalid choice: '{}' (choose from 'A', 'B', 'C', 'D')",
                        value
                    ));
                }
                parsed.workload_profile = Some(value);
            }
            "--pid" => {
                let value = take_value(&args, &mut i, arg)?;
                parsed.pid = Some(value.parse::<i64>().map_err(|_| format!("argument --pid: invalid int value: '{}'", value))?);
            }
            "--duration" => {
                let value = take_value(&args, &mut i, arg)?;
                parsed.duration = value.parse::<f64>().map_err(|_| format!("argument --duration: invalid float value: '{}'", value))?;
            }
            "--interval" => {
                let value = take_value(&args, &mut i, arg)?;
                parsed.interval = value.parse::<f64>().map_err(|_| format!("argument --interval: invalid float value: '{}'", value))?;
            }
            "--registered-accounts" => {
                let value = take_value(&args, &mut i, arg)?;
                parsed.registered_accounts = value.parse::<i64>().map_err(|_| format!("argument --registered-accounts: invalid int value: '{}'", value))?;
            }
            "--established-sessions" => {
                let value = take_value(&args, &mut i, arg)?;
                parsed.established_sessions = value.parse::<i64>().map_err(|_| format!("argument --established-sessions: invalid int value: '{}'", value))?;
            }
            "--active-editors" => {
                let value = take_value(&args, &mut i, arg)?;
                parsed.active_editors = value.parse::<i64>().map_err(|_| format!("argument --active-editors: invalid int value: '{}'", value))?;
            }
            "--edits-per-second" => {
                let value = take_value(&args, &mut i, arg)?;
                parsed.edits_per_second = value.parse::<f64>().map_err(|_| format!("argument --edits-per-second: invalid float value: '{}'", value))?;
            }
            "--hottest-document-bytes" => {
                let value = take_value(&args, &mut i, arg)?;
                parsed.hottest_document_bytes = value.parse::<i64>().map_err(|_| format!("argument --hottest-document-bytes: invalid int value: '{}'", value))?;
            }
            "--min-samples" => {
                let value = take_value(&args, &mut i, arg)?;
                parsed.min_samples = value.parse::<i64>().map_err(|_| format!("argument --min-samples: invalid int value: '{}'", value))?;
            }
            _ => return Err(format!("unrecognized arguments: {}", arg)),
        }
        i += 1;
    }
    Ok(parsed)
}

pub fn soak_gate_main(raw_args: Vec<String>) -> i32 {
    let mut args_vec = raw_args;
    if let Some(position) = args_vec.iter().position(|a| a == "--llm-soak") {
        args_vec.remove(position);
        return soak_llm_admission_main(args_vec);
    }
    let args = match parse_args(args_vec) {
        Ok(args) => args,
        Err(msg) => {
            eprintln!("soak_gate.py: error: {}", msg);
            return 2;
        }
    };
    if args.self_test {
        return self_test();
    }
    let mut series: Value;
    if args.collect {
        if args.token.is_empty() {
            eprintln!("soak: --token or GB_TOKEN is required to read /ready");
            return 2;
        }
        let sample_path = match &args.sample {
            Some(path) => path.clone(),
            None => {
                eprintln!("soak: --collect needs --sample <out.json>");
                return 2;
            }
        };
        series = match collect(&args) {
            Ok(series) => series,
            Err(error) => {
                eprintln!("soak: {}", error);
                return 2;
            }
        };
        if let Some(profile) = &args.workload_profile {
            if let Some(obj) = series.as_object_mut() {
                obj.insert(
                    "workload_profile".to_string(),
                    Value::String(profile.clone()),
                );
                obj.insert("workload".to_string(), build_workload(&args, profile));
            }
        }
        let path = Path::new(&sample_path);
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Err(error) = fs::write(
            path,
            serde_json::to_string_pretty(&series).unwrap_or_default(),
        ) {
            eprintln!("soak: cannot write {}: {}", sample_path, error);
            return 1;
        }
        let count = series
            .get("samples")
            .and_then(Value::as_array)
            .map(|a| a.len())
            .unwrap_or(0);
        eprintln!("soak: wrote {} samples to {}", count, sample_path);
    } else if let Some(sample_path) = &args.sample {
        let text = match fs::read_to_string(sample_path) {
            Ok(text) => text,
            Err(error) => {
                eprintln!("soak: cannot read {}: {}", sample_path, error);
                return 2;
            }
        };
        series = match serde_json::from_str(&text) {
            Ok(value) => value,
            Err(error) => {
                eprintln!("soak: cannot read {}: {}", sample_path, error);
                return 2;
            }
        };
    } else {
        eprintln!("soak: pass --sample <json> or --collect");
        return 2;
    }
    if let Some(profile) = &args.workload_profile {
        let has_workload = series
            .get("workload")
            .map(py_truthy)
            .unwrap_or(false);
        if !has_workload {
            if let Some(obj) = series.as_object_mut() {
                obj.insert(
                    "workload_profile".to_string(),
                    Value::String(profile.clone()),
                );
                obj.insert("workload".to_string(), build_workload(&args, profile));
            }
        }
    }
    let minimum = if args.min_samples <= SMOKE_MIN_SAMPLES as i64 {
        SMOKE_MIN_SAMPLES
    } else {
        args.min_samples as usize
    };
    let report = evaluate(&series, minimum);
    if report.get("unusable").map(py_truthy).unwrap_or(false) {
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
