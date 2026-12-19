//! Port of scripts/check_security_directives.py and security_directives_surface.py.
//! Verifies the IMP-08 (CSRF) and IMP-07 (rate limiting) security directives.

use regex::Regex;
use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::error::Error;
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

const MAIN_LAYERS: &str = "botserver/src/main_module/server/server_layers.rs";
const MAIN_BOOT: &str = "botserver/src/main_module/server/run_axum_server.rs";
const WS_SESSION: &str = "botserver/src/core/bot/ws/session.rs";
const WS_LIMITER: &str = "botserver/src/core/bot/ws/session/message_limit.rs";
const EXEMPTIONS: &str = "scripts/security_directives_exemptions.toml";
const MAIN_SERVE: &str = "botserver/src/main_module/listen_impl.rs";
const USAGE: &str = "usage: check-security-directives [--root ROOT] [--check] [--self-test]";

const COMBINATORS: [&str; 20] = [
    "new", "with_state", "layer", "route", "nest", "nest_service", "merge",
    "fallback", "into_make_service", "into_make_service_with_connect_info",
    "await", "get", "post", "put", "patch", "delete", "head", "options", "any", "on",
];

struct Rx {
    route_call: Regex,
    route_path: Regex,
    method_in_block: Regex,
    serve_call: Regex,
    ident: Regex,
    called: Regex,
    let_re: Regex,
    fn_def: Regex,
    wrap_recv: Regex,
    wrap_arg: Regex,
    ws_quota: Regex,
}

impl Rx {
    fn new() -> Result<Self, regex::Error> {
        Ok(Self {
            route_call: Regex::new(r"\.route\s*\(")?,
            route_path: Regex::new(r#"\s*"((?:[^"\\]|\\.)*)""#)?,
            method_in_block: Regex::new(r"\b(?:post|put|patch|delete)\s*\(")?,
            serve_call: Regex::new(r"axum::serve\s*\(\s*[^,]+,\s*([^,)]+)")?,
            ident: Regex::new(r"[A-Za-z_][A-Za-z0-9_]*")?,
            called: Regex::new(r"([A-Za-z_][A-Za-z0-9_]*)\s*\(")?,
            let_re: Regex::new(r"(?s)let\s+(?:mut\s+)?([A-Za-z_][A-Za-z0-9_]*)\s*=\s*(.+?);")?,
            fn_def: Regex::new(r"\bfn\s+([A-Za-z_][A-Za-z0-9_]*)")?,
            wrap_recv: Regex::new(r"^\s*([A-Za-z_][A-Za-z0-9_]*)\s*\.")?,
            wrap_arg: Regex::new(r"[A-Za-z_][A-Za-z0-9_:]*\s*\(\s*([A-Za-z_][A-Za-z0-9_]*)\s*[,)]")?,
            ws_quota: Regex::new(r"MESSAGES_PER_SECOND:\s*u32\s*=\s*10\b")?,
        })
    }
}

#[derive(Clone)]
struct Exemption {
    file: String,
    directive: String,
    reason: String,
    evidence: String,
    routes: Vec<String>,
}

type DefIndex = Rc<BTreeMap<String, Vec<PathBuf>>>;
type DefCache = BTreeMap<String, DefIndex>;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn resolve_path(path: &Path) -> PathBuf {
    if let Ok(canonical) = fs::canonicalize(path) {
        return canonical;
    }
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        match env::current_dir() {
            Ok(cwd) => cwd.join(path),
            Err(_) => path.to_path_buf(),
        }
    };
    let mut normalized = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            other => normalized.push(other.as_os_str()),
        }
    }
    if normalized.as_os_str().is_empty() { absolute } else { normalized }
}

