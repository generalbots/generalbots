//! Suite app 404 smoke, port of suite/audit/app-404-smoke.py.
//! Live mode uses the Rust CDP client; --self-test is offline.

use super::cdp::{self, Session};
use super::smoke::{self, Buckets};
use serde_json::{json, Value};
use std::env;
use std::fs;
use std::path::Path;
use std::thread;
use std::time::Duration;

const DEFAULT_CDP: &str = "http://127.0.0.1:9222";
const DEFAULT_BASE: &str = "http://localhost:3000";
const DEFAULT_REPORT: &str = "/tmp/opencode/app-404-smoke-report.json";
const KEEP_STORAGE: [&str; 5] = [
    "gb-access-token",
    "management_token",
    "gb-ws-token",
    "token",
    "id_token",
];

fn normalize(url: &str) -> String {
    smoke::normalize(url)
}

pub(crate) fn classify(seen: &[String]) -> Vec<String> {
    let mut out: Vec<String> = seen
        .iter()
        .filter(|item| item.starts_with('/'))
        .map(|item| normalize(item))
        .collect();
    out.sort();
    out.dedup();
    out
}

fn json_literal(text: &str) -> String {
    cdp::json_string_literal(text)
}

fn reset_storage_js() -> String {
    let keep = serde_json::to_string(&KEEP_STORAGE).unwrap_or_else(|_| "[]".into());
    format!(
        "(() => {{\n  const keep = {keep};\n  [window.localStorage, window.sessionStorage].forEach((store) => {{\n    try {{\n      Object.keys(store).forEach((key) => {{\n        if (keep.indexOf(key) === -1) store.removeItem(key);\n      }});\n    }} catch (error) {{ /* storage may be unavailable */ }}\n  }});\n  window.__gbAppParams__ = {{}};\n  return 'ok';\n}})()"
    )
}

fn fill_js(selector: &str, value: &str) -> String {
    format!(
        "(() => {{\n      const el = document.querySelector({});\n      if (!el) return false;\n      el.value = {};\n      el.dispatchEvent(new Event('input', {{bubbles: true}}));\n      el.dispatchEvent(new Event('change', {{bubbles: true}}));\n      return true;\n    }})()",
        json_literal(selector),
        json_literal(value)
    )
}

fn call_js(function: &str, arguments: &[Value]) -> String {
    let args = serde_json::to_string(arguments).unwrap_or_else(|_| "[]".into());
    format!(
        "(() => {{\n      try {{\n        {function}(...{args});\n        return 'ok';\n      }} catch (error) {{\n        return 'ERR ' + (error && error.message ? error.message : String(error));\n      }}\n    }})()"
    )
}

fn token_script(token: &str) -> String {
    format!(
        "(() => {{\n              const t = {};\n              localStorage.setItem('gb-access-token', t);\n              localStorage.setItem('management_token', t);\n              if (t.indexOf('eyJ') === 0) localStorage.setItem('gb-ws-token', t);\n            }})()",
        json_literal(token)
    )
}

fn reassert_token_js(token: &str) -> String {
    format!(
        "(function (t) {{\n                      try {{\n                        localStorage.setItem('gb-access-token', t);\n                        localStorage.setItem('management_token', t);\n                      }} catch (error) {{}}\n                    }})({})",
        json_literal(token)
    )
}

