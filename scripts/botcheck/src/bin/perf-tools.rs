//! Rust port of bottest/tools/perf/{check_perf_budgets.py,perf_selftest.py}
//! and scripts/load/k6_to_snapshot.py (#2459 / #2115).

#[path = "bottest_support/mod.rs"]
mod support;

use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use support::{
    json_compact, json_pretty, map_insert, number_from_f64, number_from_i64, python_repr_str,
    python_str_value, read_stdin_to_string, round_places, unique_temp_dir, utc_now_iso,
};

const MAX: &str = "max";
const MIN: &str = "min";
const DIRECTIONS_REPR: &str = "('max', 'min')";

const TREND_METRICS: [(&str, &str); 7] = [
    ("http_req_duration", "rest.api_ms"),
    ("ws_first_token_ms", "chat.first_token_ms"),
    ("queue_wait_ms", "queue.wait_ms"),
    ("tool_duration_ms", "chat.tool_call_ms"),
    ("db_query_ms", "dep.db_ms"),
    ("cache_query_ms", "dep.cache_ms"),
    ("drive_request_ms", "dep.drive_ms"),
];

const RATE_METRICS: [(&str, &str); 5] = [
    ("http_req_failed", "turn.error_pct"),
    ("server_error_rate", "turn.error_pct"),
    ("ws_unexpected_disconnect_pct", "ws.unexpected_disconnect_pct"),
    ("llm_provider_error_rate", "llm.provider_error_pct"),
    ("llm_provider_retry_rate", "llm.provider_retry_pct"),
];

// ---------------------------------------------------------------------------
// check_perf_budgets
// ---------------------------------------------------------------------------

fn load_config(path: &Path) -> Result<Value, String> {
    let text = fs::read_to_string(path)
        .map_err(|e| format!("{}: cannot read config: {}", path.display(), e))?;
    let raw: Value = serde_json::from_str(&text)
        .map_err(|e| format!("{}: invalid JSON: {}", path.display(), e))?;
    if !raw.is_object() {
        return Err(format!(
            "{}: config top level must be an object",
            path.display()
        ));
    }
    Ok(raw)
}

fn load_report(path: &Path) -> Result<Value, String> {
    let text = fs::read_to_string(path)
        .map_err(|e| format!("{}: cannot read report: {}", path.display(), e))?;
    let raw: Value = serde_json::from_str(&text)
        .map_err(|e| format!("{}: invalid JSON: {}", path.display(), e))?;
    let ok = raw.is_object()
        && raw
            .get("apps")
            .map(|v| v.is_object())
            .unwrap_or(false);
    if !ok {
        return Err(format!(
            "{}: report must be an object with an 'apps' object",
            path.display()
        ));
    }
    Ok(raw)
}

fn is_number(value: &Value) -> Option<f64> {
    match value {
        Value::Number(n) => n.as_f64().filter(|f| f.is_finite()),
        _ => None,
    }
}

fn number_equals_int(value: Option<&Value>, expected: i64) -> bool {
    match value {
        Some(Value::Number(n)) => n.as_f64().map(|f| f == expected as f64).unwrap_or(false),
        Some(Value::Bool(b)) => {
            let v = if *b { 1.0 } else { 0.0 };
            v == expected as f64
        }
        _ => false,
    }
}

fn validate_config(config: &Value) -> Vec<String> {
    let mut problems: Vec<String> = Vec::new();
    if !number_equals_int(config.get("schema_version"), 1) {
        problems.push("schema_version must be 1".to_string());
    }
    if !number_equals_int(config.get("issue"), 2459) {
        problems.push("issue must be 2459".to_string());
    }
    if !config
        .get("reference_profile")
        .map(|v| v.is_object())
        .unwrap_or(false)
    {
        problems.push("reference_profile must be an object".to_string());
    }
    let metrics_opt = config.get("metrics");
    let metrics = match metrics_opt.and_then(|v| v.as_object()) {
        Some(m) if !m.is_empty() => m,
        _ => {
            problems.push("metrics must be a non-empty object".to_string());
            return problems;
        }
    };
    let mut metric_names: Vec<&String> = metrics.keys().collect();
    metric_names.sort();
    for name in &metric_names {
        if name.is_empty() {
            problems.push("metrics: empty metric name".to_string());
            continue;
        }
        let definition = match metrics.get(*name).and_then(|v| v.as_object()) {
            Some(d) => d,
            None => {
                problems.push(format!("metrics.{}: must be an object", name));
                continue;
            }
        };
        match definition.get("unit").and_then(|v| v.as_str()) {
            Some(u) if !u.is_empty() => {}
            _ => problems.push(format!("metrics.{}.unit must be a non-empty string", name)),
        }
        let direction_ok = matches!(
            definition.get("direction").and_then(|v| v.as_str()),
            Some("max") | Some("min")
        );
        if !direction_ok {
            problems.push(format!(
                "metrics.{}.direction must be one of {}",
                name, DIRECTIONS_REPR
            ));
        }
        match definition.get("label").and_then(|v| v.as_str()) {
            Some(l) if !l.is_empty() => {}
            _ => problems.push(format!("metrics.{}.label must be a non-empty string", name)),
        }
    }
    match config.get("core_metrics").and_then(|v| v.as_array()) {
        Some(core) if !core.is_empty() => {
            for item in core {
                let declared = item
                    .as_str()
                    .map(|s| metrics.contains_key(s))
                    .unwrap_or(false);
                if !declared {
                    problems.push(format!(
                        "core_metrics.{}: not declared in metrics",
                        python_str_value(item)
                    ));
                }
            }
        }
        _ => problems.push("core_metrics must be a non-empty list".to_string()),
    }
    let apps_opt = config.get("apps");
    let apps = match apps_opt.and_then(|v| v.as_object()) {
        Some(a) if !a.is_empty() => a,
        _ => {
            problems.push("apps must be a non-empty object".to_string());
            return problems;
        }
    };
    let mut app_names: Vec<&String> = apps.keys().collect();
    app_names.sort();
    for app in &app_names {
        if app.is_empty() {
            problems.push("apps: empty app name".to_string());
            continue;
        }
        let entry = match apps.get(*app).and_then(|v| v.as_object()) {
            Some(e) => e,
            None => {
                problems.push(format!("apps.{}: must be an object", app));
                continue;
            }
        };
        let budgets = match entry.get("budgets").and_then(|v| v.as_object()) {
            Some(b) => b,
            None => {
                problems.push(format!("apps.{}.budgets must be an object", app));
                continue;
            }
        };
        for name in &metric_names {
            if !budgets.contains_key(*name) {
                problems.push(format!(
                    "apps.{}.budgets.{}: missing required budget",
                    app, name
                ));
            }
        }
        let mut budget_names: Vec<&String> = budgets.keys().collect();
        budget_names.sort();
        for name in budget_names {
            if !metrics.contains_key(name) {
                problems.push(format!(
                    "apps.{}.budgets.{}: not declared in metrics",
                    app, name
                ));
                continue;
            }
            let value_ok = budgets
                .get(name)
                .map(|v| match is_number(v) {
                    Some(f) => f > 0.0,
                    None => false,
                })
                .unwrap_or(false);
            if !value_ok {
                problems.push(format!(
                    "apps.{}.budgets.{}: must be a positive finite number",
                    app, name
                ));
            }
        }
    }
    problems
}