fn read_lossy(path: &Path) -> io::Result<String> {
    let bytes = fs::read(path)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn read_rel(root: &Path, relative: &str) -> io::Result<String> {
    read_lossy(&root.join(relative))
}

fn relative_posix(path: &Path, root: &Path) -> String {
    match path.strip_prefix(root) {
        Ok(rel) => rel.to_string_lossy().replace('\\', "/"),
        Err(_) => path.to_string_lossy().replace('\\', "/"),
    }
}

fn is_rs_file(path: &Path) -> bool {
    matches!(path.extension(), Some(ext) if ext == OsStr::new("rs"))
}

fn is_routes_rs(path: &Path) -> bool {
    let name = match path.file_name().and_then(|name| name.to_str()) {
        Some(name) => name,
        None => return false,
    };
    name.ends_with(".rs") && name.contains("routes")
}

fn collect_files(dir: &Path, pred: fn(&Path) -> bool, out: &mut Vec<PathBuf>) -> io::Result<()> {
    let mut entries: Vec<PathBuf> = Vec::new();
    for entry in fs::read_dir(dir)? {
        entries.push(entry?.path());
    }
    entries.sort_by(|a, b| a.to_string_lossy().cmp(&b.to_string_lossy()));
    for path in entries {
        let file_type = fs::symlink_metadata(&path)?.file_type();
        if file_type.is_dir() {
            collect_files(&path, pred, out)?;
        } else if file_type.is_file() && pred(&path) {
            out.push(path);
        }
    }
    Ok(())
}

fn sorted_paths(paths: &mut Vec<PathBuf>) {
    paths.sort_by(|a, b| a.to_string_lossy().cmp(&b.to_string_lossy()));
}

fn route_surface(root: &Path) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    let main = root.join("botserver/src/main_module");
    if main.is_dir() {
        let mut found = Vec::new();
        collect_files(&main, is_rs_file, &mut found)?;
        sorted_paths(&mut found);
        files.extend(found);
    }
    let crates = root.join("botserver/crates");
    if crates.is_dir() {
        let mut crate_dirs = Vec::new();
        for entry in fs::read_dir(&crates)? {
            crate_dirs.push(entry?.path());
        }
        sorted_paths(&mut crate_dirs);
        for crate_dir in crate_dirs {
            let src = crate_dir.join("src");
            if src.is_dir() {
                let mut found = Vec::new();
                collect_files(&src, is_routes_rs, &mut found)?;
                sorted_paths(&mut found);
                files.extend(found);
            }
        }
    }
    Ok(files)
}

fn rust_files(root: &Path) -> io::Result<Vec<PathBuf>> {
    let base = root.join("botserver");
    if !base.is_dir() {
        return Ok(Vec::new());
    }
    let mut all = Vec::new();
    collect_files(&base, is_rs_file, &mut all)?;
    sorted_paths(&mut all);
    let mut files = Vec::new();
    for path in all {
        if path.components().any(|part| part.as_os_str() == OsStr::new("target")) {
            continue;
        }
        let relative = relative_posix(&path, root);
        let name = match path.file_name().and_then(|name| name.to_str()) {
            Some(name) => name,
            None => "",
        };
        if relative.contains("/tests/") || name == "tests.rs" || name.ends_with("_tests.rs") {
            continue;
        }
        files.push(path);
    }
    Ok(files)
}

fn code_before_tests(text: &str) -> &str {
    match text.find("#[cfg(test)]") {
        Some(index) => match text.get(..index) {
            Some(prefix) => prefix,
            None => text,
        },
        None => text,
    }
}

fn balanced_block_chars(chars: &[char], start: usize) -> String {
    let mut depth = 1usize;
    let mut index = start;
    let mut in_string = false;
    while index < chars.len() && depth > 0 {
        let ch = chars[index];
        if in_string {
            if ch == '\\' {
                index = index.saturating_add(2);
                continue;
            }
            if ch == '"' {
                in_string = false;
            }
        } else if ch == '"' {
            in_string = true;
        } else if ch == '(' {
            depth += 1;
        } else if ch == ')' {
            depth -= 1;
        }
        index += 1;
    }
    let end = index.min(chars.len());
    match chars.get(start..end) {
        Some(slice) => slice.iter().map(|ch| *ch).collect(),
        None => String::new(),
    }
}

fn char_index(text: &str, byte: usize) -> usize {
    match text.get(..byte) {
        Some(prefix) => prefix.chars().count(),
        None => 0,
    }
}

fn line_of(text: &str, char_pos: usize) -> usize {
    text.chars().take(char_pos).filter(|&ch| ch == '\n').count() + 1
}