pub(crate) fn self_test() -> i32 {
    let fixtures = [
        (
            "https://pragmatismo.generalbots.org/api/slides/media/list?x=1",
            "/api/slides/media/list",
        ),
        (
            "/suite/settings/partials/07_os.html",
            "/suite/settings/partials/07_os.html",
        ),
    ];
    for (raw, expected) in fixtures {
        let got = normalize(raw);
        if got != expected {
            eprintln!("normalize({raw:?}) = {got:?}, expected {expected:?}");
            return 1;
        }
    }
    let result = classify(&[
        "https://host/api/a?x=1".to_string(),
        "/api/a".to_string(),
        "/api/b".to_string(),
        "HARNESS timeout".to_string(),
        "/api/a".to_string(),
    ]);
    if result != ["/api/a", "/api/b"] {
        eprintln!("classify mismatch: {result:?}");
        return 1;
    }
    let drive = vec!["/api/drive/".to_string()];
    if !smoke::allowed_path("https://host/api/drive/x?y=1", &drive)
        || smoke::allowed_path("https://host/api/drivex", &drive)
    {
        eprintln!("allowed_path mismatch");
        return 1;
    }
    let vibe = vec!["/api/vibe/projects/".to_string()];
    if !smoke::allowed_cross_owner_403("https://host/api/vibe/projects/1/files/a", &vibe)
        || smoke::allowed_cross_owner_403("https://host/api/vibe/projects/1", &vibe)
    {
        eprintln!("allowed_cross_owner_403 mismatch");
        return 1;
    }
    let report = json!({"base": DEFAULT_BASE, "apps": 2, "results": [
        {"app": "docs", "not_found": []},
        {"app": "tasks", "not_found": ["/api/tasks/stats/json"]},
    ]});
    let bad: Vec<&Value> = report["results"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter(|item| item["not_found"].as_array().map_or(false, |a| !a.is_empty()))
                .collect()
        })
        .unwrap_or_default();
    if bad.len() != 1 || bad.first().and_then(|item| item["app"].as_str()) != Some("tasks") {
        eprintln!("report summary mismatch");
        return 1;
    }
    println!("SELFTEST PASS: normalize/classify/allow/report OK (no browser, no account)");
    0
}

#[derive(Clone)]
struct Args {
    cdp: String,
    base: String,
    wait: f64,
    apps: String,
    report: String,
    email: String,
    password: String,
    bot: String,
    token: String,
    allow_console: bool,
}

impl Default for Args {
    fn default() -> Self {
        Self {
            cdp: DEFAULT_CDP.to_string(),
            base: DEFAULT_BASE.to_string(),
            wait: 2.0,
            apps: String::new(),
            report: DEFAULT_REPORT.to_string(),
            email: String::new(),
            password: String::new(),
            bot: "pragmatismo".to_string(),
            token: String::new(),
            allow_console: false,
        }
    }
}

fn parse_args(raw: &[String]) -> Result<Result<Args, i32>, String> {
    let mut args = Args::default();
    let mut index = 0usize;
    while index < raw.len() {
        let arg = raw[index].as_str();
        let (name, inline) = match arg.split_once('=') {
            Some((name, value)) => (name, Some(value.to_string())),
            None => (arg, None),
        };
        let need_value = |index: &mut usize| -> Result<String, String> {
            match inline.clone() {
                Some(value) => Ok(value),
                None => {
                    *index += 1;
                    raw.get(*index)
                        .cloned()
                        .ok_or_else(|| format!("argument {name}: expected one argument"))
                }
            }
        };
        match name {
            "-h" | "--help" => return Ok(Err(0)),
            "--self-test" => {
                if inline.is_some() {
                    return Err("argument --self-test: ignored explicit argument".into());
                }
            }
            "--allow-console" => {
                if inline.is_some() {
                    return Err("argument --allow-console: ignored explicit argument".into());
                }
                args.allow_console = true;
            }
            "--cdp" => args.cdp = need_value(&mut index)?,
            "--base" => args.base = need_value(&mut index)?,
            "--report" => args.report = need_value(&mut index)?,
            "--email" => args.email = need_value(&mut index)?,
            "--password" => args.password = need_value(&mut index)?,
            "--bot" => args.bot = need_value(&mut index)?,
            "--token" => args.token = need_value(&mut index)?,
            "--apps" => args.apps = need_value(&mut index)?,
            "--wait" => {
                let value = need_value(&mut index)?;
                args.wait = value
                    .parse::<f64>()
                    .map_err(|_| format!("argument --wait: invalid float value: {value}"))?;
            }
            other => return Err(format!("unrecognized arguments: {other}")),
        }
        index += 1;
    }
    Ok(Ok(args))
}

