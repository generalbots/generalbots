//! Every inbound channel webhook proves its origin, or fails closed (#2142).
//! Usage: `check-webhook-auth [--list] [--self-test]`.
//! Exit codes: 0 clean, 1 violations, 2 usage error.
use regex::Regex;
use std::collections::{BTreeSet, HashMap};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};
const SCAN_DIRS: [&str; 2] = ["botserver/crates", "botserver/src"];
const ALLOWLIST: &str = "scripts/webhook_auth_allowlist.txt";
const VERIFIERS: [&str; 6] = [
    "authorize_delivery", "authorize_handshake", "verify_webhook_secret_for_bot",
    "verify_webhook_signature", "verify_challenge", "auth::authorize",
];
const NO_HTTP_HANDLER: [(&str, &str); 6] = [
    ("slack", "outbound only: provider spec, no inbound route"),
    ("discord", "outbound only: no inbound route"),
    ("facebook", "anonymous path declared, no handler registered"),
    ("email-inbound", "IMAP poller, not an HTTP delivery"),
    ("sms-twilio", "payload parser only, no HTTP route"),
    ("generic", "no generic inbound receiver"),
];
#[derive(Clone, Debug)]
struct Webhook { channel: String, crate_name: String, routes: Vec<String> }
fn webhook(channel: &str, crate_name: &str, routes: &[&str]) -> Webhook {
    Webhook {
        channel: channel.to_string(),
        crate_name: crate_name.to_string(),
        routes: routes.iter().map(|r| r.to_string()).collect(),
    }
}
fn inventory() -> Vec<Webhook> {
    vec![
        webhook("telegram", "bottelegram", &["/webhook/telegram", "/webhook/telegram/:bot_name"]),
        webhook("whatsapp", "botwhatsapp", &["/api/whatsapp/webhook"]),
        webhook("msteams", "botmsteams", &["/api/msteams/messages"]),
        webhook("instagram", "botinstagram", &["/api/instagram/webhook"]),
        webhook("stripe-billing", "botcloud", &["/api/billing/webhook"]),
    ]
}
struct Violation { rule: String, path: String, line: usize, message: String }
impl Violation {
    fn new(rule: &str, path: &str, line: usize, message: String) -> Self {
        Self { rule: rule.to_string(), path: path.to_string(), line, message }
    }
    fn render(&self) -> String {
        format!("{}:{}: {}: {}", self.path, self.line, self.rule, self.message)
    }
}
struct Route { path: String, file: String, line: usize, handlers: Vec<String> }
struct Patterns {
    inbound: Vec<Regex>, verifier_fn: Regex, empty_accept: Regex, route_methods: Regex,
    retired_handler: Regex, literals: Regex, const_paths: Regex, const_name: Regex,
    route_call: Regex, fn_start: Regex, fn_name: Regex, double_literal: Regex,
}
impl Patterns {
    fn new() -> Result<Self, regex::Error> {
        Ok(Self {
            inbound: vec![
                Regex::new(r"^/webhook(?:/|$)")?,
                Regex::new(r"^/api/(?:[a-z0-9_-]+/)*webhook(?:/|$)")?,
                Regex::new(r"^/api/msteams/messages$")?,
            ],
            verifier_fn: Regex::new(r"^(?:authorize|verify|secret_matches|signature_gate)")?,
            empty_accept: Regex::new(r"is_empty\(\)\s*\{\s*return\s+(?:true|DeliveryAuth::Verified|WebhookGate::Allowed|Ok\(\(\)\))")?,
            route_methods: Regex::new(r"\b(?:get|post|put|patch|delete|any)\(\s*([A-Za-z0-9_:]+)")?,
            retired_handler: Regex::new(r"\bgone_handler!\s*\(\s*([A-Za-z0-9_]+)\s*,")?,
            literals: Regex::new(r#""(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*'"#)?,
            const_paths: Regex::new(r#"const\s+([A-Z][A-Z0-9_]*)\s*:\s*&str\s*=\s*"([^"]*)""#)?,
            const_name: Regex::new(r"^[A-Z][A-Z0-9_]*$")?,
            route_call: Regex::new(r"\.route\s*\(")?,
            fn_start: Regex::new(r"(?m)^(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+")?,
            fn_name: Regex::new(r"^(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+([A-Za-z0-9_]+)")?,
            double_literal: Regex::new(r#""((?:[^"\\]|\\.)*)""#)?,
        })
    }
}
type Bodies = Vec<(String, String)>;
fn bget<'a>(bodies: &'a Bodies, name: &str) -> Option<&'a str> {
    bodies.iter().find(|(key, _)| key.as_str() == name).map(|(_, body)| body.as_str())
}
fn bhas(bodies: &Bodies, name: &str) -> bool { bodies.iter().any(|(key, _)| key.as_str() == name) }
fn bset(bodies: &mut Bodies, name: String, body: String) {
    if let Some(entry) = bodies.iter_mut().find(|(key, _)| *key == name) { entry.1 = body; }
    else { bodies.push((name, body)); }
}
fn collect_rs(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() { collect_rs(&path, out); }
        else if path.extension().and_then(|ext| ext.to_str()) == Some("rs") { out.push(path); }
    }
}
fn sorted_rs(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    if dir.is_dir() { collect_rs(dir, &mut files); files.sort(); }
    files
}
fn rust_files(root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for scan in SCAN_DIRS {
        let dir = root.join(scan);
        if dir.is_dir() { files.extend(sorted_rs(&dir)); }
    }
    files
}
fn route_calls(text: &str, patterns: &Patterns) -> Vec<(usize, String)> {
    let mut calls = Vec::new();
    for found in patterns.route_call.find_iter(text) {
        let start = found.end();
        let bytes = text.as_bytes();
        let mut depth = 1usize;
        let mut index = start;
        while index < bytes.len() && depth > 0 {
            match bytes[index] { b'(' => depth += 1, b')' => depth -= 1, _ => {} }
            index += 1;
        }
        if index > start {
            let end = index - 1;
            calls.push((found.start(), text.get(start..end).unwrap_or("").to_string()));
        } else { calls.push((found.start(), String::new())); }
    }
    calls
}
fn const_paths(root: &Path, patterns: &Patterns) -> HashMap<String, String> {
    let mut consts = HashMap::new();
    for path in rust_files(root) {
        let Ok(text) = fs::read_to_string(&path) else { continue };
        for caps in patterns.const_paths.captures_iter(&text) {
            if let (Some(name), Some(value)) = (caps.get(1), caps.get(2)) {
                consts.insert(name.as_str().to_string(), value.as_str().to_string());
            }
        }
    }
    consts
}
fn discover_routes(root: &Path, patterns: &Patterns) -> Vec<Route> {
    let consts = const_paths(root, patterns);
    let mut routes = Vec::new();
    for path in rust_files(root) {
        let Ok(text) = fs::read_to_string(&path) else { continue };
        if !text.contains(".route(") { continue; }
        let Ok(rel) = path.strip_prefix(root) else { continue };
        let rel = rel.to_string_lossy().replace('\\', "/");
        for (offset, call) in route_calls(&text, patterns) {
            let (head, tail) = call.split_once(',').unwrap_or((call.as_str(), ""));
            let head = head.trim();
            let route_path = if let Some(caps) = patterns.double_literal.captures(head) {
                caps.get(1).map(|m| m.as_str().to_string()).unwrap_or_default()
            } else if patterns.const_name.is_match(head) {
                consts.get(head).cloned().unwrap_or_default()
            } else { continue };
            if route_path.is_empty() || !patterns.inbound.iter().any(|p| p.is_match(&route_path)) { continue; }
            let line = text.get(..offset).unwrap_or("").matches('\n').count() + 1;
            let stripped = patterns.literals.replace_all(tail, " ");
            let handlers = patterns.route_methods.captures_iter(&stripped)
                .filter_map(|caps| caps.get(1).map(|m| m.as_str().to_string())).collect();
            routes.push(Route { path: route_path, file: rel.clone(), line, handlers });
        }
    }
    routes
}
fn function_bodies_from_text(text: &str, patterns: &Patterns) -> Bodies {
    let starts: Vec<usize> = patterns.fn_start.find_iter(text).map(|m| m.start()).collect();
    let mut bodies = Bodies::new();
    for (index, start) in starts.iter().enumerate() {
        let Some(suffix) = text.get(*start..) else { continue };
        let Some(caps) = patterns.fn_name.captures(suffix) else { continue };
        let Some(name) = caps.get(1) else { continue };
        let end = starts.get(index + 1).copied().unwrap_or(text.len());
        if let Some(body) = text.get(*start..end) { bset(&mut bodies, name.as_str().to_string(), body.to_string()); }
    }
    bodies
}
fn crate_dir(rel_file: &str) -> String {
    let parts: Vec<&str> = rel_file.split('/').collect();
    if let Some(index) = parts.iter().position(|part| *part == "crates") {
        parts.iter().take(index + 2).cloned().collect::<Vec<_>>().join("/")
    } else { parts.iter().take(2).cloned().collect::<Vec<_>>().join("/") }
}
fn has_verifier(body: &str, bodies: &Bodies, depth: usize) -> bool {
    if VERIFIERS.iter().any(|token| body.contains(token)) { return true; }
    if depth >= 2 { return false; }
    for (name, called_body) in bodies.iter() {
        let pattern = format!(r"\b{}\s*\(", regex::escape(name.as_str()));
        if let Ok(re) = Regex::new(&pattern) {
            if re.is_match(body) && has_verifier(called_body.as_str(), bodies, depth + 1) { return true; }
        }
    }
    false
}
fn load_allowlist(path: &Path) -> Vec<String> {
    let mut entries: Vec<String> = Vec::new();
    let Ok(text) = fs::read_to_string(path) else { return entries };
    for raw in text.lines() {
        let key = raw.split_once('#').map(|(head, _)| head).unwrap_or(raw).trim();
        if !key.is_empty() && !entries.iter().any(|entry| entry.as_str() == key) { entries.push(key.to_string()); }
    }
    entries
}
fn py_list(items: &[String]) -> String {
    let parts: Vec<String> = items.iter()
        .map(|item| format!("'{}'", item.replace('\\', "\\\\").replace('\'', "\\'"))).collect();
    format!("[{}]", parts.join(", "))
}
fn scan(root: &Path, allowlist_path: &Path, items: &[Webhook], patterns: &Patterns) -> (Vec<Violation>, Vec<Route>) {
    let routes = discover_routes(root, patterns);
    let allowlist = load_allowlist(&root.join(allowlist_path));
    let mut violations = Vec::new();
    let mut used_allowlist: BTreeSet<String> = BTreeSet::new();
    let mut body_cache: HashMap<String, Bodies> = HashMap::new();
    let mut retired_cache: HashMap<String, BTreeSet<String>> = HashMap::new();
    let known_routes: BTreeSet<&str> = items.iter().flat_map(|i| i.routes.iter().map(String::as_str)).collect();
    let discovered: BTreeSet<&str> = routes.iter().map(|r| r.path.as_str()).collect();
    for route in &routes {
        let crate_rel = crate_dir(&route.file);
        let crate_path = root.join(&crate_rel);
        let key = crate_path.to_string_lossy().to_string();
        let bodies = body_cache.entry(key.clone()).or_default();
        let retired = retired_cache.entry(key).or_default();
        if bodies.is_empty() && retired.is_empty() {
            for source in sorted_rs(&crate_path) {
                let Ok(text) = fs::read_to_string(&source) else { continue };
                for (name, body) in function_bodies_from_text(&text, patterns).iter() {
                    bset(bodies, name.to_string(), body.to_string());
                }
                for caps in patterns.retired_handler.captures_iter(&text) {
                    if let Some(name) = caps.get(1) { retired.insert(name.as_str().to_string()); }
                }
            }
        }
        let names: Vec<&str> = route.handlers.iter().map(|h| h.split("::").last().unwrap_or("")).collect();
        let all_retired = !names.is_empty() && names.iter().all(|n| retired.contains(*n) && !bhas(bodies, n));
        if !known_routes.contains(route.path.as_str()) && !all_retired {
            violations.push(Violation::new("unclassified", &route.file, route.line,
                format!("inbound route {} is not in INVENTORY — add it with its verifier", route.path)));
        }
        for (handler, name) in route.handlers.iter().zip(names.iter()) {
            let Some(body) = bget(bodies, name) else {
                if retired.contains(*name) { continue; }
                violations.push(Violation::new("unknown-handler", &route.file, route.line,
                    format!("{} -> {}() not found in {}", route.path, handler, crate_rel)));
                continue;
            };
            if has_verifier(body, bodies, 0) { continue; }
            if allowlist.iter().any(|entry| entry == &route.path) {
                used_allowlist.insert(route.path.clone());
                continue;
            }
            violations.push(Violation::new("unverified", &route.file, route.line,
                format!("{} -> {}() never calls a verifier ({})", route.path, handler, VERIFIERS.join(", "))));
        }
    }
    for item in items {
        let missing: Vec<String> = item.routes.iter().filter(|r| !discovered.contains(r.as_str())).cloned().collect();
        if !missing.is_empty() {
            violations.push(Violation::new("stale-inventory", "scripts/check_webhook_auth.py", 1,
                format!("{}: route(s) {} no longer registered", item.channel, py_list(&missing))));
        }
    }
    for path in rust_files(root) {
        let Ok(text) = fs::read_to_string(&path) else { continue };
        if !VERIFIERS.iter().any(|token| text.contains(token)) { continue; }
        let Ok(rel) = path.strip_prefix(root) else { continue };
        let rel = rel.to_string_lossy().replace('\\', "/");
        for (name, body) in function_bodies_from_text(&text, patterns).iter() {
            if !patterns.verifier_fn.is_match(name) { continue; }
            for found in patterns.empty_accept.find_iter(body) {
                let base = text.find(body.as_str()).unwrap_or(0);
                let prefix = text.get(..(base + found.start()).min(text.len())).unwrap_or("");
                let line = prefix.matches('\n').count() + 1;
                violations.push(Violation::new("empty-accept", &rel, line,
                    format!("{}() accepts the request when the secret is empty", name)));
            }
        }
    }
    for key in &allowlist {
        if !used_allowlist.contains(key) {
            violations.push(Violation::new("stale-allowlist", &allowlist_path.to_string_lossy(), 1,
                format!("'{key}' no longer suppresses a violation — remove it (shrink-only)")));
        }
    }
    (violations, routes)
}
fn render_matrix(items: &[Webhook]) -> String {
    let mut lines = vec!["| Channel | Inbound route | Gate |".to_string(), "|---|---|---|".to_string()];
    for item in items {
        lines.push(format!("| {} | {} | `{}` |", item.channel, item.routes.join(", "), item.crate_name));
    }
    for (channel, note) in NO_HTTP_HANDLER {
        lines.push(format!("| {channel} | — ({note}) | n/a |"));
    }
    lines.join("\n")
}
fn rule_set(violations: &[Violation]) -> BTreeSet<&str> {
    violations.iter().map(|v| v.rule.as_str()).collect()
}
fn self_test(patterns: &Patterns) -> Result<bool, Box<dyn std::error::Error>> {
    let mut failures: Vec<String> = Vec::new();
    macro_rules! fail_if { ($cond:expr, $msg:expr) => { if $cond { failures.push($msg.to_string()); } }; }
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let root = env::temp_dir().join(format!("webhook-auth-selftest-{}-{stamp}", std::process::id()));
    let result = (|| -> Result<(), Box<dyn std::error::Error>> {
        let crate_dir = root.join("botserver/crates/botdemo/src");
        fs::create_dir_all(&crate_dir)?;
        fs::write(crate_dir.join("webhook.rs"), concat!(
            "pub fn configure() {\n    Router::new()\n",
            "        .route(\"/webhook/demo\", post(handle_demo))\n",
            "        .route(\"/webhook/open\", post(handle_open))\n",
            "        .route(\"/webhook/new\", post(handle_new))\n}\n",
            "async fn handle_demo() { authorize_delivery(\"s\", None); }\n",
            "async fn handle_open() { /* no gate */ }\n",
            "async fn handle_new() { authorize_delivery(\"s\", None); }\n"))?;
        fs::write(crate_dir.join("bad.rs"), concat!(
            "pub fn authorize_delivery(secret: &str) -> bool {\n",
            "    if secret.is_empty() {\n        return true;\n    }\n    false\n}\n"))?;
        let allowlist = root.join("allowlist.txt");
        fs::write(&allowlist, "/webhook/open # demo: authenticated elsewhere\n")?;
        let demo = vec![webhook("demo", "botdemo", &["/webhook/demo", "/webhook/open", "/webhook/new"])];
        let (violations, _) = scan(&root, Path::new("allowlist.txt"), &demo, patterns);
        let rules = rule_set(&violations);
        fail_if!(!rules.contains("empty-accept"), "an empty-secret accept branch was not detected");
        fail_if!(rules.contains("unverified"), "the allowlisted handler was reported");
        fail_if!(rules.contains("unclassified"), "an inventory route was reported as unclassified");
        let _ = fs::remove_file(&allowlist);
        let (violations, _) = scan(&root, Path::new("allowlist.txt"), &demo, patterns);
        fail_if!(!rule_set(&violations).contains("unverified"), "an unverified handler was not detected");
        fs::write(&allowlist, "/webhook/gone # stale\n")?;
        let (violations, _) = scan(&root, Path::new("allowlist.txt"), &demo, patterns);
        fail_if!(!rule_set(&violations).contains("stale-allowlist"), "a stale allowlist entry was not detected");
        fs::write(crate_dir.join("gone.rs"), concat!(
            "macro_rules! gone_handler { ($name:ident, $to:literal) => {\n    async fn $name() {}\n} }\n",
            "gone_handler!(old_delivery, \"/api/new\");\n",
            "pub fn configure() { Router::new()\n    .route(\"/webhook/gone\", post(old_delivery))\n}\n"))?;
        let gone_inventory = vec![webhook("demo", "botdemo",
            &["/webhook/demo", "/webhook/open", "/webhook/new", "/webhook/gone"])];
        fs::write(&allowlist, "/webhook/open # demo: authenticated elsewhere\n")?;
        let (gone_violations, _) = scan(&root, Path::new("allowlist.txt"), &gone_inventory, patterns);
        let gone_rules = rule_set(&gone_violations);
        fail_if!(gone_rules.contains("unknown-handler"), "a gone_handler! route was reported as an unknown handler");
        fail_if!(gone_rules.contains("unverified"), "a gone_handler! route was reported as unverified");
        let (retired_violations, _) = scan(&root, Path::new("allowlist.txt"), &demo, patterns);
        let retired_rules = rule_set(&retired_violations);
        fail_if!(retired_rules.contains("unclassified") || retired_rules.contains("unknown-handler"),
            "a retired gone_handler! route was reported without an entry");
        fail_if!(retired_rules.contains("stale-inventory"),
            "a retired route without an entry was reported as stale inventory");
        let partial = vec![webhook("demo", "botdemo", &["/webhook/demo", "/webhook/open"])];
        let (violations, _) = scan(&root, Path::new("allowlist.txt"), &partial, patterns);
        let partial_rules = rule_set(&violations);
        fail_if!(!partial_rules.contains("unclassified"), "a route missing from INVENTORY was not detected");
        fail_if!(partial_rules.contains("stale-inventory"), "a registered route was reported as stale inventory");
        Ok(())
    })();
    let _ = fs::remove_dir_all(&root);
    result?;
    if failures.is_empty() {
        println!("self-test: ok");
        Ok(true)
    } else {
        for failure in failures { eprintln!("self-test FAILED: {failure}"); }
        Ok(false)
    }
}
fn usage() -> &'static str { "usage: check-webhook-auth [-h] [--list] [--self-test]\n" }
fn run() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let raw_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let args: Vec<String> = env::args().skip(1).collect();
    let mut want_list = false;
    let mut want_self_test = false;
    for arg in &args {
        match arg.as_str() {
            "--list" => want_list = true,
            "--self-test" => want_self_test = true,
            "-h" | "--help" => {
                print!("{}", usage());
                println!();
                println!("Every inbound channel webhook proves its origin, or fails closed (#2142).");
                println!();
                println!("options:");
                println!("  -h, --help   show this help message and exit");
                println!("  --list       print the channel matrix");
                println!("  --self-test  prove the rules fire");
                return Ok(ExitCode::SUCCESS);
            }
            other => {
                eprint!("{}", usage());
                eprintln!("check-webhook-auth: error: unrecognized arguments: {other}");
                return Ok(ExitCode::from(2));
            }
        }
    }
    let patterns = Patterns::new()?;
    if want_self_test {
        return Ok(if self_test(&patterns)? { ExitCode::SUCCESS } else { ExitCode::FAILURE });
    }
    if want_list {
        println!("{}", render_matrix(&inventory()));
        return Ok(ExitCode::SUCCESS);
    }
    let root = fs::canonicalize(&raw_root).unwrap_or(raw_root);
    let items = inventory();
    let (violations, routes) = scan(&root, Path::new(ALLOWLIST), &items, &patterns);
    if !violations.is_empty() {
        for violation in &violations { eprintln!("{}", violation.render()); }
        eprintln!("RESULT: FAILED ({} violation(s))", violations.len());
        return Ok(ExitCode::FAILURE);
    }
    println!("RESULT: ok ({} inbound route(s), all verified)", routes.len());
    Ok(ExitCode::SUCCESS)
}
fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => { eprintln!("check-webhook-auth: {error}"); ExitCode::FAILURE }
    }
}