fn evaluate(config: &Value, report: &Value) -> Value {
    let apps = match config.get("apps").and_then(|v| v.as_object()) {
        Some(m) => Map::clone(m),
        None => Map::new(),
    };
    let metrics = match config.get("metrics").and_then(|v| v.as_object()) {
        Some(m) => Map::clone(m),
        None => Map::new(),
    };
    let report_apps = match report.get("apps").and_then(|v| v.as_object()) {
        Some(m) => Map::clone(m),
        None => Map::new(),
    };
    let mut results: Vec<Value> = Vec::new();
    let mut breaches: Vec<Value> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();

    let mut app_names: Vec<&String> = apps.keys().collect();
    app_names.sort();
    for app in app_names {
        let app_entry = match apps.get(app).and_then(|v| v.as_object()) {
            Some(e) => e,
            None => continue,
        };
        let budgets = match app_entry.get("budgets").and_then(|v| v.as_object()) {
            Some(b) => b,
            None => continue,
        };
        let mut budget_names: Vec<&String> = budgets.keys().collect();
        budget_names.sort();
        let measured = report_apps.get(app).and_then(|v| v.as_object());
        if measured.is_none() {
            let mut bmap = Map::new();
            map_insert(&mut bmap, "kind", Value::String("missing_app".to_string()));
            map_insert(&mut bmap, "app", Value::String(String::clone(app)));
            map_insert(&mut bmap, "metric", Value::String("-".to_string()));
            map_insert(
                &mut bmap,
                "detail",
                Value::String("report has no measurements for this budgeted app".to_string()),
            );
            breaches.push(Value::Object(bmap));
            for name in &budget_names {
                let definition = metrics.get(*name).and_then(|v| v.as_object());
                let direction = definition
                    .and_then(|d| d.get("direction"))
                    .cloned()
                    .unwrap_or(Value::Null);
                let unit = definition
                    .and_then(|d| d.get("unit"))
                    .cloned()
                    .unwrap_or(Value::Null);
                let budget = budgets.get(*name).cloned().unwrap_or(Value::Null);
                let mut rmap = Map::new();
                map_insert(&mut rmap, "app", Value::String(String::clone(app)));
                map_insert(&mut rmap, "metric", Value::String(String::clone(*name)));
                map_insert(&mut rmap, "value", Value::Null);
                map_insert(&mut rmap, "budget", budget);
                map_insert(&mut rmap, "direction", direction);
                map_insert(&mut rmap, "unit", unit);
                map_insert(&mut rmap, "met", Value::Bool(false));
                results.push(Value::Object(rmap));
            }
            continue;
        }
        let measured_map = match measured {
            Some(m) => m,
            None => continue,
        };
        for name in &budget_names {
            let budget = budgets.get(*name).cloned().unwrap_or(Value::Null);
            let definition = metrics.get(*name).and_then(|v| v.as_object());
            let direction = definition
                .and_then(|d| d.get("direction"))
                .and_then(|v| v.as_str())
                .unwrap_or(MAX);
            let unit = definition
                .and_then(|d| d.get("unit"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let present = measured_map.contains_key(*name);
            let value = measured_map.get(*name).cloned().unwrap_or(Value::Null);
            let mut rmap = Map::new();
            map_insert(&mut rmap, "app", Value::String(String::clone(app)));
            map_insert(&mut rmap, "metric", Value::String(String::clone(*name)));
            map_insert(&mut rmap, "value", value.clone());
            map_insert(&mut rmap, "budget", budget.clone());
            map_insert(&mut rmap, "direction", Value::String(direction.to_string()));
            map_insert(&mut rmap, "unit", Value::String(unit.to_string()));
            map_insert(&mut rmap, "met", Value::Bool(false));
            let value_num = is_number(&value);
            if value_num.is_none() {
                let kind = if present {
                    "invalid_metric"
                } else {
                    "missing_metric"
                };
                let mut bmap = Map::new();
                map_insert(&mut bmap, "kind", Value::String(kind.to_string()));
                map_insert(&mut bmap, "app", Value::String(String::clone(app)));
                map_insert(&mut bmap, "metric", Value::String(String::clone(*name)));
                map_insert(
                    &mut bmap,
                    "detail",
                    Value::String(
                        "metric is missing or not a finite number in the report".to_string(),
                    ),
                );
                breaches.push(Value::Object(bmap));
            } else {
                let vf = value_num.unwrap_or(0.0);
                let bf = is_number(&budget).unwrap_or(0.0);
                let breached =
                    (direction == MAX && vf > bf) || (direction == MIN && vf < bf);
                if breached {
                    let op = if direction == MAX { ">" } else { "<" };
                    let detail = format!(
                        "{} {} {} {}",
                        python_str_value(&value),
                        op,
                        python_str_value(&budget),
                        unit
                    );
                    let mut bmap = Map::new();
                    map_insert(&mut bmap, "kind", Value::String("budget".to_string()));
                    map_insert(&mut bmap, "app", Value::String(String::clone(app)));
                    map_insert(&mut bmap, "metric", Value::String(String::clone(*name)));
                    map_insert(&mut bmap, "detail", Value::String(detail));
                    breaches.push(Value::Object(bmap));
                } else {
                    map_insert(&mut rmap, "met", Value::Bool(true));
                }
            }
            results.push(Value::Object(rmap));
        }
    }
    let mut report_names: Vec<&String> = report_apps.keys().collect();
    report_names.sort();
    for app in report_names {
        if !apps.contains_key(app) {
            warnings.push(format!(
                "report app {} has no budget in config; ignored",
                python_repr_str(app)
            ));
        }
    }
    let passed = results
        .iter()
        .filter(|r| {
            r.get("met")
                .and_then(|v| v.as_bool())
                .unwrap_or(false)
        })
        .count();
    let mut out = Map::new();
    map_insert(&mut out, "ok", Value::Bool(breaches.is_empty()));
    map_insert(
        &mut out,
        "profile",
        report.get("profile").cloned().unwrap_or(Value::Null),
    );
    map_insert(
        &mut out,
        "measured_at",
        report.get("measured_at").cloned().unwrap_or(Value::Null),
    );
    map_insert(
        &mut out,
        "trace_url",
        report.get("trace_url").cloned().unwrap_or(Value::Null),
    );
    map_insert(&mut out, "checked", number_from_i64(results.len() as i64));
    map_insert(&mut out, "passed", number_from_i64(passed as i64));
    map_insert(&mut out, "results", Value::Array(results));
    map_insert(&mut out, "breaches", Value::Array(breaches));
    map_insert(
        &mut out,
        "warnings",
        Value::Array(warnings.into_iter().map(Value::String).collect()),
    );
    Value::Object(out)
}

fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map(|f| f != 0.0).unwrap_or(false),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

fn render_text(report: &Value) -> String {
    let mut lines: Vec<String> = Vec::new();
    let profile = match report.get("profile") {
        Some(v) if truthy(v) => python_str_value(v),
        _ => "-".to_string(),
    };
    let checked = report
        .get("checked")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    let passed = report
        .get("passed")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    let breaches = report
        .get("breaches")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    lines.push(format!(
        "perf budget check: profile={} checked={} passed={} breaches={}",
        profile,
        checked,
        passed,
        breaches.len()
    ));
    if let Some(trace) = report.get("trace_url") {
        if truthy(trace) {
            lines.push(format!("  trace: {}", python_str_value(trace)));
        }
    }
    if let Some(results) = report.get("results").and_then(|v| v.as_array()) {
        for entry in results {
            let met = entry
                .get("met")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let status = if met { "PASS" } else { "FAIL" };
            let value = entry.get("value").cloned().unwrap_or(Value::Null);
            let shown = if value.is_null() {
                "-".to_string()
            } else {
                python_str_value(&value)
            };
            let direction = entry
                .get("direction")
                .and_then(|v| v.as_str())
                .unwrap_or(MAX);
            let op = if direction == MAX { "<=" } else { ">=" };
            lines.push(format!(
                "  {} {}.{} {} {} {} {}",
                status,
                entry.get("app").and_then(|v| v.as_str()).unwrap_or(""),
                entry.get("metric").and_then(|v| v.as_str()).unwrap_or(""),
                shown,
                op,
                python_str_value(entry.get("budget").unwrap_or(&Value::Null)),
                entry.get("unit").and_then(|v| v.as_str()).unwrap_or("")
            ));
        }
    }
    if let Some(warnings) = report.get("warnings").and_then(|v| v.as_array()) {
        for w in warnings {
            lines.push(format!("  WARN {}", python_str_value(w)));
        }
    }
    for breach in &breaches {
        lines.push(format!(
            "  BREACH {}: {}.{} {}",
            breach.get("kind").and_then(|v| v.as_str()).unwrap_or(""),
            breach.get("app").and_then(|v| v.as_str()).unwrap_or(""),
            breach.get("metric").and_then(|v| v.as_str()).unwrap_or(""),
            breach.get("detail").and_then(|v| v.as_str()).unwrap_or("")
        ));
    }
    let ok = report
        .get("ok")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    lines.push(format!("RESULT: {}", if ok { "ok" } else { "FAILED" }));
    lines.join("\n")
}

// ---------------------------------------------------------------------------
// perf_selftest
// ---------------------------------------------------------------------------

fn add_check(checks: &mut usize, failures: &mut Vec<String>, cond: bool, label: &str) {
    *checks += 1;
    if !cond {
        failures.push(label.to_string());
    }
}

fn compliant_report(config: &Value) -> Value {
    let mut apps_out = Map::new();
    if let Some(apps) = config.get("apps").and_then(|v| v.as_object()) {
        for (app, entry) in apps.iter() {
            if let Some(budgets) = entry.get("budgets").and_then(|v| v.as_object()) {
                apps_out.insert(String::clone(app), Value::Object(Map::clone(budgets)));
            }
        }
    }
    let mut out = Map::new();
    map_insert(&mut out, "profile", Value::String("self-test".to_string()));
    map_insert(
        &mut out,
        "measured_at",
        Value::String("2026-11-26T00:00:00Z".to_string()),
    );
    map_insert(&mut out, "apps", Value::Object(apps_out));
    Value::Object(out)
}

fn deep_clone(v: &Value) -> Value {
    Value::clone(v)
}

fn set_app_metric(report: &mut Value, app: &str, metric: &str, value: Value) {
    if let Some(apps_val) = report.get_mut("apps") {
        if let Some(apps) = apps_val.as_object_mut() {
            if let Some(app_val) = apps.get_mut(app) {
                if let Some(app_obj) = app_val.as_object_mut() {
                    app_obj.insert(metric.to_string(), value);
                }
            }
        }
    }
}

fn remove_app_metric(report: &mut Value, app: &str, metric: &str) {
    if let Some(apps_val) = report.get_mut("apps") {
        if let Some(apps) = apps_val.as_object_mut() {
            if let Some(app_val) = apps.get_mut(app) {
                if let Some(app_obj) = app_val.as_object_mut() {
                    app_obj.remove(metric);
                }
            }
        }
    }
}

fn remove_budget_metric(config: &mut Value, app: &str, metric: &str) {
    if let Some(apps_val) = config.get_mut("apps") {
        if let Some(apps) = apps_val.as_object_mut() {
            if let Some(app_val) = apps.get_mut(app) {
                if let Some(entry) = app_val.as_object_mut() {
                    if let Some(budgets_val) = entry.get_mut("budgets") {
                        if let Some(budgets) = budgets_val.as_object_mut() {
                            budgets.remove(metric);
                        }
                    }
                }
            }
        }
    }
}

fn config_budget(config: &Value, app: &str, metric: &str) -> f64 {
    config
        .get("apps")
        .and_then(|v| v.get(app))
        .and_then(|v| v.get("budgets"))
        .and_then(|v| v.get(metric))
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0)
}

fn perf_selftest(config_path: &Path) -> i32 {
    let mut checks = 0usize;
    let mut failures: Vec<String> = Vec::new();
    let config = match load_config(config_path) {
        Ok(c) => c,
        Err(error) => {
            eprintln!(
                "self-test: cannot load {}: {}",
                config_path.display(),
                error
            );
            return 1;
        }
    };
    add_check(
        &mut checks,
        &mut failures,
        validate_config(&config).is_empty(),
        "shipped config validates with no problems",
    );
    let apps_len = config
        .get("apps")
        .and_then(|v| v.as_object())
        .map(|m| m.len())
        .unwrap_or(0);
    add_check(
        &mut checks,
        &mut failures,
        apps_len >= 3,
        "config declares the three office apps",
    );
    let scroll_dir = config
        .get("metrics")
        .and_then(|m| m.get("scroll_fps"))
        .and_then(|m| m.get("direction"))
        .and_then(|v| v.as_str());
    add_check(
        &mut checks,
        &mut failures,
        scroll_dir == Some(MIN),
        "scroll fps is a higher-is-better budget",
    );
    let all_max = match config.get("core_metrics").and_then(|v| v.as_array()) {
        Some(core) => core.iter().all(|item| match item.as_str() {
            Some(name) if name != "scroll_fps" => config
                .get("metrics")
                .and_then(|m| m.get(name))
                .and_then(|m| m.get("direction"))
                .and_then(|v| v.as_str())
                == Some(MAX),
            Some(_) => true,
            None => false,
        }),
        None => false,
    };
    add_check(
        &mut checks,
        &mut failures,
        all_max,
        "latency/memory budgets are lower-is-better",
    );

    let baseline = compliant_report(&config);
    let tmp = match unique_temp_dir(&env::temp_dir(), "perf-budget-selftest-") {
        Ok(d) => d,
        Err(e) => {
            eprintln!("self-test: cannot create temp dir: {}", e);
            return 1;
        }
    };
    let roundtrip = |name: &str, payload: &Value| -> Result<Value, String> {
        let path = tmp.join(name);
        let text = json_compact(payload);
        fs::write(&path, text).map_err(|e| e.to_string())?;
        load_report(&path)
    };
    let ok_report = match roundtrip("pass.json", &baseline) {
        Ok(r) => evaluate(&config, &r),
        Err(_) => Value::Null,
    };
    let ok_is_true = ok_report.get("ok").and_then(|v| v.as_bool()) == Some(true);
    add_check(
        &mut checks,
        &mut failures,
        ok_is_true,
        "a report at every budget passes",
    );
    let expected: usize = config
        .get("apps")
        .and_then(|v| v.as_object())
        .map(|apps| {
            apps.values()
                .filter_map(|e| e.get("budgets").and_then(|b| b.as_object()))
                .map(|b| b.len())
                .sum::<usize>()
        })
        .unwrap_or(0);
    let checked = ok_report
        .get("checked")
        .and_then(|v| v.as_i64())
        .unwrap_or(-1);
    add_check(
        &mut checks,
        &mut failures,
        checked == expected as i64,
        "every declared app/metric is evaluated",
    );
    let passed = ok_report
        .get("passed")
        .and_then(|v| v.as_i64())
        .unwrap_or(-1);
    add_check(
        &mut checks,
        &mut failures,
        passed == expected as i64,
        "every declared app/metric passes at budget",
    );

    let mut within = deep_clone(&baseline);
    let docs_open = config_budget(&config, "docs", "open_p75_ms");
    set_app_metric(
        &mut within,
        "docs",
        "open_p75_ms",
        number_from_f64(round_places(docs_open * 0.95, 3)),
    );
    let within_ok = roundtrip("within.json", &within)
        .map(|r| evaluate(&config, &r))
        .ok()
        .and_then(|r| r.get("ok").and_then(|v| v.as_bool()))
        == Some(true);
    add_check(
        &mut checks,
        &mut failures,
        within_ok,
        "a 5% improvement stays green",
    );

    let mut regressed = deep_clone(&baseline);
    set_app_metric(
        &mut regressed,
        "docs",
        "open_p75_ms",
        number_from_f64(round_places(docs_open * 1.10, 3)),
    );
    let bad = roundtrip("regressed.json", &regressed)
        .map(|r| evaluate(&config, &r))
        .unwrap_or(Value::Null);
    let bad_ok = bad.get("ok").and_then(|v| v.as_bool());
    add_check(
        &mut checks,
        &mut failures,
        bad_ok == Some(false),
        "a 10% regression past the open budget fails",
    );
    let breach_named = bad
        .get("breaches")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter().any(|b| {
                b.get("kind").and_then(|v| v.as_str()) == Some("budget")
                    && b.get("app").and_then(|v| v.as_str()) == Some("docs")
                    && b.get("metric").and_then(|v| v.as_str()) == Some("open_p75_ms")
            })
        })
        .unwrap_or(false);
    add_check(
        &mut checks,
        &mut failures,
        breach_named,
        "the breach names the regressed app/metric",
    );

    let mut dropped = deep_clone(&baseline);
    let sheets_fps = config_budget(&config, "sheets", "scroll_fps");
    set_app_metric(
        &mut dropped,
        "sheets",
        "scroll_fps",
        number_from_f64(round_places(sheets_fps * 0.90, 3)),
    );
    let dropped_ok = roundtrip("dropped.json", &dropped)
        .map(|r| evaluate(&config, &r))
        .ok()
        .and_then(|r| r.get("ok").and_then(|v| v.as_bool()))
        == Some(false);
    add_check(
        &mut checks,
        &mut failures,
        dropped_ok,
        "a 10% scroll-fps drop fails",
    );

    let mut missing = deep_clone(&baseline);
    remove_app_metric(&mut missing, "slides", "keystroke_p95_ms");
    let missing_report = roundtrip("missing.json", &missing)
        .map(|r| evaluate(&config, &r))
        .unwrap_or(Value::Null);
    add_check(
        &mut checks,
        &mut failures,
        missing_report.get("ok").and_then(|v| v.as_bool()) == Some(false),
        "an omitted metric fails closed",
    );
    let missing_reported = missing_report
        .get("breaches")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .any(|b| b.get("kind").and_then(|v| v.as_str()) == Some("missing_metric"))
        })
        .unwrap_or(false);
    add_check(
        &mut checks,
        &mut failures,
        missing_reported,
        "the omitted metric is reported as missing",
    );

    let mut broken = deep_clone(&config);
    remove_budget_metric(&mut broken, "sheets", "memory_per_tab_mb");
    // broken apps.<app>.budgets.home uses set_app_metric shape
    if let Some(apps_val) = broken.get_mut("apps") {
        if let Some(apps) = apps_val.as_object_mut() {
            if let Some(docs_val) = apps.get_mut("docs") {
                if let Some(docs) = docs_val.as_object_mut() {
                    if let Some(budgets_val) = docs.get_mut("budgets") {
                        if let Some(budgets) = budgets_val.as_object_mut() {
                            budgets.insert("scroll_fps".to_string(), number_from_i64(-1));
                        }
                    }
                }
            }
        }
    }
    let problems = validate_config(&broken);
    let has_missing_budget = problems
        .iter()
        .any(|p| p.contains("memory_per_tab_mb"));
    let has_invalid_budget = problems.iter().any(|p| p.contains("scroll_fps"));
    add_check(
        &mut checks,
        &mut failures,
        has_missing_budget,
        "missing budget is rejected",
    );
    add_check(
        &mut checks,
        &mut failures,
        has_invalid_budget,
        "invalid budget is rejected",
    );

    let bad_path = tmp.join("bad.json");
    let _ = fs::write(&bad_path, "{not json");
    let malformed_rejected = load_report(&bad_path).is_err();
    add_check(
        &mut checks,
        &mut failures,
        malformed_rejected,
        "a malformed report is rejected",
    );
    let _ = fs::remove_dir_all(&tmp);

    if !failures.is_empty() {
        for label in &failures {
            eprintln!("self-test FAIL: {}", label);
        }
        eprintln!(
            "self-test: {}/{} checks failed",
            failures.len(),
            checks
        );
        return 1;
    }
    println!("self-test OK \u{2014} {} checks passed", checks);
    0
}

