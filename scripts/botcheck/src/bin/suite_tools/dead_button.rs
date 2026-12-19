//! Suite dead-button sweep (#1211), port of suite/audit/dead-button-audit.py.

use super::cdp::{self, Session};
use serde_json::{json, Map, Value};
use std::fs;
use std::path::Path;
use std::thread;
use std::time::Duration;

const DEFAULT_CDP: &str = "http://127.0.0.1:9222";
const DEFAULT_BASE: &str = "http://localhost:3000";
const DEFAULT_REPORT: &str = "/tmp/dead-buttons-report.json";
const CLICKABLE: &str = "button,a[href],[role='button'],[onclick],[hx-get],[hx-post],[hx-put],[hx-delete],[data-action],input[type='submit'],input[type='button']";

const COLLECT_JS_TEMPLATE: &str = r#"(() => {
  const nodes = Array.from(document.querySelectorAll(%s));
  const seen = new Set();
  const out = [];
  for (const el of nodes) {
    const rect = el.getBoundingClientRect();
    const style = getComputedStyle(el);
    if (!rect.width || !rect.height) continue;
    if (style.visibility === 'hidden' || style.display === 'none') continue;
    const tag = el.tagName.toLowerCase();
    const text = (el.innerText || el.textContent || '').trim() || el.getAttribute('title') || '';
    const key = tag + ':' + text;
    if (seen.has(key)) continue;
    seen.add(key);
    const id = String(out.length);
    el.setAttribute('data-gb-audit-id', id);
    out.push({id: id, key: key});
  }
  return out;
})()"#;

const GUARD_JS: &str = r#"(() => {
  if (window.__gbAuditGuard) return 'already';
  window.__gbAuditGuard = true;
  document.addEventListener('click', (event) => {
    const link = event.target && event.target.closest && event.target.closest('a[href]');
    if (!link) return;
    const href = link.getAttribute('href') || '';
    if (href && href.charAt(0) !== '#') event.preventDefault();
  }, true);
  return 'installed';
})()"#;

const SIGNATURE_JS: &str = "(() => document.querySelectorAll('button,a[href],[role=button]').length\n  + document.body.innerText.length / 1000)()";

const APPS: &[(&str, &str)] = &[
    ("about", "/about"),
    ("admin", "/admin"),
    ("analytics", "/analytics"),
    ("attendant", "/attendant"),
    ("automations", "/automations"),
    ("banking", "/banking"),
    ("billing", "/billing"),
    ("biometry", "/biometry"),
    ("browser", "/browser"),
    ("calculator", "/calculator"),
    ("calendar", "/calendar"),
    ("campaigns", "/campaigns"),
    ("canvas", "/canvas"),
    ("chat", "/chat"),
    ("clock", "/clock"),
    ("xrm", "/crm"),
    ("dashboards", "/dashboards"),
    ("database", "/database"),
    ("docs", "/docs"),
    ("drive", "/drive"),
    ("email", "/email"),
    ("fraud", "/fraud"),
    ("goals", "/goals"),
    ("governance", "/governance"),
    ("handoff", "/handoff"),
    ("hr", "/hr"),
    ("integrations", "/integrations"),
    ("jukebox", "/jukebox"),
    ("kyc", "/kyc"),
    ("learn", "/learn"),
    ("lists", "/lists"),
    ("mail", "/mail"),
    ("meet", "/meet"),
    ("memory", "/memory"),
    ("minutes", "/minutes"),
    ("monitoring", "/monitoring"),
    ("notepad", "/notepad"),
    ("notes", "/notes"),
    ("o365", "/o365"),
    ("paper", "/paper"),
    ("people", "/people"),
    ("photos", "/photos"),
    ("plan", "/plan"),
    ("player", "/player"),
    ("plugins", "/plugins"),
    ("pos", "/pos"),
    ("products", "/products"),
    ("project", "/project"),
    ("research", "/research"),
    ("retail", "/retail"),
    ("sales", "/sales"),
    ("settings", "/settings"),
    ("sheet", "/sheet"),
    ("slides", "/slides"),
    ("snapshot", "/snapshot"),
    ("social", "/social"),
    ("sources", "/sources"),
    ("store", "/store"),
    ("tasks", "/tasks"),
    ("tax", "/tax"),
    ("terminal", "/terminal"),
    ("tickets", "/tickets"),
    ("timeclock", "/timeclock"),
    ("timer", "/timer"),
    ("tools", "/tools"),
    ("vibe", "/vibe"),
    ("video", "/video"),
    ("vision", "/vision"),
    ("weather", "/weather"),
    ("workspace", "/workspace"),
];