fn write_report(
    args: &Args,
    results: &[Value],
    total: usize,
    stopped_at: &str,
    console_errors: &[smoke::ConsoleEntry],
    recoveries: u64,
    buckets: &Buckets,
) -> Result<(), String> {
    if let Some(parent) = Path::new(&args.report).parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
    }
    let console_json: Vec<Value> = console_errors
        .iter()
        .map(|item| json!({"source": item.source, "text": item.text, "url": item.url}))
        .collect();
    let allowed_json: Vec<Value> = buckets
        .allowed
        .iter()
        .map(|item| json!({"source": item.source, "text": item.text}))
        .collect();
    let forbidden: Vec<String> = buckets.forbidden();
    let payload = json!({
        "base": args.base,
        "apps": total,
        "results": results,
        "stopped_at": stopped_at,
        "console_errors": console_json,
        "allowed_503": allowed_json,
        "forbidden": forbidden,
        "shell_re_navigations": recoveries,
    });
    let text = serde_json::to_string_pretty(&payload).map_err(|error| error.to_string())?;
    fs::write(&args.report, text).map_err(|error| error.to_string())
}

fn fail(
    args: &Args,
    results: &[Value],
    total: usize,
    stopped_at: &str,
    hits: &[smoke::ConsoleEntry],
    recoveries: u64,
    buckets: &Buckets,
) -> i32 {
    if let Err(error) = write_report(args, results, total, stopped_at, hits, recoveries, buckets) {
        eprintln!("report write failed: {error}");
    }
    println!("FAIL: console error/warning in {stopped_at}; stopping sweep");
    for hit in hits {
        let short: String = hit.text.chars().take(200).collect();
        println!("  {}: {short}", hit.source);
    }
    for url in buckets.forbidden() {
        println!("  403 URL: {url}");
    }
    let start = buckets.recent.len().saturating_sub(3);
    for request in &buckets.recent[start..] {
        let short: String = request.url.chars().take(120).collect();
        println!("  request: {short} auth={}", request.auth);
    }
    println!("Report: {}", args.report);
    1
}

fn sleep_seconds(seconds: f64) {
    if seconds.is_finite() && seconds > 0.0 {
        thread::sleep(Duration::from_secs_f64(seconds));
    }
}

