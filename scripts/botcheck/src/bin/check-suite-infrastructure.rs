//! Report source coverage for the suite modernization inventory (#3655).
//!
//! `--check-reference-apps` also rejects a new app-owned token lookup: every
//! registry app must use GBSecurity/GBSession, unless it is a reviewed
//! SHARED_SESSION_EXCEPTIONS entry with a named child ticket.

use regex::Regex;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str =
    "usage: check-suite-infrastructure [-h] [--check-reference-apps] [--catalog CATALOG]";
const HELP: &str = "Report source coverage for the suite modernization inventory (#3655).\n\n--check-reference-apps also rejects a new app-owned token lookup: every\nregistry app must use GBSecurity/GBSession, unless it is a reviewed\nSHARED_SESSION_EXCEPTIONS entry with a named child ticket.\n\noptions:\n  -h, --help           show this help message and exit\n  --check-reference-apps\n  --catalog CATALOG    Authorized, sanitized catalog JSON to join by ID";
const REFERENCE_APPS: [&str; 31] = [
    "docs", "xrm", "vibe", "slides", "calendar", "sheet", "mail", "drive", "tasks",
    "approvals", "assistant", "automations", "banking", "browser", "canvas", "events",
    "goals", "hr", "integrations", "links", "lists", "memory", "migration", "notes",
    "people", "photos", "plan", "pos", "settings", "terminal", "translation",
];
const SHARED_SESSION_EXCEPTIONS: [(&str, &str); 4] = [
    ("chat", "#3670 left the chat socket path; #3680 owns the focused chat work."),
    ("editor", "#3691 owns the editor session and change-review migration."),
    ("meet", "#3685 owns the Meet recording/signalling credential cleanup."),
    ("minutes", "#3685 owns the Minutes composer and recording credential cleanup."),
];
const AUTH_STORAGE_PATTERN: &str = r#"(?:localStorage|sessionStorage)\s*\.\s*getItem\s*\(\s*['"](?:gb-access-token|gb-ws-token|management_token|token|id_token|gb_token)['"]"#;
const CLIENT_ENTRIES_PATTERN: &str = r#"\{ id: "([^"]+)"[^\n]*?hxGet: "([^"]+)""#;
const SERVER_ENTRIES_PATTERN: &str = r#"\bid:\s*"([^"]+)"[^}]*?\burl:\s*"([^"]+)""#;
const TRANSPORT_ENTRY_PATTERN: &str = r#""([a-z0-9-]+)"\s*:\s*"(htmx-first|hybrid|stateful-exception)""#;
const REGISTRY_ENTRY_PATTERN: &str = r#"\{ id: "([^"]+)""#;
const SIGNAL_PATTERNS: [(&str, &str); 8] = [
    ("commands", r"GBCommands|GBCommandRegistry|data-(?:gb-)?command"),
    ("icons", r"GBIcons|data-icon="), ("theme", r"--id-"),
    ("panes", r"GBFrame|data-gb-pane"), ("requests", r"GBSession|GBSecurity|GBShared"),
    ("lifecycle", r"GBAppLifecycle"), ("feedback", r"GBToasts|GBAppKit"),
    ("chat", r"GBEntityChat"),
];