fn state_changing_routes(text: &str, rx: &Rx) -> Vec<(String, usize)> {
    let chars: Vec<char> = text.chars().collect();
    let mut found = Vec::new();
    for call in rx.route_call.find_iter(text) {
        let tail = match text.get(call.end()..) {
            Some(tail) => tail,
            None => continue,
        };
        let captures = match rx.route_path.captures(tail) {
            Some(captures) => captures,
            None => continue,
        };
        let whole = match captures.get(0) {
            Some(whole) if whole.start() == 0 => whole,
            _ => continue,
        };
        let path = match captures.get(1) {
            Some(path) => path.as_str().to_string(),
            None => continue,
        };
        let block_start = char_index(text, call.end() + whole.end());
        let block = balanced_block_chars(&chars, block_start);
        if rx.method_in_block.is_match(&block) {
            found.push((path, line_of(text, char_index(text, call.start()))));
        }
    }
    found
}

fn definition_index(root: &Path, rx: &Rx, cache: &mut DefCache) -> Result<DefIndex, Box<dyn Error>> {
    let key = root.to_string_lossy().into_owned();
    if let Some(cached) = cache.get(&key) {
        return Ok(Rc::clone(cached));
    }
    let mut index: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
    for path in rust_files(root)? {
        let text = read_lossy(&path)?;
        for capture in rx.fn_def.captures_iter(code_before_tests(&text)) {
            if let Some(name) = capture.get(1) {
                index.entry(name.as_str().to_string()).or_default().push(path.clone());
            }
        }
    }
    let shared = Rc::new(index);
    cache.insert(key, Rc::clone(&shared));
    Ok(shared)
}

fn binding_before<'a>(
    text: &'a str,
    name: &str,
    limit: usize,
    let_re: &Regex,
) -> Option<(usize, &'a str)> {
    let slice = text.get(..limit)?;
    let mut found = None;
    for capture in let_re.captures_iter(slice) {
        let is_name = match capture.get(1) {
            Some(found_name) => found_name.as_str() == name,
            None => false,
        };
        if !is_name {
            continue;
        }
        if let (Some(whole), Some(value)) = (capture.get(0), capture.get(2)) {
            found = Some((whole.start(), value.as_str()));
        }
    }
    found
}

fn wrapped_identifier(expr: &str, rx: &Rx) -> Option<String> {
    if let Some(receiver) = rx
        .wrap_recv
        .captures(expr)
        .and_then(|capture| capture.get(1).map(|found| found.as_str().to_string()))
    {
        return Some(receiver);
    }
    rx.wrap_arg
        .captures(expr)
        .and_then(|capture| capture.get(1).map(|argument| argument.as_str().to_string()))
}

struct RouterCollector<'a> {
    root: &'a Path,
    rx: &'a Rx,
    surface: &'a BTreeSet<PathBuf>,
    cache: &'a mut DefCache,
    out: BTreeSet<PathBuf>,
}

impl RouterCollector<'_> {
    fn walk(
        &mut self,
        text: &str,
        expr: &str,
        limit: usize,
        depth: usize,
    ) -> Result<(), Box<dyn Error>> {
        if depth > 6 {
            return Ok(());
        }
        let mut first_call = None;
        for capture in self.rx.called.captures_iter(expr) {
            if let Some(name) = capture.get(1) {
                let name = name.as_str();
                if !COMBINATORS.contains(&name) {
                    first_call = Some(name.to_string());
                    break;
                }
            }
        }
        if let Some(name) = first_call {
            let index = definition_index(self.root, self.rx, self.cache)?;
            if let Some(paths) = index.get(&name) {
                for path in paths {
                    if self.surface.contains(&resolve_path(path)) {
                        self.out.insert(path.clone());
                    }
                }
            }
        }
        let wrapped = match wrapped_identifier(expr, self.rx) {
            Some(value) => value,
            None => return Ok(()),
        };
        let (binding_start, binding_expr) = match binding_before(text, &wrapped, limit, &self.rx.let_re) {
            Some(value) => value,
            None => return Ok(()),
        };
        self.walk(text, binding_expr, binding_start, depth + 1)
    }
}

