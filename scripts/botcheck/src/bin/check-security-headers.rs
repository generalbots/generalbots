//! IMP-09 security-header gate.
//!
//! Port of `scripts/check_security_headers.py`.

use regex::Regex;
use std::collections::{BTreeMap, HashSet};
use std::env;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicU64, Ordering};

const ALLOWLIST: &str = "scripts/security_headers_allowlist.txt";
const SCAN_DIRS: [&str; 2] = ["botserver/src", "botui/src"];
const HEADERS_DIR: &str = "botserver/crates/botsecurity-core/src/headers";
const LAYER_CALL: &str = "with_security_headers(";
const TEST_MARKERS: [&str; 4] = ["/tests.rs", "_tests.rs", "/tests/", "/test/"];
const REQUIRED_HEADERS: [&str; 6] = [
    "content-security-policy",
    "strict-transport-security",
    "x-frame-options",
    "x-content-type-options",
    "referrer-policy",
    "permissions-policy",
];
const HARDENED_FACTORY: &str = r"configure_[a-z_]*router\s*\(";
const PROFILE_NONE: &str = r"\b(content_security_policy|strict_transport_security|x_frame_options|x_content_type_options|referrer_policy|permissions_policy)\s*:\s*None";
const API_STACK_FN: &str = r"\bfn\s+apply_middleware\b";
const FACTORY_FN: &str = r"\bfn\s+(configure_[a-z_]*router)\b";
const ANY_FN: &str = r"\bfn\s+([A-Za-z_]\w*)\b";

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Clone)]
struct Violation {
    path: PathBuf,
    line: usize,
    rule: &'static str,
    message: String,
}

impl Violation {
    fn render(&self, root: &Path) -> String {
        let shown = match self.path.strip_prefix(root) {
            Ok(relative) => relative.to_path_buf(),
            Err(_) => self.path.clone(),
        };
        format!(
            "{}:{}: {}: {}",
            shown.display(),
            self.line,
            self.rule,
            self.message
        )
    }
}

fn py_repr(text: &str) -> String {
    let use_double = text.contains('\'') && !text.contains('"');
    let quote = if use_double { '"' } else { '\'' };
    let mut out = String::new();
    out.push(quote);
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c => out.push(c),
        }
    }
    out.push(quote);
    out
}

fn read_lossy(path: &Path) -> Result<String, String> {
    let bytes = fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn load_allowlist(root: &Path) -> Result<BTreeMap<String, String>, String> {
    let mut allow = BTreeMap::new();
    let path = root.join(ALLOWLIST);
    if !path.is_file() {
        return Ok(allow);
    }
    let text = fs::read_to_string(&path).map_err(|error| format!("{error}"))?;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((entry, reason)) = line.split_once('#') else {
            return Err(format!("{ALLOWLIST}:{} has no reason comment", py_repr(raw)));
        };
        allow.insert(entry.trim().to_string(), reason.trim().to_string());
    }
    Ok(allow)
}

fn is_test_file(path: &Path) -> bool {
    let text = path.to_string_lossy().replace('\\', "/");
    TEST_MARKERS.iter().any(|marker| text.contains(marker))
}

fn collect_rs(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    let mut paths = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| format!("{}: {error}", dir.display()))?;
        paths.push(entry.path());
    }
    paths.sort();
    for path in paths {
        if path.is_dir() {
            collect_rs(&path, out)?;
        } else if path.extension().is_some_and(|ext| ext.to_str() == Some("rs")) {
            out.push(path);
        }
    }
    Ok(())
}

fn rust_sources(root: &Path) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    for scan in SCAN_DIRS {
        let base = root.join(scan);
        if base.is_dir() {
            let mut found = Vec::new();
            collect_rs(&base, &mut found)?;
            found.sort();
            files.extend(found);
        }
    }
    Ok(files)
}

fn function_body(lines: &[&str], start: usize) -> String {
    let mut depth: i32 = 0;
    let mut seen_brace = false;
    let mut body: Vec<&str> = Vec::new();
    for line in lines.iter().skip(start) {
        body.push(line);
        for ch in line.chars() {
            if ch == '{' {
                depth += 1;
                seen_brace = true;
            } else if ch == '}' {
                depth -= 1;
            }
        }
        if seen_brace && depth <= 0 {
            break;
        }
    }
    body.join("\n")
}