struct Patterns {
    signals: Vec<(&'static str, Regex)>,
    auth_storage: Regex,
    asset: Regex,
    command: Regex,
    client_entries: Regex,
    server_entries: Regex,
    transport_entry: Regex,
    registry_entry: Regex,
}
fn compile(pattern: &str) -> Result<Regex, String> {
    Regex::new(pattern).map_err(|error| format!("invalid regex {pattern}: {error}"))
}
fn patterns() -> Result<Patterns, String> {
    let mut signals = Vec::new();
    for (label, pattern) in SIGNAL_PATTERNS { signals.push((label, compile(pattern)?)); }
    Ok(Patterns {
        signals,
        auth_storage: compile(AUTH_STORAGE_PATTERN)?,
        asset: compile(r#"(?i)(?:src|href)\s*=\s*['"]([^'"]+)['"]"#)?,
        command: compile(r#"data-gb-command\s*=\s*['"]([a-z][a-z0-9_.-]+)['"]"#)?,
        client_entries: compile(CLIENT_ENTRIES_PATTERN)?,
        server_entries: compile(SERVER_ENTRIES_PATTERN)?,
        transport_entry: compile(TRANSPORT_ENTRY_PATTERN)?,
        registry_entry: compile(REGISTRY_ENTRY_PATTERN)?,
    })
}

enum Json {
    Null,
    Bool(bool),
    Num(String),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}
fn json_from_value(value: &Value) -> Json {
    match value {
        Value::Null => Json::Null, Value::Bool(flag) => Json::Bool(*flag),
        Value::Number(number) => Json::Num(number.to_string()), Value::String(text) => Json::Str(text.clone()),
        Value::Array(items) => Json::Arr(items.iter().map(json_from_value).collect()),
        Value::Object(map) => Json::Obj(
            map.iter().map(|(key, item)| (key.clone(), json_from_value(item))).collect(),
        ),
    }
}
fn write_json_string(text: &str, out: &mut String) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""), '\\' => out.push_str("\\\\"), '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"), '\n' => out.push_str("\\n"), '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}
fn write_pretty(value: &Json, level: usize, out: &mut String) {
    let pad = "  ".repeat(level);
    let child = "  ".repeat(level + 1);
    match value {
        Json::Null => out.push_str("null"), Json::Bool(true) => out.push_str("true"),
        Json::Bool(false) => out.push_str("false"), Json::Num(number) => out.push_str(number),
        Json::Str(text) => write_json_string(text, out),
        Json::Arr(items) if items.is_empty() => out.push_str("[]"),
        Json::Obj(fields) if fields.is_empty() => out.push_str("{}"),
        Json::Arr(items) => {
            out.push_str("[\n");
            for (i, item) in items.iter().enumerate() { out.push_str(&child); write_pretty(item, level + 1, out); out.push_str(if i + 1 == items.len() { "\n" } else { ",\n" }); }
            out.push_str(&pad); out.push(']');
        }
        Json::Obj(fields) => {
            out.push_str("{\n");
            for (i, (key, item)) in fields.iter().enumerate() { out.push_str(&child); write_json_string(key, out); out.push_str(": "); write_pretty(item, level + 1, out); out.push_str(if i + 1 == fields.len() { "\n" } else { ",\n" }); }
            out.push_str(&pad); out.push('}');
        }
    }
}
fn json_pretty(value: &Json) -> String {
    let mut out = String::new();
    write_pretty(value, 0, &mut out);
    out
}
fn read_text(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|error| format!("cannot read {}: {error}", path.display()))
}
fn resolve_root(path: &Path) -> PathBuf {
    let raw = if path.is_absolute() { path.to_path_buf() } else {
        match env::current_dir() { Ok(cwd) => cwd.join(path), Err(_) => path.to_path_buf() }
    };
    match fs::canonicalize(&raw) { Ok(resolved) => resolved, Err(_) => raw }
}
fn path_key(path: &Path) -> Vec<String> {
    path.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect()
}
fn relative_display(root: &Path, path: &Path) -> String {
    match path.strip_prefix(root) {
        Ok(relative) => relative.components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/"),
        Err(_) => path.to_string_lossy().into_owned(),
    }
}
fn url_has_scheme(text: &str) -> bool {
    let mut chars = text.chars();
    if !matches!(chars.next(), Some(c) if c.is_ascii_alphabetic()) { return false; }
    for c in chars {
        if c == ':' { return true; }
        if !(c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')) { return false; }
    }
    false
}
fn parse_url_path(url: &str) -> Option<&str> {
    let no_fragment = match url.find('#') { Some(index) => &url[..index], None => url };
    if url_has_scheme(no_fragment) { return None; }
    if let Some(rest) = no_fragment.strip_prefix("//") {
        let end = rest.find(|c| c == '/' || c == '?').unwrap_or(rest.len());
        if end != 0 { return None; }
        let tail = &rest[end..];
        return Some(&tail[..tail.find('?').unwrap_or(tail.len())]);
    }
    Some(&no_fragment[..no_fragment.find('?').unwrap_or(no_fragment.len())])
}
fn suite_asset(suite: &Path, url: &str) -> Option<PathBuf> {
    let path_part = parse_url_path(url)?;
    if !path_part.starts_with("/suite/") { return None; }
    let suite_canon = fs::canonicalize(suite).ok()?;
    let path = fs::canonicalize(suite.parent()?.join(path_part.trim_start_matches('/'))).ok()?;
    if !path.starts_with(&suite_canon) { return None; }
    if path.strip_prefix(&suite_canon).ok()?.components().any(|c| c.as_os_str() == "vendor") { return None; }
    let extension = path.extension().and_then(|value| value.to_str())?;
    if !matches!(extension, "js" | "css" | "html") || !path.is_file() { return None; }
    Some(path)
}
fn valid_app_id(app_id: &str) -> bool {
    let mut chars = app_id.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_lowercase())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
}
fn collect_files(dir: &Path, files: &mut BTreeSet<PathBuf>, skip_vendor: bool, js_only: bool)
    -> Result<(), std::io::Error> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let file_type = entry.file_type()?;
        if file_type.is_dir() {
            if skip_vendor && entry.file_name().to_string_lossy().as_ref() == "vendor" { continue; }
            collect_files(&path, files, skip_vendor, js_only)?;
        } else if file_type.is_file() || (file_type.is_symlink() && path.is_file()) {
            let name = entry.file_name().to_string_lossy().into_owned();
            let matched = if js_only { name.ends_with(".js") } else { name.ends_with(".js") || name.ends_with(".css") || name.ends_with(".html") };
            if matched { files.insert(path); }
        }
    }
    Ok(())
}
fn source_files(root: &Path, patterns: &Patterns, app_id: &str, routes: &[&str])
    -> Result<Vec<PathBuf>, String> {
    let suite = root.join("botui/ui/suite");
    let mut found = BTreeSet::new();
    if valid_app_id(app_id) {
        let directory = suite.join(app_id);
        if directory.is_dir() {
            collect_files(&directory, &mut found, true, false)
                .map_err(|error| format!("cannot list {}: {error}", directory.display()))?;
        }
    }
    for route in routes {
        if let Some(fragment) = suite_asset(&suite, route) {
            let text = read_text(&fragment)?;
            found.insert(fragment);
            for captures in patterns.asset.captures_iter(&text) {
                if let Some(url) = captures.get(1) {
                    if let Some(asset) = suite_asset(&suite, url.as_str()) { found.insert(asset); }
                }
            }
        }
    }
    let mut files: Vec<PathBuf> = found.into_iter().collect();
    files.sort_by_key(|path| path_key(path));
    Ok(files)
}
fn registry_section(source: &str) -> Option<&str> {
    let after = source.split_once("const APPS_REGISTRY = [")?.1;
    Some(match after.split_once("];") { Some((before, _)) => before, None => after })
}
fn load_transports(root: &Path, patterns: &Patterns)
    -> Result<(BTreeSet<String>, BTreeMap<String, String>), String> {
    read_text(&root.join("botserver/.product"))?;
    let transport_source = read_text(&root.join("botui/ui/suite/js/app-transport.js"))?;
    let mut transports = BTreeMap::new();
    for captures in patterns.transport_entry.captures_iter(&transport_source) {
        if let (Some(id), Some(kind)) = (captures.get(1), captures.get(2)) {
            transports.insert(id.as_str().to_string(), kind.as_str().to_string());
        }
    }
    let registry_source = read_text(&root.join("botui/ui/suite/js/window-manager/01_registry.js"))?;
    let mut ids = BTreeSet::new();
    if let Some(section) = registry_section(&registry_source) {
        for captures in patterns.registry_entry.captures_iter(section) {
            if let Some(id) = captures.get(1) { ids.insert(id.as_str().to_string()); }
        }
    }
    Ok((ids, transports))
}
fn signal_paths(content: &[(String, String)], pattern: &Regex) -> Json {
    Json::Arr(content.iter().filter(|(_, source)| pattern.is_match(source))
        .map(|(relative, _)| Json::Str(relative.clone())).collect())
}
fn inventory(root: &Path, patterns: &Patterns, catalog: &Value) -> Result<Vec<Json>, String> {
    let (ids, transports) = load_transports(root, patterns)?;
    let registry_source = read_text(&root.join("botui/ui/suite/js/window-manager/01_registry.js"))?;
    let section = registry_section(&registry_source)
        .ok_or_else(|| "registry file is missing APPS_REGISTRY".to_string())?;
    let mut client = BTreeMap::new();
    for captures in patterns.client_entries.captures_iter(section) {
        if let (Some(id), Some(route)) = (captures.get(1), captures.get(2)) { client.insert(id.as_str().to_string(), route.as_str().to_string()); }
    }
    let server_dir = root.join("botserver/src/apps/registry");
    let mut server_files: Vec<PathBuf> = match fs::read_dir(&server_dir) {
        Ok(entries) => entries.flatten().map(|entry| entry.path()).filter(|path| {
            let name = match path.file_name() { Some(v) => v.to_string_lossy().into_owned(), None => return false };
            path.is_file() && name.starts_with("entries") && name.ends_with(".rs")
        }).collect(),
        Err(_) => Vec::new(),
    };
    server_files.sort_by_key(|path| path_key(path));
    let mut server = BTreeMap::new();
    for path in server_files {
        let text = read_text(&path)?;
        for captures in patterns.server_entries.captures_iter(&text) {
            if let (Some(id), Some(route)) = (captures.get(1), captures.get(2)) { server.insert(id.as_str().to_string(), route.as_str().to_string()); }
        }
    }
    let client_ids: BTreeSet<String> = client.keys().cloned().collect();
    if ids != client_ids { return Err("Every static suite entry must declare an inventory launch route.".to_string()); }
    let app_values: &[Value] = match catalog.get("apps") {
        None => &[], Some(Value::Array(list)) => list.as_slice(),
        Some(_) => return Err("catalog 'apps' must be an array".to_string()),
    };
    let mut deployed: BTreeMap<String, &Value> = BTreeMap::new();
    for app in app_values {
        let id = app.get("id").and_then(Value::as_str).ok_or_else(|| "catalog app is missing a string 'id'".to_string())?;
        deployed.insert(id.to_string(), app);
    }
    let mut all_ids = BTreeSet::new();
    all_ids.extend(client.keys().cloned()); all_ids.extend(server.keys().cloned()); all_ids.extend(deployed.keys().cloned());
    let mut results = Vec::new();
    for app_id in all_ids {
        let embedded = client.get(&app_id).cloned();
        let catalog_source = server.get(&app_id).cloned();
        let live = deployed.get(&app_id).copied();
        let live_url = live.and_then(|value| value.get("url"))
            .and_then(Value::as_str).map(str::to_string);
        let mut routes: Vec<&str> = Vec::new();
        for route in [embedded.as_deref(), catalog_source.as_deref(), live_url.as_deref()] {
            if let Some(value) = route {
                if !value.is_empty() { routes.push(value); }
            }
        }
        let sources = source_files(root, patterns, &app_id, &routes)?;
        let mut content: Vec<(String, String)> = Vec::new();
        for path in sources {
            let relative = relative_display(root, &path);
            content.push((relative, read_text(&path)?));
        }
        let mut command_ids = BTreeSet::new();
        for (_, source) in &content {
            for captures in patterns.command.captures_iter(source) {
                if let Some(command) = captures.get(1) {
                    command_ids.insert(command.as_str().to_string());
                }
            }
        }
        let mut signal_fields: Vec<(String, Json)> = patterns.signals.iter()
            .map(|(label, pattern)| (label.to_string(), signal_paths(&content, pattern))).collect();
        signal_fields.push(("local_credential_lookup".to_string(),
            signal_paths(&content, &patterns.auth_storage)));
        let live_catalog = match live {
            None => Json::Null,
            Some(value) => Json::Obj(
                ["url", "launcher_visibility", "enabled", "compiled", "available", "commands"]
                    .iter().map(|key| {
                        let item = match value.get(*key) { Some(field) => json_from_value(field), None => Json::Null };
                        ((*key).to_string(), item)
                    }).collect(),
            ),
        };
        results.push(Json::Obj(vec![
            ("id".to_string(), Json::Str(app_id.clone())),
            ("embedded_route".to_string(), embedded.map_or(Json::Null, Json::Str)),
            ("catalog_source_route".to_string(), catalog_source.map_or(Json::Null, Json::Str)),
            ("transport".to_string(), Json::Str(transports.get(&app_id)
                .map(String::as_str).unwrap_or("unreviewed").to_string())),
            ("live_catalog".to_string(), live_catalog),
            ("static_toolbar_command_ids".to_string(),
                Json::Arr(command_ids.into_iter().map(Json::Str).collect())),
            ("signals".to_string(), Json::Obj(signal_fields)),
            ("runtime_role_and_data_scope".to_string(),
                Json::Str("requires server and UAT review (#3663)".to_string())),
        ]));
    }
    Ok(results)
}
fn check_reference_apps(root: &Path, patterns: &Patterns) -> Result<ExitCode, String> {
    let suite = root.join("botui/ui/suite");
    let mut matches = Vec::new();
    for app_id in REFERENCE_APPS {
        let directory = suite.join(app_id);
        let mut found = BTreeSet::new();
        if directory.is_dir() {
            collect_files(&directory, &mut found, false, true)
                .map_err(|error| format!("cannot list {}: {error}", directory.display()))?;
        }
        let mut files: Vec<PathBuf> = found.into_iter().collect();
        files.sort_by_key(|path| path_key(path));
        for path in files {
            if patterns.auth_storage.is_match(&read_text(&path)?) { matches.push(relative_display(root, &path)); }
        }
    }
    if !matches.is_empty() {
        eprintln!("Use shared session credentials in: {}", matches.join(", "));
        return Ok(ExitCode::FAILURE);
    }
    let loaded = load_transports(root, patterns)?;
    let ids = loaded.0;
    let mut unreviewed = Vec::new();
    for app_id in &ids {
        if REFERENCE_APPS.contains(&app_id.as_str())
            || SHARED_SESSION_EXCEPTIONS.iter().any(|(key, _)| *key == app_id.as_str()) { continue; }
        for path in source_files(root, patterns, app_id, &[])? {
            if path.extension().and_then(|value| value.to_str()) != Some("js") { continue; }
            if patterns.auth_storage.is_match(&read_text(&path)?) { unreviewed.push(relative_display(root, &path)); }
        }
    }
    if !unreviewed.is_empty() {
        eprintln!("New app-owned credential lookups need a reviewed #3655 exception: {}", unreviewed.join(", "));
        return Ok(ExitCode::FAILURE);
    }
    Ok(ExitCode::SUCCESS)
}
fn usage_error(message: &str) -> ExitCode {
    eprintln!("{USAGE}");
    eprintln!("check-suite-infrastructure: error: {message}");
    ExitCode::from(2)
}
fn run() -> Result<ExitCode, String> {
    let guard_patterns = patterns()?;
    let mut args = env::args_os().skip(1);
    let mut check_reference = false;
    let mut catalog: Option<PathBuf> = None;
    while let Some(raw) = args.next() {
        let argument = match raw.to_str() { Some(text) => text, None => return Ok(usage_error("arguments must be valid UTF-8")) };
        match argument {
            "-h" | "--help" => { println!("{HELP}"); return Ok(ExitCode::SUCCESS); }
            "--check-reference-apps" => check_reference = true,
            "--catalog" => match args.next() {
                Some(value) => catalog = Some(PathBuf::from(value)),
                None => return Ok(usage_error("argument --catalog: expected one argument")),
            },
            other => match other.strip_prefix("--catalog=") {
                Some(value) => catalog = Some(PathBuf::from(value)),
                None => return Ok(usage_error(&format!("unrecognized arguments: {other}"))),
            },
        }
    }
    let root = resolve_root(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."));
    if check_reference { return check_reference_apps(&root, &guard_patterns); }
    let catalog_value = match catalog {
        Some(path) => { let text = read_text(&path)?; serde_json::from_str::<Value>(&text).map_err(|error| error.to_string())? }
        None => Value::Object(serde_json::Map::new()),
    };
    if !catalog_value.is_object() { return Err("catalog must be a JSON object".to_string()); }
    let items = inventory(&root, &guard_patterns, &catalog_value)?;
    println!("{}", json_pretty(&Json::Arr(items)));
    Ok(ExitCode::SUCCESS)
}
fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
#[path = "check_suite_infrastructure/slides_ux_tests.rs"]
mod slides_ux_contract_tests;