fn route_for(name: &str) -> Option<&'static str> {
    for &(id, route) in APPS {
        if id == name {
            return Some(route);
        }
    }
    None
}

fn rect_js(selector: &str) -> String {
    format!(
        "(() => {{\n      const el = document.querySelector({});\n      if (!el) return null;\n      el.scrollIntoView({{block: 'center', inline: 'center'}});\n      const rect = el.getBoundingClientRect();\n      if (!rect.width || !rect.height) return null;\n      return {{x: rect.left + rect.width / 2, y: rect.top + rect.height / 2}};\n    }})()",
        cdp::json_string_literal(selector)
    )
}

struct Audit {
    cdp_url: String,
    base: String,
    max_per_app: usize,
    settle: f64,
    results: Vec<(String, Vec<Value>)>,
    skipped: Vec<String>,
}

impl Audit {
    fn new(cdp_url: String, base: String, max_per_app: usize, settle: f64) -> Self {
        Self {
            cdp_url,
            base: base.trim_end_matches('/').to_string(),
            max_per_app,
            settle,
            results: Vec::new(),
            skipped: Vec::new(),
        }
    }

    fn audit_one(&mut self, session: &mut Session, name: &str, url: &str) {
        let mut dead: Vec<Value> = Vec::new();
        let mut probed: Vec<String> = Vec::new();
        println!("\n=== audit app {name:?} @ {url} ===");
        let outcome = (|| -> Result<(), String> {
            self.open(session, url)?;
            session.drain();
            let mut targets: Vec<Value> = session
                .evaluate(
                    &COLLECT_JS_TEMPLATE.replace("%s", &cdp::json_string_literal(CLICKABLE)),
                    false,
                )
                .ok()
                .and_then(|value| value.as_array().cloned())
                .unwrap_or_default();
            let mut position = 0usize;
            while position < targets.len() && probed.len() < self.max_per_app {
                let element = targets[position].clone();
                position += 1;
                let key = element.get("key").and_then(Value::as_str).unwrap_or("").to_string();
                if probed.iter().any(|item| item == &key) {
                    continue;
                }
                probed.push(key.clone());
                let id = element.get("id").and_then(Value::as_str).unwrap_or("").to_string();
                if let Some(result) = self.probe(session, &id, &key, url) {
                    dead.push(result);
                }
                if !current_url(session).starts_with(url) {
                    self.open(session, url)?;
                    session.drain();
                    targets = session
                        .evaluate(
                            &COLLECT_JS_TEMPLATE
                                .replace("%s", &cdp::json_string_literal(CLICKABLE)),
                            false,
                        )
                        .ok()
                        .and_then(|value| value.as_array().cloned())
                        .unwrap_or_default();
                    position = 0;
                }
            }
            Ok(())
        })();
        if let Err(error) = outcome {
            self.skipped.push(format!("{name}: page error {error}"));
        }
        self.results.push((name.to_string(), dead.clone()));
        println!("  -> {} dead button(s) out of {} probed", dead.len(), probed.len());
        for item in &dead {
            let element = item.get("element").and_then(Value::as_str).unwrap_or("");
            let hint = item.get("hint").and_then(Value::as_str).unwrap_or("");
            println!("     DEAD: {element} :: {hint}");
        }
    }