// ---------------------------------------------------------------------------
// k6_to_snapshot
// ---------------------------------------------------------------------------

fn parse_py_float(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        Value::String(s) => {
            let t = s.trim();
            let lower = t.to_lowercase();
            match lower.as_str() {
                "inf" | "+inf" | "infinity" | "+infinity" => Some(f64::INFINITY),
                "-inf" | "-infinity" => Some(f64::NEG_INFINITY),
                "nan" | "+nan" | "-nan" => Some(f64::NAN),
                _ => t.parse::<f64>().ok(),
            }
        }
        _ => None,
    }
}

fn pick(values: &Map<String, Value>, names: &[&str]) -> Option<f64> {
    for name in names {
        if let Some(v) = values.get(*name) {
            return parse_py_float(v);
        }
    }
    None
}

fn trend_stats(values: &Map<String, Value>) -> BTreeMap<String, f64> {
    let mut stats = BTreeMap::new();
    if let Some(v) = pick(values, &["p(50)", "p50", "med"]) {
        stats.insert("p50".to_string(), v);
    }
    if let Some(v) = pick(values, &["p(95)", "p95"]) {
        stats.insert("p95".to_string(), v);
    }
    if let Some(v) = pick(values, &["p(99)", "p99"]) {
        stats.insert("p99".to_string(), v);
    }
    if let Some(v) = pick(values, &["max"]) {
        stats.insert("max".to_string(), v);
    }
    stats
}