fn hardened_variables(text: &str) -> Result<HashSet<String>, String> {
    let pattern = Regex::new(
        r"let\s+([A-Za-z_]\w*)\s*(?::[^=]+)?=\s*[^;]*?configure_[a-z_]*router\s*\(",
    )
    .map_err(|error| error.to_string())?;
    let mut names = HashSet::new();
    for caps in pattern.captures_iter(text) {
        if let Some(name) = caps.get(1) {
            names.insert(name.as_str().to_string());
        }
    }
    Ok(names)
}

fn check_serve_coverage(root: &Path, allow: &BTreeMap<String, String>) -> Result<Vec<Violation>, String> {
    let mut violations = Vec::new();
    let factory_re =
        Regex::new(HARDENED_FACTORY).map_err(|error| error.to_string())?;
    for path in rust_sources(root)? {
        if is_test_file(&path) {
            continue;
        }
        let rel = match path.strip_prefix(root) {
            Ok(relative) => relative.as_os_str().to_string_lossy().replace('\\', "/"),
            Err(_) => path.as_os_str().to_string_lossy().replace('\\', "/"),
        };
        let text = read_lossy(&path)?;
        if !text.contains("axum::serve(") {
            continue;
        }
        if allow.contains_key(&rel) {
            continue;
        }
        let lines: Vec<&str> = text.lines().collect();
        let hardened_file = text.contains(LAYER_CALL);
        let factory_vars = hardened_variables(&text)?;
        for (index, line) in lines.iter().enumerate() {
            let number = index + 1;
            if !line.contains("axum::serve(") || line.trim_start().starts_with("//") {
                continue;
            }
            let end = (index + 5).min(lines.len());
            let window = lines[index..end].join("\n");
            if hardened_file || factory_re.is_match(&window) {
                continue;
            }
            let mut factory_match = false;
            for name in &factory_vars {
                let boundary = format!(r"\b{}\b", regex::escape(name));
                let word = Regex::new(&boundary).map_err(|error| error.to_string())?;
                if word.is_match(&window) {
                    factory_match = true;
                    break;
                }
            }
            if factory_match {
                continue;
            }
            violations.push(Violation {
                path: path.clone(),
                line: number,
                rule: "serve-coverage",
                message: format!(
                    "axum::serve without the IMP-09 header layer; wrap the router in {LAYER_CALL}...) or add a reasoned allowlist entry"
                ),
            });
        }
    }
    Ok(violations)
}

fn check_api_stack(root: &Path) -> Result<Vec<Violation>, String> {
    let mut violations = Vec::new();
    let pattern = Regex::new(API_STACK_FN).map_err(|error| error.to_string())?;
    for path in rust_sources(root)? {
        if is_test_file(&path) {
            continue;
        }
        let text = read_lossy(&path)?;
        let lines: Vec<&str> = text.lines().collect();
        for (index, line) in lines.iter().enumerate() {
            if !pattern.is_match(line) {
                continue;
            }
            let body = function_body(&lines, index);
            if !body.contains(LAYER_CALL) {
                violations.push(Violation {
                    path: path.clone(),
                    line: index + 1,
                    rule: "api-stack",
                    message: "apply_middleware must end in with_security_headers(...) so the layer is outermost and covers 401/403/429/500".to_string(),
                });
            }
        }
    }
    Ok(violations)
}

fn check_header_set(root: &Path) -> Result<Vec<Violation>, String> {
    let base = root.join(HEADERS_DIR);
    if !base.is_dir() {
        return Ok(vec![Violation {
            path: base,
            line: 1,
            rule: "header-set",
            message: "shared header layer is missing".to_string(),
        }]);
    }
    let mut files = Vec::new();
    collect_rs(&base, &mut files)?;
    files.sort();
    let mut pieces = Vec::new();
    for path in files {
        pieces.push(read_lossy(&path)?.to_lowercase());
    }
    let blob = pieces.join("\n");
    let mut violations = Vec::new();
    for header in REQUIRED_HEADERS {
        if !blob.contains(header) {
            violations.push(Violation {
                path: base.clone(),
                line: 1,
                rule: "header-set",
                message: format!("the shared layer no longer mentions {header}"),
            });
        }
    }
    Ok(violations)
}