    fn open(&self, session: &mut Session, url: &str) -> Result<(), String> {
        session.call("Page.navigate", json!({"url": url}))?;
        session.wait_for("document.readyState === 'complete'", Duration::from_secs(25), Duration::from_millis(250))?;
        if self.settle.is_finite() && self.settle > 0.0 {
            thread::sleep(Duration::from_secs_f64(self.settle));
        }
        let _ = session.evaluate(GUARD_JS, false);
        Ok(())
    }

    fn probe(&self, session: &mut Session, element_id: &str, key: &str, url: &str) -> Option<Value> {
        let selector = format!("[data-gb-audit-id=\"{element_id}\"]");
        let before = session
            .evaluate(SIGNATURE_JS, false)
            .ok()
            .and_then(|value| value.as_f64())
            .unwrap_or(0.0);
        session.drain();
        let point = match session.evaluate(&rect_js(&selector), false) {
            Ok(Value::Object(map)) => map,
            Ok(_) => {
                return Some(json!({"element": key, "hint": "not visible / not actionable"}));
            }
            Err(error) => {
                return Some(json!({"element": key, "hint": format!("probe error {error}")}));
            }
        };
        let x = point.get("x").and_then(Value::as_f64).unwrap_or(0.0);
        let y = point.get("y").and_then(Value::as_f64).unwrap_or(0.0);
        let click = json!({"x": x, "y": y, "button": "left", "clickCount": 1});
        let mut moved = Map::new();
        if let Some(base) = click.as_object() {
            moved.insert("type".into(), json!("mouseMoved"));
            for (k, v) in base {
                moved.insert(k.clone(), v.clone());
            }
        }
        if session.call("Input.dispatchMouseEvent", Value::Object(moved)).is_err() {
            return Some(json!({"element": key, "hint": "probe error"}));
        }
        for kind in ["mousePressed", "mouseReleased"] {
            let mut params = Map::new();
            if let Some(base) = click.as_object() {
                params.insert("type".into(), json!(kind));
                for (k, v) in base {
                    params.insert(k.clone(), v.clone());
                }
            }
            if let Err(error) = session.call("Input.dispatchMouseEvent", Value::Object(params)) {
                return Some(json!({"element": key, "hint": format!("probe error {error}")}));
            }
        }
        thread::sleep(Duration::from_millis(700));
        let events = session.drain();
        if network_fired(&events) {
            return None;
        }
        if !current_url(session).starts_with(url) {
            return None;
        }
        let after = session
            .evaluate(SIGNATURE_JS, false)
            .ok()
            .and_then(|value| value.as_f64())
            .unwrap_or(0.0);
        if (after - before).abs() > 4.0 {
            return None;
        }
        Some(json!({"element": key, "hint": "no network request and no DOM change"}))
    }
}

fn current_url(session: &mut Session) -> String {
    match session.evaluate("location.href", false) {
        Ok(Value::String(text)) => text,
        _ => String::new(),
    }
}

fn network_fired(events: &[Value]) -> bool {
    events.iter().any(|event| {
        if event.get("method").and_then(Value::as_str) != Some("Network.requestWillBeSent") {
            return false;
        }
        let kind = event
            .get("params")
            .and_then(|params| params.get("type"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_ascii_lowercase();
        matches!(kind.as_str(), "xhr" | "fetch" | "document")
    })
}

#[derive(Default)]
struct Args {
    cdp: String,
    base: String,
    apps: Option<String>,
    max_per_app: usize,
    settle: f64,
    report: String,
}

fn parse_args(raw: &[String]) -> Result<Result<Args, i32>, String> {
    let mut args = Args {
        cdp: DEFAULT_CDP.into(),
        base: DEFAULT_BASE.into(),
        apps: None,
        max_per_app: 40,
        settle: 2.5,
        report: DEFAULT_REPORT.into(),
    };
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
            "--cdp" => args.cdp = need_value(&mut index)?,
            "--base" => args.base = need_value(&mut index)?,
            "--apps" => args.apps = Some(need_value(&mut index)?),
            "--report" => args.report = need_value(&mut index)?,
            "--max-per-app" => {
                let value = need_value(&mut index)?;
                args.max_per_app = value
                    .parse::<usize>()
                    .map_err(|_| format!("argument --max-per-app: invalid int value: {value}"))?;
            }
            "--settle" => {
                let value = need_value(&mut index)?;
                args.settle = value
                    .parse::<f64>()
                    .map_err(|_| format!("argument --settle: invalid float value: {value}"))?;
            }
            other => return Err(format!("unrecognized arguments: {other}")),
        }
        index += 1;
    }
    Ok(Ok(args))
}