enum MetricVal {
    Stats(BTreeMap<String, f64>),
    Rate(f64),
}

fn class_allowed(klass: &str) -> Option<&'static [&'static str]> {
    match klass {
        "api" => Some(&["rest.api_ms"] as &[&str]),
        "chat" => Some(
            &[
                "chat.first_token_ms",
                "chat.complete_ms",
                "chat.tool_call_ms",
                "ws.unexpected_disconnect_pct",
                "turn.error_pct",
            ] as &[&str],
        ),
        "deps" => Some(&["dep.db_ms", "dep.cache_ms", "dep.drive_ms"] as &[&str]),
        "queue" => Some(&["queue.wait_ms"] as &[&str]),
        "llm" => Some(
            &["llm.provider_error_pct", "llm.provider_retry_pct"] as &[&str],
        ),
        _ => None,
    }
}

fn convert_k6(summary: &Value, klass: Option<&str>) -> Result<(Value, usize), String> {
    let raw_metrics = summary
        .get("metrics")
        .and_then(|v| v.as_object())
        .ok_or_else(|| "the k6 summary has no 'metrics' object".to_string())?;
    let mut metrics: BTreeMap<String, MetricVal> = BTreeMap::new();
    for (name, slo_id) in TREND_METRICS {
        let entry = match raw_metrics.get(name).and_then(|v| v.as_object()) {
            Some(e) => e,
            None => continue,
        };
        let values = entry
            .get("values")
            .and_then(|v| v.as_object())
            .cloned()
            .unwrap_or_default();
        let stats = trend_stats(&values);
        if !stats.is_empty() {
            metrics.insert(slo_id.to_string(), MetricVal::Stats(stats));
        }
    }
    for (name, slo_id) in RATE_METRICS {
        let entry = match raw_metrics.get(name).and_then(|v| v.as_object()) {
            Some(e) => e,
            None => continue,
        };
        let values = entry
            .get("values")
            .and_then(|v| v.as_object())
            .cloned()
            .unwrap_or_default();
        let rate = match pick(&values, &["rate"]) {
            Some(r) => r,
            None => continue,
        };
        let mut percent = rate * 100.0;
        if let Some(MetricVal::Rate(previous)) = metrics.get(slo_id) {
            if *previous > percent {
                percent = *previous;
            }
        }
        metrics.insert(slo_id.to_string(), MetricVal::Rate(percent));
    }
    if let Some(k) = klass {
        if !k.is_empty() {
            let allowed = class_allowed(k).ok_or_else(|| {
                format!(
                    "unknown --class {}; known: api, chat, deps, llm, queue",
                    python_repr_str(k)
                )
            })?;
            metrics.retain(|key, _| allowed.contains(&key.as_str()));
        }
    }
    if metrics.is_empty() {
        return Err("no SLO metric could be derived from this summary".to_string());
    }
    let count = metrics.len();
    let mut out = Map::new();
    for (key, val) in metrics {
        let v = match val {
            MetricVal::Stats(stats) => {
                let mut m = Map::new();
                for (stat, num) in stats {
                    m.insert(stat, number_from_f64(num));
                }
                Value::Object(m)
            }
            MetricVal::Rate(percent) => number_from_f64(percent),
        };
        out.insert(key, v);
    }
    Ok((Value::Object(out), count))
}