fn check_profiles(root: &Path) -> Result<Vec<Violation>, String> {
    let base = root.join(HEADERS_DIR);
    let mut violations = Vec::new();
    if !base.is_dir() {
        return Ok(violations);
    }
    let pattern = Regex::new(PROFILE_NONE).map_err(|error| error.to_string())?;
    let mut files = Vec::new();
    collect_rs(&base, &mut files)?;
    files.sort();
    for path in files {
        let name = match path.file_name() {
            Some(value) => value.to_string_lossy().to_string(),
            None => String::new(),
        };
        if name == "tests.rs" || name.ends_with("_tests.rs") {
            continue;
        }
        let text = read_lossy(&path)?;
        for (index, line) in text.lines().enumerate() {
            if line.trim().starts_with("//") {
                continue;
            }
            if let Some(caps) = pattern.captures(line) {
                let header = match caps.get(1) {
                    Some(value) => value.as_str(),
                    None => "",
                };
                violations.push(Violation {
                    path: path.clone(),
                    line: index + 1,
                    rule: "profile-intact",
                    message: format!(
                        "{header} is None: a profile may widen the policy but never drop a required header"
                    ),
                });
            }
        }
    }
    Ok(violations)
}

fn check_router_factories(root: &Path) -> Result<Vec<Violation>, String> {
    let mut violations = Vec::new();
    let factory_name = Regex::new(FACTORY_FN).map_err(|error| error.to_string())?;
    let fn_name = Regex::new(ANY_FN).map_err(|error| error.to_string())?;
    for path in rust_sources(root)? {
        if is_test_file(&path) {
            continue;
        }
        let text = read_lossy(&path)?;
        let lines: Vec<&str> = text.lines().collect();
        let mut hardening_helpers: HashSet<String> = HashSet::new();
        for (index, line) in lines.iter().enumerate() {
            if let Some(caps) = fn_name.captures(line) {
                if function_body(&lines, index).contains(LAYER_CALL) {
                    if let Some(name) = caps.get(1) {
                        hardening_helpers.insert(name.as_str().to_string());
                    }
                }
            }
        }
        for (index, line) in lines.iter().enumerate() {
            let Some(caps) = factory_name.captures(line) else {
                continue;
            };
            let factory = match caps.get(1) {
                Some(value) => value.as_str(),
                None => "",
            };
            let body = function_body(&lines, index);
            if body.contains(LAYER_CALL) {
                continue;
            }
            let mut delegates = false;
            for helper in &hardening_helpers {
                let pattern = format!(r"\b{}\s*\(", regex::escape(helper));
                let helper_re = Regex::new(&pattern).map_err(|error| error.to_string())?;
                if helper_re.is_match(&body) {
                    delegates = true;
                    break;
                }
            }
            if delegates {
                continue;
            }
            violations.push(Violation {
                path: path.clone(),
                line: index + 1,
                rule: "router-factory",
                message: format!(
                    "{factory} does not apply the IMP-09 header layer ({LAYER_CALL}...) nor delegate to a helper that does"
                ),
            });
        }
    }
    Ok(violations)
}

fn run_checks(root: &Path) -> Result<Vec<Violation>, String> {
    let allow = load_allowlist(root)?;
    let mut violations = Vec::new();
    violations.extend(check_serve_coverage(root, &allow)?);
    violations.extend(check_router_factories(root)?);
    violations.extend(check_api_stack(root)?);
    violations.extend(check_header_set(root)?);
    violations.extend(check_profiles(root)?);
    Ok(violations)
}

fn create_temp_dir(prefix: &str) -> Result<PathBuf, String> {
    let base = env::temp_dir();
    let pid = std::process::id();
    let nanos = match std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
        Ok(duration) => duration.as_nanos(),
        Err(_) => 0,
    };
    for _ in 0..100 {
        let count = TEMP_COUNTER.fetch_add(1, Ordering::SeqCst);
        let path = base.join(format!("{prefix}{pid}-{nanos}-{count}"));
        match fs::create_dir(&path) {
            Ok(()) => return Ok(path),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => {
                return Err(format!("cannot create temp dir {}: {error}", path.display()));
            }
        }
    }
    Err(format!("cannot create a unique temp dir under {}", base.display()))
}