fn standalone_router_files(root: &Path, rx: &Rx, cache: &mut DefCache) -> Result<BTreeSet<PathBuf>, Box<dyn Error>> {
    let surface: BTreeSet<PathBuf> = route_surface(root)?
        .iter()
        .map(|path| resolve_path(path))
        .collect();
    let main = resolve_path(&root.join(MAIN_SERVE));
    let mut collector = RouterCollector {
        root,
        rx,
        surface: &surface,
        cache,
        out: BTreeSet::new(),
    };
    for path in rust_files(root)? {
        let raw = read_lossy(&path)?;
        let text = code_before_tests(&raw);
        if !text.contains("axum::serve(") {
            continue;
        }
        for call in rx.serve_call.captures_iter(text) {
            let argument = match call.get(1) {
                Some(value) => value,
                None => continue,
            };
            let served_text = argument.as_str().trim();
            let served_match = match rx.ident.find(served_text) {
                Some(found) if found.start() == 0 => found,
                _ => continue,
            };
            let call_start = match call.get(0) {
                Some(whole) => whole.start(),
                None => continue,
            };
            let binding = match binding_before(text, served_match.as_str(), call_start, &rx.let_re) {
                Some(value) => value,
                None => continue,
            };
            if binding.1.contains("apply_middleware(") {
                continue;
            }
            collector.walk(text, binding.1, binding.0, 0)?;
        }
    }
    let mut standalone = BTreeSet::new();
    for item in collector.out {
        if resolve_path(&item) != main {
            standalone.insert(item);
        }
    }
    Ok(standalone)
}

fn load_exemptions(root: &Path, errors: &mut Vec<String>) -> Result<(Vec<Exemption>, i64), Box<dyn Error>> {
    let path = root.join(EXEMPTIONS);
    if !path.is_file() {
        return Ok((Vec::new(), 0));
    }
    let text = read_lossy(&path)?;
    let data: toml::Value = match toml::from_str::<toml::Value>(&text) {
        Ok(value) => value,
        Err(error) => {
            errors.push(format!("{EXEMPTIONS}: not valid TOML: {error}"));
            return Ok((Vec::new(), 0));
        }
    };
    let entries: Vec<&toml::Value> = match data.get("exemption").and_then(toml::Value::as_array) {
        Some(list) => list.iter().collect(),
        None => Vec::new(),
    };
    let mut exemptions = Vec::new();
    for entry in entries {
        let field = |key: &str| -> String {
            match entry.get(key).and_then(toml::Value::as_str) {
                Some(value) => value.to_string(),
                None => String::new(),
            }
        };
        let routes: Vec<String> = match entry.get("routes").and_then(toml::Value::as_array) {
            Some(list) => list
                .iter()
                .filter_map(|value| value.as_str().map(str::to_string))
                .collect(),
            None => Vec::new(),
        };
        exemptions.push(Exemption {
            file: field("file"),
            directive: field("directive"),
            reason: field("reason"),
            evidence: field("evidence"),
            routes,
        });
    }
    let default_max = exemptions.len() as i64;
    let max_entries = match data.get("max_entries").and_then(toml::Value::as_integer) {
        Some(value) => value,
        None => default_max,
    };
    Ok((exemptions, max_entries))
}

fn check_main_layers(root: &Path, errors: &mut Vec<String>) -> Result<(), Box<dyn Error>> {
    let layers = read_rel(root, MAIN_LAYERS)?;
    if !layers.contains("csrf_middleware(") {
        errors.push(format!(
            "{MAIN_LAYERS}: the CSRF middleware is not installed; every route merged into the main app is then reachable without a token (IMP-08)"
        ));
    }
    for (marker, why) in [
        ("auth_rate_limit_middleware", "the general/auth HTTP limiter"),
        ("rate_limit_extension", "the shared limiter state"),
    ] {
        if !layers.contains(marker) {
            errors.push(format!("{MAIN_LAYERS}: {why} is not installed ({marker}, IMP-07)"));
        }
    }
    let boot = read_rel(root, MAIN_BOOT)?;
    if !boot.contains("apply_middleware(") {
        errors.push(format!("{MAIN_BOOT}: the served router is not passed through apply_middleware"));
    }
    if !boot.contains("create_rate_limit_layer(") {
        errors.push(format!("{MAIN_BOOT}: the rate limiter is never constructed (IMP-07)"));
    }
    if !boot.contains("HttpRateLimitConfig::api()") {
        errors.push(format!(
            "{MAIN_BOOT}: the API limiter preset is not used; the general and per-client quotas then come from an undocumented config (IMP-07)"
        ));
    }
    Ok(())
}

