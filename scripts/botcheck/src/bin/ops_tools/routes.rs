use super::util::{normalize_long_equals, repo_root};
use regex::Regex;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

const API_SETUP: &str = "botserver/src/main_module/routes/api_setup.rs";
const PUBLIC_ROUTES: &str = "botserver/crates/botsecurity-auth/src/auth_api/public_routes.rs";
const INVENTORY_ROOT: &str = "botserver/src/core/bot";
const READY_HANDLER: &str = "crate::main_module::health_ready";
const PUBLIC_HEALTH: [&str; 2] = ["routes.read(\"/health\");", "routes.read(\"/api/health\");"];
const FORBIDDEN_PUBLIC: [&str; 2] = ["routes.read(\"/ready\");", "routes.read(\"/api/ready\");"];
const CATALOG_READY: &str = "path: \"/api/ready\"";

fn mount_ready_api() -> String {
    format!(".route(\"/api/ready\", get({}))", READY_HANDLER)
}

fn mount_ready_alias() -> String {
    format!(".route(\"/ready\", get({}))", READY_HANDLER)
}

fn read_relative(root: &Path, relative: &str) -> String {
    let path = root.join(relative);
    match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("cannot read {}: {}", relative, error);
            String::new()
        }
    }
}

fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                collect_rs_files(&path, out);
            } else if path.extension().map(|e| e == "rs").unwrap_or(false) {
                out.push(path);
            }
        }
    }
}

fn inventory_text(root: &Path) -> String {
    let base = root.join(INVENTORY_ROOT);
    let mut chunks: Vec<String> = Vec::new();
    let mut top_files: Vec<PathBuf> = Vec::new();
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Ok(entries) = fs::read_dir(&base) {
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with("endpoint_inventory") && name.ends_with(".rs") && !path.is_dir() {
                top_files.push(path);
            } else if name.starts_with("endpoint_inventory_") && path.is_dir() {
                dirs.push(path);
            }
        }
    }
    top_files.sort();
    dirs.sort();
    for path in top_files {
        if let Ok(relative) = path.strip_prefix(root) {
            chunks.push(read_relative(root, &relative.to_string_lossy()));
        }
    }
    for dir in dirs {
        let mut files: Vec<PathBuf> = Vec::new();
        collect_rs_files(&dir, &mut files);
        files.sort();
        for path in files {
            if let Ok(relative) = path.strip_prefix(root) {
                chunks.push(read_relative(root, &relative.to_string_lossy()));
            }
        }
    }
    chunks.join("\n")
}

fn check_route_set(api_setup: &str, public_routes: &str, catalog: &str) -> Vec<String> {
    let mut problems: Vec<String> = Vec::new();
    if api_setup.is_empty() {
        problems.push(format!(
            "{} is missing; cannot prove the mount",
            API_SETUP
        ));
    } else {
        let ready_api = mount_ready_api();
        if !api_setup.contains(ready_api.as_str()) {
            problems.push(
                "GET /api/ready is not mounted: the deployed edge only proxies /api/*, so readiness is unreachable (404 at the public host)".to_string(),
            );
        }
        let ready_alias = mount_ready_alias();
        if !api_setup.contains(ready_alias.as_str()) {
            problems.push(
                "GET /ready alias is gone: the desktop sidecar probe and the runbook use it on loopback".to_string(),
            );
        }
    }
    if public_routes.is_empty() {
        problems.push(format!(
            "{} is missing; cannot prove the auth posture",
            PUBLIC_ROUTES
        ));
    } else {
        for entry in PUBLIC_HEALTH {
            if !public_routes.contains(entry) {
                problems.push(format!("public liveness entry {} is gone", entry));
            }
        }
        for entry in FORBIDDEN_PUBLIC {
            if public_routes.contains(entry) {
                problems.push(format!(
                    "{} makes the deep readiness map anonymous; its payload carries build metadata and admission telemetry (#2756, #2757)",
                    entry
                ));
            }
        }
    }
    if !catalog.contains(CATALOG_READY) {
        problems.push(
            "GET /api/ready is not in the endpoint inventory, so the route contract guard cannot notice the mount being removed".to_string(),
        );
    }
    problems
}