fn run_self_test_cases(root: &Path, failures: &mut Vec<String>) {
    let setup = (|| -> Result<(), String> {
        fs::create_dir_all(root.join(HEADERS_DIR))
            .map_err(|error| format!("create headers dir: {error}"))?;
        fs::create_dir_all(root.join("scripts"))
            .map_err(|error| format!("create scripts dir: {error}"))?;
        fs::write(root.join(ALLOWLIST), "# empty\n")
            .map_err(|error| format!("write allowlist: {error}"))?;
        let headers_listing = REQUIRED_HEADERS
            .iter()
            .map(|name| format!("\"{name}\""))
            .collect::<Vec<_>>()
            .join("\n");
        fs::write(
            root.join(HEADERS_DIR).join("strict.rs"),
            format!("{headers_listing}\npub fn security_headers_middleware() {{}}\n"),
        )
        .map_err(|error| format!("write strict.rs: {error}"))?;
        fs::create_dir_all(root.join("botui/src"))
            .map_err(|error| format!("create botui/src: {error}"))?;
        fs::write(
            root.join("botui/src/clean.rs"),
            "pub fn configure_router() -> Router {\n    with_security_headers(Router::new(), config)\n}\npub async fn main() { axum::serve(listener, configure_router()).await; }\n",
        )
        .map_err(|error| format!("write clean.rs: {error}"))?;
        Ok(())
    })();
    if let Err(error) = setup {
        failures.push(format!("setup failed: {error}"));
        return;
    }

    let run_and_rules = |failures: &mut Vec<String>| -> HashSet<String> {
        match run_checks(root) {
            Ok(violations) => violations.into_iter().map(|v| v.rule.to_string()).collect(),
            Err(error) => {
                failures.push(format!("run_checks failed: {error}"));
                HashSet::new()
            }
        }
    };

    match run_checks(root) {
        Ok(violations) if violations.is_empty() => {}
        Ok(violations) => failures.push(format!(
            "clean tree reported violations: {}",
            violations
                .iter()
                .map(|v| v.render(root))
                .collect::<Vec<_>>()
                .join("; ")
        )),
        Err(error) => failures.push(format!("clean tree check failed: {error}")),
    }

    let bad = root.join("botui/src/bad.rs");
    if let Err(error) = fs::write(
        &bad,
        "pub async fn main() {\n    axum::serve(listener, router).await;\n}\n",
    ) {
        failures.push(format!("write bad.rs: {error}"));
        return;
    }
    let rules = run_and_rules(failures);
    if !rules.contains("serve-coverage") {
        failures.push("serve-coverage did not fire on a bare axum::serve".to_string());
    }

    if let Err(error) = fs::remove_file(root.join("botui/src/clean.rs")) {
        failures.push(format!("remove clean.rs: {error}"));
        return;
    }
    if let Err(error) = fs::write(
        &bad,
        "pub async fn main() { axum::serve(listener, configure_router()).await; }\n",
    ) {
        failures.push(format!("write bad.rs: {error}"));
        return;
    }
    match run_checks(root) {
        Ok(violations) if violations.is_empty() => {}
        Ok(violations) => failures.push(format!(
            "hardened factory reported as a violation: {}",
            violations
                .iter()
                .map(|v| v.render(root))
                .collect::<Vec<_>>()
                .join("; ")
        )),
        Err(error) => failures.push(format!("hardened factory check failed: {error}")),
    }

    if let Err(error) = fs::write(
        &bad,
        "pub fn configure_router() -> Router {\n    Router::new()\n}\n",
    ) {
        failures.push(format!("write bad.rs: {error}"));
        return;
    }
    let rules = run_and_rules(failures);
    if !rules.contains("router-factory") {
        failures.push("router-factory did not fire on an unhardened factory".to_string());
    }

    if let Err(error) = fs::write(
        &bad,
        "fn apply_middleware(app: Router) -> Router {\n    app\n}\n",
    ) {
        failures.push(format!("write bad.rs: {error}"));
        return;
    }
    let rules = run_and_rules(failures);
    if !rules.contains("api-stack") {
        failures.push("api-stack did not fire on a stack without the layer".to_string());
    }
    if let Err(error) = fs::remove_file(&bad) {
        failures.push(format!("remove bad.rs: {error}"));
    }

    let strict = root.join(HEADERS_DIR).join("strict.rs");
    if let Err(error) = fs::write(&strict, "pub fn f() { \"x-content-type-options\"; }\n") {
        failures.push(format!("write strict.rs: {error}"));
        return;
    }
    let rules = run_and_rules(failures);
    if !rules.contains("header-set") {
        failures.push("header-set did not fire on a missing header".to_string());
    }
    let headers_listing = REQUIRED_HEADERS
        .iter()
        .map(|name| format!("\"{name}\""))
        .collect::<Vec<_>>()
        .join("\n");
    if let Err(error) = fs::write(&strict, &headers_listing) {
        failures.push(format!("write strict.rs: {error}"));
        return;
    }
    if let Err(error) = fs::write(
        &strict,
        format!("{headers_listing}\n            permissions_policy: None,\n"),
    ) {
        failures.push(format!("write strict.rs: {error}"));
        return;
    }
    let rules = run_and_rules(failures);
    if !rules.contains("profile-intact") {
        failures.push("profile-intact did not fire on a dropped header".to_string());
    }
}