fn check_ws_limit(root: &Path, errors: &mut Vec<String>, rx: &Rx) -> Result<(), Box<dyn Error>> {
    if !root.join(WS_LIMITER).is_file() {
        errors.push(format!("{WS_LIMITER}: the WebSocket message limiter module is missing (IMP-07)"));
        return Ok(());
    }
    let module = read_rel(root, WS_LIMITER)?;
    if !rx.ws_quota.is_match(&module) {
        errors.push(format!("{WS_LIMITER}: the documented 10 messages/second quota is not declared"));
    }
    let session = read_rel(root, WS_SESSION)?;
    for marker in ["MessageLimiter::new()", ".allow()"] {
        if !session.contains(marker) {
            errors.push(format!(
                "{WS_SESSION}: the WebSocket message rate limit is not wired ({marker}); one socket can drive unbounded LLM turns (IMP-07)"
            ));
        }
    }
    Ok(())
}

fn check_route_coverage(
    root: &Path,
    errors: &mut Vec<String>,
    rx: &Rx,
    cache: &mut DefCache,
) -> Result<usize, Box<dyn Error>> {
    let (exemptions, _) = load_exemptions(root, errors)?;
    let exempted: BTreeSet<String> = exemptions
        .iter()
        .filter(|entry| entry.directive == "csrf")
        .map(|entry| entry.file.clone())
        .collect();
    let standalone: BTreeSet<PathBuf> = standalone_router_files(root, rx, cache)?
        .iter()
        .map(|path| resolve_path(path))
        .collect();
    let mut checked = 0usize;
    for path in route_surface(root)? {
        let text = read_lossy(&path)?;
        let routes = state_changing_routes(&text, rx);
        if routes.is_empty() {
            continue;
        }
        checked += 1;
        let relative = relative_posix(&path, root);
        if !standalone.contains(&resolve_path(&path)) {
            continue;
        }
        let has_csrf = text.contains("csrf_middleware(");
        let has_limit = text.contains("rate_limit") && text.contains(".layer(");
        if !has_csrf && !exempted.contains(&relative) {
            let where_list = routes
                .iter()
                .map(|(route, line)| format!("{route} (line {line})"))
                .collect::<Vec<_>>()
                .join(", ");
            errors.push(format!(
                "{relative}: state-changing routes {where_list} are served by a listener that bypasses the main CSRF layer, and there is no exemption entry in {EXEMPTIONS}"
            ));
        }
        if !has_limit {
            errors.push(format!(
                "{relative}: served by its own listener without a rate limit (IMP-07); add the limiter layer or extend the exemption"
            ));
        }
    }
    Ok(checked)
}

fn check_exemptions(root: &Path, errors: &mut Vec<String>, rx: &Rx) -> Result<(), Box<dyn Error>> {
    let (exemptions, max_entries) = load_exemptions(root, errors)?;
    if exemptions.len() as i64 > max_entries {
        errors.push(format!(
            "{EXEMPTIONS}: {} entries exceed max_entries={max_entries}; the list is shrink-only -- remove an exemption or lower the ceiling",
            exemptions.len()
        ));
    }
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for entry in exemptions {
        if entry.directive != "csrf" && entry.directive != "rate-limit" {
            errors.push(format!("{EXEMPTIONS}: {}: unknown directive '{}'", entry.file, entry.directive));
        }
        if entry.reason.trim().is_empty() {
            errors.push(format!("{EXEMPTIONS}: {}: an exemption needs a reason", entry.file));
        }
        let path = root.join(&entry.file);
        if !path.is_file() {
            errors.push(format!("{EXEMPTIONS}: {}: file no longer exists (stale exemption)", entry.file));
            continue;
        }
        let text = read_lossy(&path)?;
        let mounted: BTreeSet<String> = state_changing_routes(&text, rx)
            .into_iter()
            .map(|(route, _)| route)
            .collect();
        for route in &entry.routes {
            if !mounted.contains(route) {
                errors.push(format!(
                    "{EXEMPTIONS}: {}: route '{route}' is no longer mounted (stale exemption -- the list may only shrink)",
                    entry.file
                ));
            }
        }
        if !entry.evidence.is_empty() && !text.contains(&entry.evidence) {
            errors.push(format!(
                "{EXEMPTIONS}: {}: evidence '{}' not found; the compensating control the exemption relies on is gone",
                entry.file, entry.evidence
            ));
        }
        let key = format!("{}:{}", entry.file, entry.directive);
        if seen.contains(&key) {
            errors.push(format!("{EXEMPTIONS}: {}: duplicate {} exemption", entry.file, entry.directive));
        }
        seen.insert(key);
    }
    Ok(())
}