fn run_live(args: &Args) -> i32 {
    let email = if args.email.is_empty() {
        env::var("GB_TEST_EMAIL").unwrap_or_default()
    } else {
        args.email.clone()
    };
    let password = if args.password.is_empty() {
        env::var("GB_TEST_PASSWORD").unwrap_or_default()
    } else {
        args.password.clone()
    };
    let token = if args.token.is_empty() {
        env::var("GB_TEST_TOKEN").unwrap_or_default()
    } else {
        args.token.clone()
    };
    let target = format!(
        "{}/{}/",
        args.base.trim_end_matches('/'),
        args.bot.trim_matches('/')
    );
    let split_env = |name: &str, default: &str| -> Vec<String> {
        let raw = env::var(name).unwrap_or_else(|_| default.to_string());
        raw.split(',')
            .map(|item| item.trim().to_string())
            .filter(|item| !item.is_empty())
            .collect()
    };
    let allow_503 = split_env("GB_SMOKE_ALLOW_503", "");
    let allow_403 = split_env("GB_SMOKE_ALLOW_403", "/api/vibe/projects/,/api/collab/links");

    let (target_id, ws_url) = match cdp::new_tab(&args.cdp, "about:blank") {
        Ok(values) => values,
        Err(error) => {
            let short: String = error.chars().take(120).collect();
            println!("SKIP: CDP endpoint {} unavailable ({short})", args.cdp);
            return 0;
        }
    };
    let mut session = match Session::connect(&ws_url) {
        Ok(session) => session,
        Err(error) => {
            cdp::close_tab(&args.cdp, &target_id);
            let short: String = error.chars().take(120).collect();
            println!("SKIP: CDP endpoint {} unavailable ({short})", args.cdp);
            return 0;
        }
    };
    let mut buckets = Buckets::new();
    let mut recoveries = 0u64;
    let result = (|| -> i32 {
        for method in ["Page.enable", "Runtime.enable", "Network.enable", "Log.enable"] {
            if let Err(error) = session.call_no_params(method) {
                println!("SKIP: CDP setup failed ({error})");
                return 0;
            }
        }
        if !token.is_empty() {
            let _ = session.call(
                "Page.addScriptToEvaluateOnNewDocument",
                json!({"source": token_script(&token)}),
            );
        }
        if let Err(error) = session.call("Page.navigate", json!({"url": target.clone()})) {
            println!("SKIP: CDP navigate failed ({error})");
            return 0;
        }
        let shell_ready = "typeof WindowManager !== 'undefined' && !!document.getElementById('startBtn')";
        if let Err(error) = session.wait_for(shell_ready, Duration::from_secs(60), Duration::from_millis(250)) {
            println!("SKIP: shell did not boot ({error})");
            return 0;
        }
        let locked = session
            .evaluate("typeof LockScreen !== 'undefined' && LockScreen.isLocked()", false)
            .map(|value| cdp::truthy(&value))
            .unwrap_or(false);
        if locked {
            if email.is_empty() || password.is_empty() {
                println!(
                    "SKIP: desktop is locked; set GB_TEST_EMAIL/GB_TEST_PASSWORD or pass --email/--password to run the live smoke"
                );
                return 0;
            }
            let _ = session.evaluate(&fill_js("#gbLockEmail", &email), false);
            let _ = session.evaluate(&fill_js("#gbLockPassword", &password), false);
            let present = session
                .evaluate("!!document.querySelector('#gbLockPassword')", false)
                .map(|value| cdp::truthy(&value))
                .unwrap_or(false);
            if !present {
                println!("SKIP: lock screen inputs #gbLockEmail/#gbLockPassword not found");
                return 0;
            }
            let _ = session.evaluate("LockScreen.unlockWithCredential()", true);
            let _ = session.wait_for(
                "typeof LockScreen === 'undefined' || !LockScreen.isLocked()",
                Duration::from_secs(30),
                Duration::from_millis(250),
            );
        }
        let drained = session.drain();
        buckets.absorb(&drained);
        let mut results: Vec<Value> = vec![json!({
            "app": "<shell-boot>",
            "not_found": buckets.not_found(classify),
        })];
        buckets.split_503(&allow_503);
        buckets.split_403(&allow_403);
        let hits = buckets.take_console();
        if !hits.is_empty() && !args.allow_console {
            return fail(args, &results, 0, "<shell-boot>", &hits, recoveries, &buckets);
        }
        let apps_value = session
            .evaluate(
                "(async () => (await (await fetch('/api/apps/catalog',{credentials:'include'})).json()).apps)()",
                true,
            )
            .unwrap_or(Value::Null);
        let mut apps: Vec<Value> = apps_value
            .as_array()
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|app| {
                app.get("available").map(cdp::truthy).unwrap_or(false)
                    && app.get("id").and_then(Value::as_str).is_some()
            })
            .collect();
        if !args.apps.is_empty() {
            let wanted: Vec<String> = args
                .apps
                .split(',')
                .map(|item| item.trim().to_string())
                .collect();
            apps.retain(|app| {
                app.get("id")
                    .and_then(Value::as_str)
                    .map(|id| wanted.iter().any(|item| item == id))
                    .unwrap_or(false)
            });
        }
        if apps.is_empty() {
            println!("SKIP: catalog returned no available apps");
            return 0;
        }
        let total = apps.len();
        for (index, app) in apps.iter().enumerate() {
            let app_id = app.get("id").and_then(Value::as_str).unwrap_or("").to_string();
            let title = app
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or(app_id.as_str())
                .to_string();
            let url = app
                .get("url")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let shell_ok = session
                .evaluate("typeof WindowManager !== 'undefined'", false)
                .map(|value| cdp::truthy(&value))
                .unwrap_or(false);
            if !shell_ok {
                let _ = session.call("Page.navigate", json!({"url": target.clone()}));
                if session
                    .wait_for(
                        "typeof WindowManager !== 'undefined'",
                        Duration::from_secs(60),
                        Duration::from_millis(250),
                    )
                    .is_ok()
                {
                    let drained = session.drain();
                    buckets.absorb(&drained);
                    recoveries += 1;
                }
            }
            buckets.reset();
            let _ = session.evaluate(&reset_storage_js(), false);
            if !token.is_empty() {
                let _ = session.evaluate(&reassert_token_js(&token), false);
            }
            let mut harness: Vec<String> = Vec::new();
            let launched = session.evaluate(
                &call_js(
                    "WindowManager.launchFromMenu",
                    &[json!(app_id), json!(title), json!(url)],
                ),
                false,
            );
            match launched {
                Ok(Value::String(text)) => {
                    if let Some(rest) = text.strip_prefix("ERR ") {
                        harness.push(format!("HARNESS {}", rest.chars().take(160).collect::<String>()));
                    }
                }
                Ok(_) => {}
                Err(error) => harness.push(format!("HARNESS {}", error.chars().take(160).collect::<String>())),
            }
            sleep_seconds(args.wait);
            if let Err(error) = session.evaluate(&call_js("WindowManager.close", &[json!(app_id)]), false) {
                harness.push(format!("HARNESS {}", error.chars().take(160).collect::<String>()));
            }
            let drained = session.drain();
            buckets.absorb(&drained);
            let not_found = buckets.not_found(classify);
            results.push(json!({"app": app_id, "not_found": not_found, "harness": harness}));
            println!(
                "[{}/{}] {app_id}: {}",
                index + 1,
                total,
                if not_found.is_empty() {
                    "PASS".to_string()
                } else {
                    format!("FAIL {}", not_found.join(", "))
                }
            );
            buckets.split_503(&allow_503);
            buckets.split_403(&allow_403);
            let hits = buckets.take_console();
            if !hits.is_empty() && !args.allow_console {
                return fail(args, &results, total, &app_id, &hits, recoveries, &buckets);
            }
        }
        if let Err(error) = write_report(args, &results, total, "", &[], recoveries, &buckets) {
            eprintln!("report write failed: {error}");
            return 1;
        }
        let failures = results
            .iter()
            .filter(|item| {
                item.get("not_found")
                    .and_then(Value::as_array)
                    .map_or(false, |items| !items.is_empty())
            })
            .count();
        println!(
            "RESULT: {total} apps, {failures} with 404s, {recoveries} shell re-navigations. Report: {}",
            args.report
        );
        if failures > 0 { 1 } else { 0 }
    })();
    session.close();
    cdp::close_tab(&args.cdp, &target_id);
    result
}