fn readiness_self_test() -> i32 {
    let api = format!("{}\n{}\n", mount_ready_api(), mount_ready_alias());
    let public = "routes.read(\"/health\");\nroutes.read(\"/api/health\");\n";
    let catalog = format!(
        "ApiEndpoint {{ method: \"GET\", {}, summary: \"x\" }},\n",
        CATALOG_READY
    );
    if !check_route_set(&api, public, &catalog).is_empty() {
        eprintln!("self-test: clean set must pass");
        return 1;
    }
    let without_api = check_route_set(&mount_ready_alias(), public, &catalog);
    if !without_api.iter().any(|p| p.contains("/api/ready is not mounted")) {
        eprintln!("self-test: missing mount missed");
        return 1;
    }
    let without_alias = check_route_set(&mount_ready_api(), public, &catalog);
    if !without_alias.iter().any(|p| p.contains("alias is gone")) {
        eprintln!("self-test: missing alias missed");
        return 1;
    }
    let leaked = check_route_set(
        &api,
        &format!("{}{}\n", public, FORBIDDEN_PUBLIC[1]),
        &catalog,
    );
    if !leaked.iter().any(|p| p.contains("anonymous")) {
        eprintln!("self-test: anonymous deep route missed");
        return 1;
    }
    let no_health = check_route_set(&api, "", &catalog);
    if !no_health
        .iter()
        .any(|p| p.contains("cannot prove the auth posture"))
    {
        eprintln!("self-test: missing source missed");
        return 1;
    }
    let no_catalog = check_route_set(&api, public, "");
    if !no_catalog.iter().any(|p| p.contains("endpoint inventory")) {
        eprintln!("self-test: missing catalog missed");
        return 1;
    }
    println!("self-test: all 6 checks passed");
    0
}

pub fn readiness_route_drill_main(raw_args: Vec<String>) -> i32 {
    let args = normalize_long_equals(raw_args);
    let mut self_test = false;
    for arg in &args {
        match arg.as_str() {
            "--self-test" => self_test = true,
            _ => {
                eprintln!(
                    "readiness_route_drill.py: error: unrecognized arguments: {}",
                    arg
                );
                return 2;
            }
        }
    }
    if self_test {
        return readiness_self_test();
    }
    let root = repo_root();
    let problems = check_route_set(
        &read_relative(&root, API_SETUP),
        &read_relative(&root, PUBLIC_ROUTES),
        &inventory_text(&root),
    );
    println!("readiness route set:");
    println!("  GET /api/ready   deployed edge (proxied /api/*)   authenticated");
    println!("  GET /ready       loopback alias (sidecar, runbook) authenticated");
    println!("  GET /api/health  public liveness (LB probes)       anonymous");
    for problem in &problems {
        eprintln!("FAIL: {}", problem);
    }
    if !problems.is_empty() {
        eprintln!(
            "readiness route drill FAILED ({} violations)",
            problems.len()
        );
        return 1;
    }
    println!("readiness route drill OK");
    0
}

struct Endpoint {
    method: String,
    path: String,
    source: String,
}

struct Registration {
    method: String,
    path: String,
    handler: String,
    source: String,
}

fn source_key(source: &Path, root: &Path) -> String {
    let relative = source.strip_prefix(root).unwrap_or(source);
    let parts: Vec<String> = relative
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_string())
        .collect();
    if let Some(index) = parts.iter().position(|p| p == "src") {
        return parts.get(..index).map(|s| s.join("/")).unwrap_or_default();
    }
    parts.iter().take(2).cloned().collect::<Vec<_>>().join("/")
}

fn parse_retired_handlers(paths: &[PathBuf], root: &Path) -> HashSet<(String, String)> {
    let mut names = HashSet::new();
    let regex = match Regex::new(r"\bgone_handler!\s*\(\s*([A-Za-z_][A-Za-z0-9_]*)\s*,") {
        Ok(regex) => regex,
        Err(_) => return names,
    };
    for path in paths {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(_) => continue,
        };
        let crate_name = source_key(path, root);
        for captures in regex.captures_iter(&text) {
            if let Some(name) = captures.get(1) {
                names.insert((crate_name.clone(), name.as_str().to_string()));
            }
        }
    }
    names
}