fn evaluate(root: &Path) -> Result<(Vec<String>, usize), Box<dyn Error>> {
    let rx = Rx::new()?;
    let mut cache = DefCache::new();
    let mut errors = Vec::new();
    check_main_layers(root, &mut errors)?;
    check_ws_limit(root, &mut errors, &rx)?;
    let checked = check_route_coverage(root, &mut errors, &rx, &mut cache)?;
    check_exemptions(root, &mut errors, &rx)?;
    Ok((errors, checked))
}

fn run(root: &Path, quiet: bool) -> Result<i32, Box<dyn Error>> {
    let (errors, checked) = evaluate(root)?;
    if !quiet {
        for error in &errors {
            println!("error: {error}");
        }
        if !errors.is_empty() {
            println!("\n{} security-directive violation(s)", errors.len());
            return Ok(1);
        }
        println!(
            "ok: CSRF layer + general/auth/api + WebSocket limiters installed; {checked} state-changing route file(s) covered"
        );
    }
    Ok(if errors.is_empty() { 0 } else { 1 })
}

const PLANTED: &str = "botserver/crates/fake/src/gateway_server/configure_gateway_routes.rs";

const FIXTURE: [(&str, &str); 7] = [
    ("botserver/src/main_module/listen_impl.rs", r#"pub(crate) async fn listen(app: Router, port: u16) -> std::io::Result<()> {
    let listener = tokio::net::TcpListener::bind(("0.0.0.0", port)).await?;
    axum::serve(listener, app.into_make_service()).await
}
"#),
    ("botserver/src/main_module/server/run_axum_server.rs", r#"pub async fn run_axum_server(app_state: Arc<AppState>) -> std::io::Result<()> {
    let (rate_limit_extension, _rate_limiter) =
        create_rate_limit_layer(HttpRateLimitConfig::api(), limits);
    let app = apply_middleware(base_router, app_state, layers);
    tokio::spawn(async move {
        let gateway_router = crate::deployment::configure_gateway_routes(gateway_state);
        let service = gateway_router.into_make_service_with_connect_info::<SocketAddr>();
        axum::serve(listener, service).await
    });
    listen(app, port).await
}
"#),
    ("botserver/src/main_module/server/server_layers.rs", r#"pub(super) fn apply_middleware(app: Router, layers: ServerLayers) -> Router {
    app.layer(axum::middleware::from_fn(auth_rate_limit_middleware))
        .layer(rate_limit_extension)
        .layer(axum::middleware::from_fn(move |req, next| {
            let mgr = csrf_manager.clone();
            async move { csrf_middleware(mgr, req, next).await }
        }))
}
"#),
    ("botserver/src/core/bot/ws/session.rs", r#"pub async fn handle_ws(socket: WebSocket) {
    let message_limiter = message_limit::MessageLimiter::new();
    loop {
        if !message_limiter.allow() { continue; }
    }
}
"#),
    ("botserver/src/core/bot/ws/session/message_limit.rs", r#"const MESSAGES_PER_SECOND: u32 = 10;
"#),
    (PLANTED, r#"pub fn configure_gateway_routes(state: Arc<GatewayState>) -> Router {
    Router::new().route("/deploy", post(gateway_deploy))
}
"#),
    ("scripts/security_directives_exemptions.toml", "max_entries = 1\n"),
];

const PLANTED_ROUTER_FIXED: &str = r#"pub fn configure_gateway_routes(state: Arc<GatewayState>) -> Router {
    Router::new()
        .route("/deploy", post(gateway_deploy))
        .layer(axum::middleware::from_fn(rate_limit_middleware))
}
"#;

const PLANTED_EXEMPTION: &str = r#"max_entries = 1

[[exemption]]
file = "botserver/crates/fake/src/gateway_server/configure_gateway_routes.rs"
directive = "csrf"
reason = "machine-to-machine: X-Deploy-Key header, no cookie session"
evidence = "fn configure_gateway_routes"
routes = ["/deploy"]
"#;