fn self_test() -> i32 {
    let mut failures: Vec<String> = Vec::new();
    match create_temp_dir("gb-security-headers-") {
        Ok(root) => {
            run_self_test_cases(&root, &mut failures);
            let cleanup = fs::remove_dir_all(&root);
            drop(cleanup);
        }
        Err(error) => failures.push(error),
    }
    for failure in &failures {
        eprintln!("self-test FAILED: {failure}");
    }
    if !failures.is_empty() {
        return 1;
    }
    println!(
        "self-test OK: serve-coverage, router-factory, api-stack, header-set, profile-intact"
    );
    0
}

fn normalize_path(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    if out.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        out
    }
}

fn resolve_root(path: &Path) -> PathBuf {
    match fs::canonicalize(path) {
        Ok(resolved) => resolved,
        Err(_) => {
            if path.is_absolute() {
                normalize_path(path)
            } else {
                match env::current_dir() {
                    Ok(cwd) => normalize_path(&cwd.join(path)),
                    Err(_) => path.to_path_buf(),
                }
            }
        }
    }
}

fn take_value(
    args: &[String],
    index: &mut usize,
    inline: Option<String>,
    option: &str,
) -> Result<String, i32> {
    if let Some(value) = inline {
        return Ok(value);
    }
    *index += 1;
    match args.get(*index) {
        Some(value) => Ok(value.clone()),
        None => {
            eprintln!("error: argument {option}: expected one argument");
            Err(2)
        }
    }
}

fn parse_args(args: &[String]) -> Result<(bool, bool, PathBuf), i32> {
    let default_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut check = false;
    let mut selftest = false;
    let mut root = default_root;
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        let (name, inline) = match arg.split_once('=') {
            Some((head, tail)) => (head, Some(tail.to_string())),
            None => (arg.as_str(), None),
        };
        match name {
            "--check" => {
                if inline.is_some() {
                    eprintln!("error: argument --check: ignored explicit argument");
                    return Err(2);
                }
                check = true;
            }
            "--self-test" => {
                if inline.is_some() {
                    eprintln!("error: argument --self-test: ignored explicit argument");
                    return Err(2);
                }
                selftest = true;
            }
            "--root" => root = PathBuf::from(take_value(args, &mut index, inline, "--root")?),
            "-h" | "--help" => {
                println!("usage: check-security-headers [--check] [--self-test] [--root ROOT]");
                return Err(0);
            }
            _ => {
                eprintln!("error: unrecognized arguments: {arg}");
                return Err(2);
            }
        }
        index += 1;
    }
    if !check && !selftest {
        eprintln!("usage: check-security-headers [--check] [--self-test] [--root ROOT]");
        eprintln!("check-security-headers: error: pass --check and/or --self-test");
        return Err(2);
    }
    Ok((check, selftest, root))
}

fn run() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let (check, selftest, root_arg) = match parse_args(&args) {
        Ok(parsed) => parsed,
        Err(0) => return ExitCode::SUCCESS,
        Err(code) => return ExitCode::from(code as u8),
    };
    let mut status: u8 = 0;
    if selftest && self_test() != 0 {
        status = 1;
    }
    if check {
        let root = resolve_root(&root_arg);
        match run_checks(&root) {
            Ok(violations) => {
                for violation in &violations {
                    println!("{}", violation.render(&root));
                }
                if violations.is_empty() {
                    println!(
                        "security headers OK: every axum::serve is layered, the API stack is layered outermost, all six headers are emitted"
                    );
                } else {
                    eprintln!("\n{} IMP-09 violation(s)", violations.len());
                    status = 1;
                }
            }
            Err(error) => {
                eprintln!("{error}");
                status = 1;
            }
        }
    }
    if status == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn main() -> ExitCode {
    run()
}