fn parse_not_implemented_handlers(paths: &[PathBuf], root: &Path) -> HashSet<(String, String)> {
    let mut names = HashSet::new();
    let fn_start = match Regex::new(r"(?m)^[ \t]*(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+") {
        Ok(regex) => regex,
        Err(_) => return names,
    };
    let fn_name = match Regex::new(r"^(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+([A-Za-z_][A-Za-z0-9_]*)") {
        Ok(regex) => regex,
        Err(_) => return names,
    };
    for path in paths {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(_) => continue,
        };
        if !text.contains("StatusCode::NOT_IMPLEMENTED") {
            continue;
        }
        let crate_name = source_key(path, root);
        let starts: Vec<usize> = fn_start.find_iter(&text).map(|m| m.start()).collect();
        for (index, start) in starts.iter().enumerate() {
            let end = starts.get(index + 1).copied().unwrap_or(text.len());
            let segment = text.get(*start..end).unwrap_or("");
            if !segment.contains("StatusCode::NOT_IMPLEMENTED") {
                continue;
            }
            let tail = text.get(*start..).unwrap_or("").trim_start();
            if let Some(captures) = fn_name.captures(tail) {
                if let Some(name) = captures.get(1) {
                    names.insert((crate_name.clone(), name.as_str().to_string()));
                }
            }
        }
    }
    names
}

fn route_matches(catalog_path: &str, router_path: &str, canonical: &dyn Fn(&str) -> String) -> bool {
    let catalog = canonical(catalog_path);
    let router = canonical(router_path);
    catalog == router
        || (router.matches('/').count() >= 2 && catalog.ends_with(&router))
}

fn mounted_routes<'a>(
    by_method: &'a HashMap<String, Vec<&'a Registration>>,
    method: &str,
    path: &str,
    canonical: &dyn Fn(&str) -> String,
) -> Vec<&'a Registration> {
    match by_method.get(&method.to_uppercase()) {
        Some(entries) => entries
            .iter()
            .copied()
            .filter(|entry| route_matches(path, &entry.path, canonical))
            .collect(),
        None => Vec::new(),
    }
}

fn check_status_contract(
    endpoints: &[Endpoint],
    registrations: &[Registration],
    not_implemented: &[(String, String, String)],
    retired_handlers: &HashSet<(String, String)>,
    handler_names: &HashSet<(String, String)>,
    canonical: &dyn Fn(&str) -> String,
) -> Vec<String> {
    let mut problems: Vec<String> = Vec::new();
    let mut documented: Vec<((String, String), &Endpoint)> = Vec::new();
    for endpoint in endpoints {
        let key = (endpoint.method.to_uppercase(), canonical(&endpoint.path));
        let mut found_index: Option<usize> = None;
        for (index, (existing_key, _)) in documented.iter().enumerate() {
            if existing_key == &key {
                found_index = Some(index);
                break;
            }
        }
        match found_index {
            Some(index) => {
                if let Some(entry) = documented.get_mut(index) {
                    entry.1 = endpoint;
                }
            }
            None => documented.push((key, endpoint)),
        }
    }
    let declared: HashSet<(String, String)> = not_implemented
        .iter()
        .map(|(m, p, _)| (m.to_uppercase(), canonical(p)))
        .collect();
    let mut by_method: HashMap<String, Vec<&Registration>> = HashMap::new();
    let repo = super::util::repo_root();
    for registration in registrations {
        by_method
            .entry(registration.method.to_uppercase())
            .or_default()
            .push(registration);
    }
    for (method, path, _owner) in not_implemented {
        if mounted_routes(&by_method, method, path, canonical).is_empty() {
            problems.push(format!(
                "not-implemented gap {} {} has no mounted route",
                method, path
            ));
        }
    }
    for ((method, path), endpoint) in &documented {
        let found = mounted_routes(&by_method, method, path, canonical);
        let handlers: HashSet<(String, String)> = found
            .iter()
            .map(|entry| {
                let handler = entry
                    .handler
                    .rsplit("::")
                    .next()
                    .unwrap_or(entry.handler.as_str())
                    .to_string();
                (source_key(Path::new(entry.source.as_str()), &repo), handler)
            })
            .collect();
        if !found.is_empty() && handlers.is_subset(retired_handlers) {
            problems.push(format!(
                "retired 410 route advertised: {} {} ({})",
                endpoint.method, endpoint.path, endpoint.source
            ));
            continue;
        }
        if declared.contains(&(method.to_string(), path.to_string())) {
            continue;
        }
        let intersection: BTreeSet<(String, String)> = handlers
            .intersection(handler_names)
            .cloned()
            .collect();
        for (_crate, handler) in intersection {
            problems.push(format!(
                "NOT_IMPLEMENTED handler {} advertised without owner: {} {} ({})",
                handler, endpoint.method, endpoint.path, endpoint.source
            ));
        }
    }
    problems
}