struct K6Opts {
    summary: Option<String>,
    out: String,
    profile: String,
    klass: Option<String>,
    model: Option<String>,
    conversations: i64,
    tokens_in: f64,
    tokens_out: f64,
}

fn k6_parser_error(message: &str) -> i32 {
    eprintln!("usage: k6_to_snapshot [options]");
    eprintln!("error: {}", message);
    2
}

fn parse_k6_args(args: &[String]) -> Result<K6Opts, i32> {
    let mut opts = K6Opts {
        summary: None,
        out: "-".to_string(),
        profile: "local-mock".to_string(),
        klass: None,
        model: None,
        conversations: 0,
        tokens_in: 0.0,
        tokens_out: 0.0,
    };
    let mut i = 0usize;
    while i < args.len() {
        let arg = &args[i];
        if arg == "-h" || arg == "--help" {
            println!("usage: k6_to_snapshot --summary FILE|- [--out FILE|-] [--profile NAME] [--class CLASS] [--model MODEL] [--conversations N] [--tokens-in F] [--tokens-out F]");
            return Err(-1);
        }
        let (flag, inline) = match arg.split_once('=') {
            Some((f, v)) => (f, Some(v.to_string())),
            None => (arg.as_str(), None),
        };
        if matches!(
            flag,
            "--summary"
                | "--out"
                | "--profile"
                | "--class"
                | "--model"
                | "--conversations"
                | "--tokens-in"
                | "--tokens-out"
        ) {
            let value = match inline {
                Some(v) => {
                    i += 1;
                    v
                }
                None => {
                    if i + 1 >= args.len() {
                        return Err(k6_parser_error(&format!(
                            "argument {}: expected one argument",
                            flag
                        )));
                    }
                    let v = args[i + 1].clone();
                    i += 2;
                    v
                }
            };
            match flag {
                "--summary" => opts.summary = Some(value),
                "--out" => opts.out = value,
                "--profile" => opts.profile = value,
                "--class" => opts.klass = Some(value),
                "--model" => opts.model = Some(value),
                "--conversations" => match value.parse::<i64>() {
                    Ok(v) => opts.conversations = v,
                    Err(_) => {
                        return Err(k6_parser_error(&format!(
                            "argument --conversations: invalid int value: '{}'",
                            value
                        )))
                    }
                },
                "--tokens-in" => match value.parse::<f64>() {
                    Ok(v) => opts.tokens_in = v,
                    Err(_) => {
                        return Err(k6_parser_error(&format!(
                            "argument --tokens-in: invalid float value: '{}'",
                            value
                        )))
                    }
                },
                "--tokens-out" => match value.parse::<f64>() {
                    Ok(v) => opts.tokens_out = v,
                    Err(_) => {
                        return Err(k6_parser_error(&format!(
                            "argument --tokens-out: invalid float value: '{}'",
                            value
                        )))
                    }
                },
                _ => {}
            }
            continue;
        }
        return Err(k6_parser_error(&format!(
            "unrecognized arguments: {}",
            arg
        )));
    }
    Ok(opts)
}