fn write_fixture(root: &Path) -> Result<(), Box<dyn Error>> {
    for (relative, body) in FIXTURE {
        let path = root.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, body)?;
    }
    Ok(())
}

fn make_temp_dir() -> Result<PathBuf, Box<dyn Error>> {
    let nanos = match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(duration) => duration.as_nanos(),
        Err(_) => 0,
    };
    let base = env::temp_dir().join(format!("security-directives-{}-{nanos}", std::process::id()));
    fs::create_dir_all(&base)?;
    Ok(base)
}

fn self_test() -> Result<ExitCode, Box<dyn Error>> {
    let mut problems: Vec<String> = Vec::new();
    let temp = make_temp_dir()?;
    let outcome: Result<(), Box<dyn Error>> = (|| -> Result<(), Box<dyn Error>> {
        write_fixture(&temp)?;
        if run(&temp, true)? == 0 {
            problems.push("a listener bypassing CSRF was not detected".to_string());
        }
        fs::write(temp.join(PLANTED), PLANTED_ROUTER_FIXED)?;
        fs::write(temp.join(EXEMPTIONS), PLANTED_EXEMPTION)?;
        if run(&temp, true)? != 0 {
            problems.push("a documented exemption was not accepted".to_string());
        }
        let layers = temp.join(MAIN_LAYERS);
        let original_layers = read_lossy(&layers)?;
        let removed_csrf = original_layers.replace("csrf_middleware(", "csrf_removed(");
        fs::write(&layers, removed_csrf)?;
        if run(&temp, true)? == 0 {
            problems.push("a removed CSRF layer was not detected".to_string());
        }
        fs::write(&layers, &original_layers)?;
        let session = temp.join(WS_SESSION);
        let original_session = read_lossy(&session)?;
        let unwired = original_session.replace("MessageLimiter::new()", "None");
        fs::write(&session, unwired)?;
        if run(&temp, true)? == 0 {
            problems.push("an unwired WebSocket message limit was not detected".to_string());
        }
        fs::write(&session, &original_session)?;
        fs::write(temp.join(EXEMPTIONS), "max_entries = 0\n")?;
        if run(&temp, true)? == 0 {
            problems.push("a stale exemption (entry removed, route unlisted) was not detected".to_string());
        }
        Ok(())
    })();
    let _ = fs::remove_dir_all(&temp);
    outcome?;
    if !problems.is_empty() {
        for problem in problems {
            println!("self-test FAILED: {problem}");
        }
        return Ok(ExitCode::FAILURE);
    }
    println!(
        "self-test ok: planted router/layer/WebSocket violations fail, the documented exemption passes"
    );
    Ok(ExitCode::SUCCESS)
}

fn run_cli() -> Result<ExitCode, Box<dyn Error>> {
    let args: Vec<String> = env::args().skip(1).collect();
    let mut root = repo_root();
    let mut self_test_flag = false;
    let mut index = 0usize;
    while index < args.len() {
        let arg = &args[index];
        match arg.as_str() {
            "--root" => {
                index += 1;
                match args.get(index) {
                    Some(value) => root = PathBuf::from(value),
                    None => {
                        eprintln!("error: argument --root: expected one argument");
                        eprintln!("{USAGE}");
                        return Ok(ExitCode::from(2));
                    }
                }
            }
            "--check" => {}
            "--self-test" => self_test_flag = true,
            "-h" | "--help" => {
                println!("{USAGE}");
                return Ok(ExitCode::SUCCESS);
            }
            other => match other.strip_prefix("--root=") {
                Some(value) => root = PathBuf::from(value),
                None => {
                    eprintln!("error: unrecognized argument: {other}");
                    eprintln!("{USAGE}");
                    return Ok(ExitCode::from(2));
                }
            },
        }
        index += 1;
    }
    if self_test_flag {
        return self_test();
    }
    let root = resolve_path(&root);
    if !root.join("botserver").is_dir() {
        println!("error: {} does not look like the repository root", root.display());
        return Ok(ExitCode::from(1));
    }
    match run(&root, false)? {
        0 => Ok(ExitCode::SUCCESS),
        _ => Ok(ExitCode::FAILURE),
    }
}

fn main() -> ExitCode {
    match run_cli() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("check-security-directives: {error}");
            ExitCode::FAILURE
        }
    }
}