fn route_contract_status_self_test() -> i32 {
    let root = repo_root();
    let _ = parse_retired_handlers(&[], &root);
    let _ = parse_not_implemented_handlers(&[], &root);
    let canonical = |path: &str| -> String {
        match Regex::new(r":([A-Za-z_][A-Za-z0-9_]*)") {
            Ok(re) => re.replace_all(path, "{$1}").to_string(),
            Err(_) => path.to_string(),
        }
    };
    let gone = Endpoint {
        method: "POST".to_string(),
        path: "/api/sales/email/webhook".to_string(),
        source: "inv.rs".to_string(),
    };
    let gone_route = vec![Registration {
        method: "POST".to_string(),
        path: "/api/sales/email/webhook".to_string(),
        handler: "gone_webhook".to_string(),
        source: "route.rs".to_string(),
    }];
    let unimplemented = Endpoint {
        method: "POST".to_string(),
        path: "/api/auth/2fa/verify".to_string(),
        source: "inv.rs".to_string(),
    };
    let nested = vec![Registration {
        method: "POST".to_string(),
        path: "/2fa/verify".to_string(),
        handler: "verify_2fa".to_string(),
        source: "route.rs".to_string(),
    }];
    let clean = vec![Endpoint {
        method: "GET".to_string(),
        path: "/api/ok".to_string(),
        source: "inv.rs".to_string(),
    }];
    let mut retired_set = HashSet::new();
    retired_set.insert(("route.rs".to_string(), "gone_webhook".to_string()));
    let mut handler_set = HashSet::new();
    handler_set.insert(("route.rs".to_string(), "gone_webhook".to_string()));
    let empty_retired = HashSet::new();
    let empty_handlers = HashSet::new();
    let empty_declared: Vec<(String, String, String)> = Vec::new();

    let p = check_status_contract(
        std::slice::from_ref(&gone),
        &gone_route,
        &empty_declared,
        &retired_set,
        &empty_handlers,
        &canonical,
    );
    if !p.iter().any(|x| x.contains("retired 410 route advertised")) {
        eprintln!("tombstone not detected");
        return 1;
    }
    let p = check_status_contract(
        std::slice::from_ref(&gone),
        &gone_route,
        &empty_declared,
        &empty_retired,
        &handler_set,
        &canonical,
    );
    if !p.iter().any(|x| x.contains("without owner")) {
        eprintln!("unowned 501 not detected");
        return 1;
    }
    let declared = vec![(
        "POST".to_string(),
        "/api/sales/email/webhook".to_string(),
        "owner.rs".to_string(),
    )];
    let p = check_status_contract(
        std::slice::from_ref(&gone),
        &gone_route,
        &declared,
        &empty_retired,
        &empty_handlers,
        &canonical,
    );
    if !p.is_empty() {
        eprintln!("owner list ignored");
        return 1;
    }
    let declared_stale = vec![(
        "GET".to_string(),
        "/api/nope".to_string(),
        "owner.rs".to_string(),
    )];
    let p = check_status_contract(
        &[],
        &[],
        &declared_stale,
        &empty_retired,
        &empty_handlers,
        &canonical,
    );
    if !p.iter().any(|x| x.contains("no mounted route")) {
        eprintln!("stale gap not detected");
        return 1;
    }
    let mut nested_handlers = HashSet::new();
    nested_handlers.insert(("route.rs".to_string(), "verify_2fa".to_string()));
    let p = check_status_contract(
        std::slice::from_ref(&unimplemented),
        &nested,
        &empty_declared,
        &empty_retired,
        &nested_handlers,
        &canonical,
    );
    if !p.iter().any(|x| x.contains("without owner")) {
        eprintln!("nested 501 not detected");
        return 1;
    }
    let clean_route = vec![Registration {
        method: "GET".to_string(),
        path: "/api/ok".to_string(),
        handler: "ok".to_string(),
        source: "route.rs".to_string(),
    }];
    let p = check_status_contract(
        &clean,
        &clean_route,
        &empty_declared,
        &empty_retired,
        &empty_handlers,
        &canonical,
    );
    if !p.is_empty() {
        eprintln!("clean contract rejected");
        return 1;
    }
    println!("status guard self-test: 6 checks passed");
    0
}

pub fn route_contract_status_main(raw_args: Vec<String>) -> i32 {
    let args = normalize_long_equals(raw_args);
    if args.is_empty() {
        return 0;
    }
    if args.len() == 1 && args[0] == "--self-test" {
        return route_contract_status_self_test();
    }
    eprintln!(
        "route_contract_status.py: error: unrecognized arguments: {}",
        args.join(" ")
    );
    2
}