fn write_text_file(path: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
    }
    fs::write(path, text).map_err(|e| e.to_string())
}

fn run_k6(args: &[String]) -> i32 {
    let opts = match parse_k6_args(args) {
        Ok(o) => o,
        Err(-1) => return 0,
        Err(code) => return code,
    };
    let summary_arg = match &opts.summary {
        Some(s) => s,
        None => {
            return k6_parser_error("the following arguments are required: --summary");
        }
    };
    let summary_text = if summary_arg.as_str() == "-" {
        match read_stdin_to_string() {
            Ok(t) => t,
            Err(e) => {
                eprintln!("k6_to_snapshot: {}", e);
                return 2;
            }
        }
    } else {
        match fs::read_to_string(summary_arg) {
            Ok(t) => t,
            Err(e) => {
                eprintln!("k6_to_snapshot: {}", e);
                return 2;
            }
        }
    };
    let summary: Value = match serde_json::from_str(&summary_text) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("k6_to_snapshot: {}", e);
            return 2;
        }
    };
    let klass = opts.klass.as_deref();
    let (metrics_value, metrics_count) = match convert_k6(&summary, klass) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("k6_to_snapshot: {}", e);
            return 2;
        }
    };
    let mut snapshot = Map::new();
    map_insert(
        &mut snapshot,
        "profile",
        Value::String(opts.profile.clone()),
    );
    map_insert(
        &mut snapshot,
        "measured_at",
        Value::String(utc_now_iso()),
    );
    map_insert(&mut snapshot, "window_days", number_from_i64(0));
    map_insert(&mut snapshot, "source", Value::String("k6".to_string()));
    map_insert(&mut snapshot, "metrics", metrics_value);
    if let Some(model) = &opts.model {
        if !model.is_empty() {
            let mut cost = Map::new();
            map_insert(&mut cost, "model", Value::String(String::clone(model)));
            map_insert(
                &mut cost,
                "conversations",
                number_from_i64(opts.conversations),
            );
            map_insert(&mut cost, "tokens_in", number_from_f64(opts.tokens_in));
            map_insert(&mut cost, "tokens_out", number_from_f64(opts.tokens_out));
            map_insert(&mut snapshot, "cost", Value::Object(cost));
        }
    }
    let text = json_pretty(&Value::Object(snapshot));
    if opts.out.as_str() == "-" {
        println!("{}", text);
    } else {
        if let Err(e) = write_text_file(Path::new(&opts.out), &format!("{}\n", text)) {
            eprintln!("k6_to_snapshot: {}", e);
            return 2;
        }
        println!(
            "k6_to_snapshot: wrote {} ({} metrics)",
            opts.out, metrics_count
        );
    }
    0
}