pub(crate) fn run(raw: &[String]) -> i32 {
    if raw.iter().any(|arg| arg == "-h" || arg == "--help") {
        println!("usage: dead-button-audit [--cdp CDP] [--base BASE] [--apps APPS] [--max-per-app N] [--settle SECONDS] [--report REPORT]");
        return 0;
    }
    let args = match parse_args(raw) {
        Ok(Ok(args)) => args,
        Ok(Err(code)) => return code,
        Err(message) => {
            eprintln!("dead-button-audit.py: error: {message}");
            return 2;
        }
    };
    let apps: Vec<String> = match &args.apps {
        Some(value) if !value.is_empty() => value
            .split(',')
            .map(|item| item.trim().to_string())
            .filter(|item| !item.is_empty())
            .collect(),
        _ => APPS.iter().map(|&(id, _)| id.to_string()).collect(),
    };
    let mut audit = Audit::new(args.cdp.clone(), args.base.clone(), args.max_per_app, args.settle);
    let (target_id, ws_url) = match cdp::new_tab(&args.cdp, "about:blank") {
        Ok(values) => values,
        Err(error) => {
            println!("SKIP: DevTools endpoint {} unavailable ({error})", args.cdp);
            return 0;
        }
    };
    let mut session = match Session::connect(&ws_url) {
        Ok(session) => session,
        Err(error) => {
            cdp::close_tab(&args.cdp, &target_id);
            println!("SKIP: DevTools endpoint {} unavailable ({error})", args.cdp);
            return 0;
        }
    };
    for method in ["Page.enable", "Runtime.enable", "Network.enable"] {
        let _ = session.call_no_params(method);
    }
    for name in &apps {
        let Some(route) = route_for(name) else {
            audit.skipped.push(format!("unknown app {name:?}").replace('"', "'"));
            continue;
        };
        let url = format!("{}{route}", audit.base);
        audit.audit_one(&mut session, name, &url);
    }
    session.close();
    cdp::close_tab(&args.cdp, &target_id);

    let mut results = Map::new();
    for (name, items) in &audit.results {
        results.insert(name.clone(), Value::Array(items.clone()));
    }
    let report = json!({
        "results": results,
        "skipped": audit.skipped.clone(),
        "probed_apps": apps.len(),
    });
    if let Some(parent) = Path::new(&args.report).parent() {
        if !parent.as_os_str().is_empty() {
            let _ = fs::create_dir_all(parent);
        }
    }
    if let Err(error) = fs::write(
        &args.report,
        serde_json::to_string_pretty(&report).unwrap_or_else(|_| "{}".into()),
    ) {
        eprintln!("report write failed: {error}");
        return 1;
    }
    let total_dead: usize = audit.results.iter().map(|(_, items)| items.len()).sum();
    println!("\n==== SUMMARY: {total_dead} dead button(s) across {} app(s) ====", apps.len());
    if !audit.skipped.is_empty() {
        println!("Skipped:");
        for item in &audit.skipped {
            println!("  - {item}");
        }
    }
    if total_dead == 0 { 0 } else { 1 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_apps_and_network_filter_match_contract() {
        assert_eq!(route_for("xrm"), Some("/crm"));
        assert_eq!(route_for("missing"), None);
        assert!(network_fired(&[json!({
            "method": "Network.requestWillBeSent",
            "params": {"type": "Fetch"}
        })]));
        assert!(!network_fired(&[json!({
            "method": "Runtime.consoleAPICalled",
            "params": {}
        })]));
    }

    #[test]
    fn rect_js_quotes_selector() {
        let script = rect_js("[data-gb-audit-id=\"0\"]");
        assert!(script.contains("scrollIntoView"));
    }
}