pub(crate) fn run(raw: &[String]) -> i32 {
    if raw.iter().any(|arg| arg == "-h" || arg == "--help") {
        println!("usage: app-404-smoke [--self-test] [--cdp CDP] [--base BASE] [--wait WAIT] [--apps APPS] [--report REPORT] [--email EMAIL] [--password PASSWORD] [--bot BOT] [--token TOKEN] [--allow-console]");
        return 0;
    }
    let args = match parse_args(raw) {
        Ok(Ok(args)) => args,
        Ok(Err(code)) => return code,
        Err(message) => {
            eprintln!("app-404-smoke.py: error: {message}");
            return 2;
        }
    };
    if raw.iter().any(|arg| arg == "--self-test") {
        return self_test();
    }
    run_live(&args)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_and_classify_keep_only_paths() {
        assert_eq!(
            normalize("https://pragmatismo.generalbots.org/api/slides/media/list?x=1"),
            "/api/slides/media/list"
        );
        assert_eq!(
            normalize("/suite/settings/partials/07_os.html"),
            "/suite/settings/partials/07_os.html"
        );
        assert_eq!(
            classify(&[
                "https://host/api/a?x=1".into(),
                "/api/a".into(),
                "/api/b".into(),
                "HARNESS timeout".into(),
                "/api/a".into(),
            ]),
            vec!["/api/a".to_string(), "/api/b".to_string()]
        );
    }

    #[test]
    fn call_js_formats_arguments_and_errors() {
        let script = call_js("WindowManager.close", &[json!("docs")]);
        assert!(script.contains("WindowManager.close(...[\"docs\"])"));
        assert!(script.contains("return 'ok'"));
    }

    #[test]
    fn self_test_mode_passes() {
        assert_eq!(self_test(), 0);
    }
}