// ---------------------------------------------------------------------------
// check_perf_budgets CLI + perf-tools dispatcher
// ---------------------------------------------------------------------------

struct BudgetOpts {
    config: String,
    report: Option<String>,
    validate_config: bool,
    self_test: bool,
    json: bool,
}

fn default_config_path() -> String {
    let cwd_path = PathBuf::from("bottest/tools/perf/perf_budgets.json");
    if cwd_path.exists() {
        return cwd_path.to_string_lossy().into_owned();
    }
    if let Some(manifest) = option_env!("CARGO_MANIFEST_DIR") {
        let candidate = Path::new(manifest)
            .parent()
            .and_then(|p| p.parent())
            .map(|root| root.join("bottest/tools/perf/perf_budgets.json"));
        if let Some(c) = candidate {
            if c.exists() {
                return c.to_string_lossy().into_owned();
            }
        }
    }
    cwd_path.to_string_lossy().into_owned()
}

fn budget_parser_error(message: &str) -> i32 {
    eprintln!("usage: check_perf_budgets [--config PATH] (--report PATH | --validate-config | --self-test) [--json]");
    eprintln!("error: {}", message);
    2
}

fn parse_budget_args(args: &[String]) -> Result<BudgetOpts, i32> {
    let mut opts = BudgetOpts {
        config: default_config_path(),
        report: None,
        validate_config: false,
        self_test: false,
        json: false,
    };
    let mut i = 0usize;
    while i < args.len() {
        let arg = &args[i];
        if arg == "--validate-config" {
            opts.validate_config = true;
            i += 1;
            continue;
        }
        if arg == "--self-test" {
            opts.self_test = true;
            i += 1;
            continue;
        }
        if arg == "--json" {
            opts.json = true;
            i += 1;
            continue;
        }
        if arg == "-h" || arg == "--help" {
            println!("usage: check_perf_budgets [--config PATH] (--report PATH | --validate-config | --self-test) [--json]");
            return Err(-1);
        }
        let (flag, inline) = match arg.split_once('=') {
            Some((f, v)) => (f, Some(v.to_string())),
            None => (arg.as_str(), None),
        };
        if matches!(flag, "--config" | "--report") {
            let value = match inline {
                Some(v) => {
                    i += 1;
                    v
                }
                None => {
                    if i + 1 >= args.len() {
                        return Err(budget_parser_error(&format!(
                            "argument {}: expected one argument",
                            flag
                        )));
                    }
                    let v = args[i + 1].clone();
                    i += 2;
                    v
                }
            };
            if flag == "--config" {
                opts.config = value;
            } else {
                opts.report = Some(value);
            }
            continue;
        }
        return Err(budget_parser_error(&format!(
            "unrecognized arguments: {}",
            arg
        )));
    }
    let modes = [opts.report.is_some(), opts.validate_config, opts.self_test]
        .iter()
        .filter(|x| **x)
        .count();
    if modes == 0 {
        return Err(budget_parser_error(
            "one of the arguments --report --validate-config --self-test is required",
        ));
    }
    if modes > 1 {
        return Err(budget_parser_error(
            "arguments --report, --validate-config and --self-test are mutually exclusive",
        ));
    }
    Ok(opts)
}

fn run_budgets(args: &[String]) -> i32 {
    let opts = match parse_budget_args(args) {
        Ok(o) => o,
        Err(-1) => return 0,
        Err(code) => return code,
    };
    if opts.self_test {
        return perf_selftest(Path::new(&opts.config));
    }
    let config = match load_config(Path::new(&opts.config)) {
        Ok(c) => c,
        Err(error) => {
            eprintln!("config error: {}", error);
            return 2;
        }
    };
    let problems = validate_config(&config);
    if !problems.is_empty() {
        for problem in &problems {
            eprintln!("config error: {}", problem);
        }
        return 2;
    }
    if opts.validate_config {
        if opts.json {
            let mut ok_obj = Map::new();
            map_insert(&mut ok_obj, "ok", Value::Bool(true));
            map_insert(&mut ok_obj, "problems", Value::Array(Vec::new()));
            println!("{}", json_compact(&Value::Object(ok_obj)));
        } else {
            let apps_len = config
                .get("apps")
                .and_then(|v| v.as_object())
                .map(|m| m.len())
                .unwrap_or(0);
            let metrics_len = config
                .get("metrics")
                .and_then(|v| v.as_object())
                .map(|m| m.len())
                .unwrap_or(0);
            println!(
                "config OK \u{2014} {} apps, {} metrics",
                apps_len, metrics_len
            );
        }
        return 0;
    }
    let report_path = match &opts.report {
        Some(p) => p,
        None => return budget_parser_error("missing report path"),
    };
    let report = match load_report(Path::new(report_path)) {
        Ok(r) => r,
        Err(error) => {
            eprintln!("report error: {}", error);
            return 2;
        }
    };
    let verdict = evaluate(&config, &report);
    if opts.json {
        println!("{}", json_pretty(&verdict));
    } else {
        println!("{}", render_text(&verdict));
    }
    let ok = verdict
        .get("ok")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    if ok {
        0
    } else {
        1
    }
}

fn parse_selftest_subcommand_args(args: &[String]) -> Result<String, i32> {
    let mut config = default_config_path();
    let mut i = 0usize;
    while i < args.len() {
        let arg = &args[i];
        if arg == "-h" || arg == "--help" {
            println!("usage: perf-tools self-test [--config PATH]");
            return Err(-1);
        }
        if arg == "--self-test" || arg == "--json" {
            i += 1;
            continue;
        }
        let (flag, inline) = match arg.split_once('=') {
            Some((f, v)) => (f, Some(v.to_string())),
            None => (arg.as_str(), None),
        };
        if flag == "--config" {
            let value = match inline {
                Some(v) => {
                    i += 1;
                    v
                }
                None => {
                    if i + 1 >= args.len() {
                        return Err(budget_parser_error(
                            "argument --config: expected one argument",
                        ));
                    }
                    let v = args[i + 1].clone();
                    i += 2;
                    v
                }
            };
            config = value;
            continue;
        }
        return Err(budget_parser_error(&format!(
            "unrecognized arguments: {}",
            arg
        )));
    }
    Ok(config)
}

fn run() -> i32 {
    let mut args: Vec<String> = env::args().skip(1).collect();
    if let Some(first) = args.first().cloned() {
        match first.as_str() {
            "check-perf-budgets"
            | "check_perf_budgets"
            | "perf-budgets"
            | "perf_budgets"
            | "budgets" => {
                args.remove(0);
                return run_budgets(&args);
            }
            "k6-to-snapshot" | "k6_to_snapshot" | "k6" => {
                args.remove(0);
                return run_k6(&args);
            }
            "self-test" | "self_test" | "perf-selftest" | "perf_selftest" => {
                args.remove(0);
                let config = match parse_selftest_subcommand_args(&args) {
                    Ok(c) => c,
                    Err(-1) => return 0,
                    Err(code) => return code,
                };
                return perf_selftest(Path::new(&config));
            }
            "validate-config" => {
                args.remove(0);
                args.push("--validate-config".to_string());
            }
            _ => {}
        }
    }
    run_budgets(&args)
}

fn main() {
    std::process::exit(run());
}
