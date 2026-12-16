//! Validate the generated edge (HA) configuration fixtures (#3164).
use std::collections::{HashMap, HashSet};
use std::env;
use std::ffi::OsString;
use std::fs;
use std::io::Read;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::{Duration, Instant};
type Res<T> = Result<T, Box<dyn std::error::Error>>;
const ORIGIN: &str = "example.org";
const ADMIN_MATCHER: &str = "@edge_ha_admin_blocked";
const AUTH_MATCHER: &str = "@edge_ha_auth_paths";
const MEET_HTTP_PORT: u32 = 7880;
const CHAT_MATCHER: &str = "@gb_chat_botserver";
const CHAT_VHOST_PATHS: [&str; 5] = ["/api/*", "/ws", "/ws/*", "/ready", "/health"];
const CHAT_VHOST_PROBE_PATHS: [&str; 2] = ["/ready", "/health"];
fn py_repr(value: &str) -> String {
    if value.contains('\'') && !value.contains('"') {
        format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
    } else {
        format!("'{}'", value.replace('\\', "\\\\").replace('\'', "\\'"))
    }
}
fn is_digits(value: &str) -> bool { !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()) }
fn file_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}
fn site_blocks(text: &str) -> Vec<(String, Vec<String>)> {
    let lines: Vec<&str> = text.lines().collect();
    let (mut sites, mut index) = (Vec::new(), 0usize);
    while index < lines.len() {
        let line = lines[index].trim_end();
        let indented = line.starts_with('\t') || line.starts_with(' ') || line.starts_with('(');
        if !(line.ends_with('{') && !indented && line != "{") { index += 1; continue; }
        let host = line.trim_end_matches('{').trim().to_string();
        let mut body = Vec::new();
        index += 1;
        while index < lines.len() && lines[index] != "}" { body.push(lines[index].to_string()); index += 1; }
        sites.push((host, body));
        index += 1;
    }
    sites
}
fn upstream_tokens(line: &str) -> Vec<&str> {
    let rest = line.trim();
    let Some(rest) = rest.strip_prefix("reverse_proxy ") else { return Vec::new() };
    let head = rest.split('{').next().unwrap_or(rest);
    head.split_whitespace().collect()
}
fn upstream_ports(line: &str) -> Vec<String> {
    let mut ports: Vec<String> = upstream_tokens(line).into_iter()
        .map(|t| t.rsplit_once(':').map(|(_, p)| p).unwrap_or(t).to_string()).collect();
    ports.sort();
    ports.dedup();
    ports
}
fn chat_split_errors(host: &str, body: &[String], proxies: &[&String]) -> Vec<String> {
    let mut errors = Vec::new();
    let prefix = format!("{CHAT_MATCHER} path ");
    let matcher = body.iter().find(|l| l.trim().starts_with(&prefix));
    match matcher {
        None => errors.push(format!("{host} serves two upstreams but names no botserver matcher")),
        Some(line) => {
            let declared: Vec<&str> = line.split_once("path ").map(|(_, t)| t.split_whitespace().collect()).unwrap_or_default();
            for required in CHAT_VHOST_PATHS {
                if !declared.contains(&required) { errors.push(format!("{host} does not route {required} to botserver")); }
            }
            if line.trim() != format!("{CHAT_MATCHER} path {}", CHAT_VHOST_PATHS.join(" ")) { errors.push(format!("{host} must publish the botserver matcher verbatim")); }
        }
    }
    if !body.iter().any(|l| l.trim() == format!("handle {CHAT_MATCHER} {{")) { errors.push(format!("{host} has no `handle {CHAT_MATCHER} {{` for botserver")); }
    if !body.iter().any(|l| l.trim() == "handle {") { errors.push(format!("{host} has no catch-all `handle {{` for the UI")); }
    if proxies.len() != 2 {
        errors.push(format!("{host} must carry two reverse_proxy lines (botserver + UI), found {}", proxies.len()));
    } else {
        let sides: HashSet<Vec<String>> = proxies.iter().map(|l| upstream_ports(l.as_str())).collect();
        if sides.len() == 1 { errors.push(format!("{host} sends both the API and the UI to the same upstream")); }
    }
    errors
}
fn check_caddyfile(text: &str) -> Vec<String> {
    let mut errors = Vec::new();
    let braces = text.replace("{uri}", "");
    if braces.matches('{').count() != braces.matches('}').count() { errors.push("unbalanced braces".to_string()); }
    if !text.contains("\tadmin off\n") { errors.push("global block must keep `admin off`".to_string()); }
    if !text.contains("grace_period") { errors.push("global block must set `grace_period`".to_string()); }
    let sites = site_blocks(text);
    if sites.is_empty() { errors.push("no site block rendered".to_string()); }
    let login_host = sites.iter().find(|(h, _)| h.starts_with("login.")).map(|(h, _)| h.clone());
    for (host, body) in &sites {
        let joined = body.join("\n");
        let proxies: Vec<&String> = body.iter().filter(|l| l.trim().starts_with("reverse_proxy ")).collect();
        if host.starts_with("chat.") { errors.extend(chat_split_errors(host, body, &proxies)); }
        else if proxies.len() != 1 { errors.push(format!("{host} must have exactly one reverse_proxy")); }
        let pool = proxies.first().map(|l| upstream_tokens(l.as_str())).unwrap_or_default();
        if pool.is_empty() { errors.push(format!("{host} has no upstream")); }
        for token in &pool {
            if token.contains("://") { errors.push(format!("{host} upstream {token} carries a scheme")); }
            if !token.contains(':') { errors.push(format!("{host} upstream {token} has no port")); }
        }
        if pool.len() > 1 {
            for required in ["lb_try_duration", "fail_duration", "max_fails"] {
                if !joined.contains(required) { errors.push(format!("{host} has {} replicas but no `{required}`", pool.len())); }
            }
        }
        if !joined.contains("flush_interval -1") { errors.push(format!("{host} does not flush streams")); }
        if joined.contains(ADMIN_MATCHER) && !joined.contains(&format!("respond {ADMIN_MATCHER} 403")) { errors.push(format!("{host} has the admin matcher but no 403")); }
        if let Some(login) = &login_host {
            if host == login && joined.contains(&format!("redir {AUTH_MATCHER}")) { errors.push("the login host must not redirect /login".to_string()); }
            if host != login && !host.starts_with("mail-admin.") && !joined.contains(&format!("redir {AUTH_MATCHER} https://{login}{{uri}} 308")) {
                errors.push(format!("{host} does not redirect /login to {login}"));
            }
        }
    }
    errors
}
fn check_chat_vhost(text: &str) -> Vec<String> {
    let mut errors = Vec::new();
    let sites = site_blocks(text);
    if sites.len() != 1 { errors.push(format!("the chat vhost template must publish exactly one host (found {})", sites.len())); }
    for (host, body) in &sites {
        let joined = body.join("\n");
        let matcher = body.iter().find(|l| {
            let s = l.trim();
            s.starts_with('@') && format!("{s} ").contains(" path ")
        });
        let Some(matcher) = matcher else {
            errors.push(format!("{host} has no path matcher: the host is not split"));
            continue;
        };
        let declared: Vec<&str> = matcher.split_once("path ").map(|(_, t)| t.split_whitespace().collect()).unwrap_or_default();
        for required in CHAT_VHOST_PATHS {
            if !declared.contains(&required) {
                let hint = if CHAT_VHOST_PROBE_PATHS.contains(&required) { " — the public path would answer 404 from the UI server" } else { "" };
                errors.push(format!("{host} does not route {required} to botserver{hint}"));
            }
        }
        let proxies: Vec<&String> = body.iter().filter(|l| l.trim().starts_with("reverse_proxy ")).collect();
        if proxies.len() < 2 {
            errors.push(format!("{host} has {} reverse_proxy line(s): the split needs one for botserver and one for the UI", proxies.len()));
        } else {
            let ports: HashSet<Vec<String>> = proxies.iter().map(|l| upstream_ports(l.as_str())).collect();
            if ports.len() == 1 { errors.push(format!("{host} sends both the API and the UI to the same upstream: the split has no effect")); }
        }
        if !body.iter().any(|l| l.trim() == "handle {") { errors.push(format!("{host} has no catch-all `handle {{` for the UI")); }
        if !joined.contains("flush_interval -1") { errors.push(format!("{host} does not flush streams")); }
    }
    errors
}
fn logical_records(text: &str) -> Vec<(String, String, String)> {
    let (mut joined, mut pending): (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with(';') { continue; }
        pending.push(line.trim_start_matches('(').trim().to_string());
        let merged = pending.join(" ");
        if merged.matches('(').count() > merged.matches(')').count() { continue; }
        joined.push(merged.replace('(', " ").replace(')', " "));
        pending.clear();
    }
    if !pending.is_empty() { joined.push(pending.join(" ")); }
    let mut records = Vec::new();
    for text_record in joined {
        let tokens: Vec<&str> = text_record.split_whitespace().collect();
        let Some(first) = tokens.first().copied() else { continue };
        if first.starts_with('$') {
            records.push((first.to_uppercase(), String::new(), tokens.get(1).copied().unwrap_or("").to_string()));
            continue;
        }
        let mut index = 1usize;
        if index < tokens.len() && is_digits(tokens[index]) { index += 1; }
        if index < tokens.len() && tokens[index].eq_ignore_ascii_case("IN") { index += 1; }
        if index >= tokens.len() { records.push((first.to_string(), String::new(), String::new())); continue; }
        records.push((first.to_string(), tokens[index].to_uppercase(), tokens[index + 1..].join(" ")));
    }
    records
}
fn check_zone(text: &str) -> Vec<String> {
    let mut errors = Vec::new();
    let mut origin: Option<String> = None;
    let mut has_ttl = false;
    let mut serial: Option<u128> = None;
    let (mut name_servers, mut addresses) = (0usize, 0usize);
    let mut seen: HashSet<String> = HashSet::new();
    let mut per_name: HashMap<String, usize> = HashMap::new();
    for (owner, rtype, rdata) in logical_records(text) {
        if owner == "$ORIGIN" { origin = Some(rdata.trim_end_matches('.').to_lowercase()); continue; }
        if owner == "$TTL" { has_ttl = true; continue; }
        if rtype == "SOA" {
            let parts: Vec<&str> = rdata.split_whitespace().collect();
            if parts.len() < 3 { errors.push("SOA record is incomplete".to_string()); }
            else if !is_digits(parts[2]) || parts[2].parse::<u128>().map(|v| v == 0).unwrap_or(true) {
                errors.push(format!("SOA serial {} is not a positive number", py_repr(parts[2])));
            } else { serial = parts[2].parse::<u128>().ok(); }
        } else if rtype == "NS" {
            name_servers += 1;
            if !rdata.ends_with('.') { errors.push(format!("NS target {} is not absolute", py_repr(&rdata))); }
        } else if rtype == "A" {
            addresses += 1;
            *per_name.entry(owner.to_lowercase()).or_insert(0) += 1;
            if rdata.parse::<Ipv4Addr>().is_err() {
                errors.push(format!("A record of {} is not an address: {}", py_repr(&owner), py_repr(&rdata)));
            }
            if let Some(zone_origin) = &origin {
                let name = owner.trim_end_matches('.').to_lowercase();
                if name != "@" && name.contains('.') && !name.ends_with(zone_origin) { errors.push(format!("{} is outside the zone {zone_origin}", py_repr(&owner))); }
            }
        } else if rtype.is_empty() {
            errors.push(format!("record without a type: {owner} {rdata}"));
        }
        let key = format!("{}|{}|{}", owner.to_lowercase(), rtype, rdata);
        if seen.contains(&key) { errors.push(format!("duplicate record {owner} {rtype} {rdata}")); }
        seen.insert(key);
    }
    if origin.is_none() { errors.push("zone has no $ORIGIN".to_string()); }
    if !has_ttl { errors.push("zone has no $TTL".to_string()); }
    if serial.is_none() { errors.push("zone has no SOA serial".to_string()); }
    if name_servers == 0 { errors.push("zone has no NS record".to_string()); }
    if addresses == 0 { errors.push("zone has no A record".to_string()); }
    if !per_name.is_empty() && per_name.values().copied().max().unwrap_or(0) < 2 {
        errors.push("no name in the zone resolves to more than one address".to_string());
    }
    errors
}
fn top_level_count(text: &str, key: &str) -> usize {
    let header = format!("{key}:");
    text.lines().filter(|l| l.starts_with(&header)).count()
}
fn nested_value(text: &str, section: &str, key: &str) -> Option<String> {
    let (header, prefix, mut inside) = (format!("{section}:"), format!("{key}:"), false);
    for line in text.lines() {
        if !inside { if line == header { inside = true; } continue; }
        if line.is_empty() || line.starts_with(' ') || line.starts_with('\t') {
            if let Some(rest) = line.trim().strip_prefix(&prefix) { return Some(rest.trim().to_string()); }
            continue;
        }
        inside = false;
    }
    None
}
fn check_meet(text: &str) -> Vec<String> {
    let mut errors = Vec::new();
    if !text.starts_with("# Generated by General Bots") { errors.push("config does not start with the generated marker".to_string()); }
    if top_level_count(text, "port") != 1 || !text.contains(&format!("port: {MEET_HTTP_PORT}")) {
        errors.push(format!("config must declare exactly `port: {MEET_HTTP_PORT}`"));
    }
    if top_level_count(text, "keys") != 1 { errors.push("config must carry exactly one `keys:` block".to_string()); }
    let redis_blocks = top_level_count(text, "redis");
    if redis_blocks > 1 { errors.push("config carries more than one `redis:` block".to_string()); }
    if redis_blocks == 1 {
        let address = nested_value(text, "redis", "address");
        let empty = address.as_deref().map(|a| a.trim_matches('"').trim().is_empty()).unwrap_or(true);
        if empty { errors.push("`redis:` has no address".to_string()); }
        else if let Some(address) = address {
            let unquoted = address.trim_matches('"');
            let (host, port) = unquoted.split_once(':').unwrap_or((unquoted, ""));
            if host.is_empty() || !is_digits(port) {
                errors.push(format!("`redis:` address {} is not host:port", py_repr(&address)));
            } else if port.parse::<u32>().map(|p| p == 0 || p >= 65536).unwrap_or(true) {
                errors.push(format!("`redis:` port {} is out of range", py_repr(port)));
            }
        }
        let redis_pos = text.find("redis:\n").map(|v| v as isize).unwrap_or(-1);
        let log_pos = text.find("logging:\n").map(|v| v as isize).unwrap_or(-1);
        if log_pos == -1 || redis_pos > log_pos { errors.push("`redis:` must precede `logging:`".to_string()); }
    }
    for placeholder in ["CHANGEME", "TODO", "REPLACE_ME"] {
        if text.contains(placeholder) { errors.push(format!("config carries the placeholder {}", py_repr(placeholder))); }
    }
    errors
}
fn which(name: &str) -> Option<PathBuf> {
    let path = env::var_os("PATH")?;
    for dir in env::split_paths(&path) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let executable = candidate.metadata().map(|m| m.permissions().mode() & 0o111 != 0).unwrap_or(false);
                if !executable { continue; }
            }
            return Some(candidate);
        }
    }
    None
}
fn run_external(prog: &Path, args: &[OsString], timeout_secs: u64) -> Result<Option<String>, String> {
    let mut child = Command::new(prog).args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| e.to_string())?;
    let (out_pipe, err_pipe) = (child.stdout.take(), child.stderr.take());
    let out_handle = std::thread::spawn(move || { let mut b = Vec::new(); if let Some(mut p) = out_pipe { let _ = p.read_to_end(&mut b); } b });
    let err_handle = std::thread::spawn(move || { let mut b = Vec::new(); if let Some(mut p) = err_pipe { let _ = p.read_to_end(&mut b); } b });
    let deadline = Instant::now() + Duration::from_secs(timeout_secs);
    let status = loop {
        match child.try_wait().map_err(|e| e.to_string())? {
            Some(status) => break status,
            None => {
                if Instant::now() >= deadline { let _ = child.kill(); let _ = child.wait(); return Err("external validator timed out".to_string()); }
                std::thread::sleep(Duration::from_millis(25));
            }
        }
    };
    let (out, err) = (out_handle.join().unwrap_or_default(), err_handle.join().unwrap_or_default());
    if status.success() { return Ok(None); }
    let (stderr, stdout) = (String::from_utf8_lossy(&err), String::from_utf8_lossy(&out));
    let detail = if !stderr.is_empty() { stderr.trim() } else { stdout.trim() };
    Ok(Some(detail.to_string()))
}
fn external_caddy(path: &Path) -> Result<Vec<String>, String> {
    let Some(binary) = which("caddy") else { return Ok(Vec::new()) };
    let args = vec![
        OsString::from("validate"), OsString::from("--adapter"), OsString::from("caddyfile"),
        OsString::from("--config"), path.as_os_str().to_os_string(),
    ];
    match run_external(&binary, &args, 120)? {
        None => Ok(Vec::new()), Some(detail) => Ok(vec![format!("caddy validate rejected {}: {detail}", file_name(path))]),
    }
}
fn external_zone(path: &Path) -> Result<Vec<String>, String> {
    let Some(binary) = which("named-checkzone") else { return Ok(Vec::new()) };
    let args = vec![OsString::from(ORIGIN), path.as_os_str().to_os_string()];
    match run_external(&binary, &args, 60)? {
        None => Ok(Vec::new()), Some(detail) => Ok(vec![format!("named-checkzone rejected {}: {detail}", file_name(path))]),
    }
}
fn external_available() -> bool { which("caddy").is_some() || which("named-checkzone").is_some() }
struct Paths { root: PathBuf, caddyfile: PathBuf, chat_vhost: PathBuf, zone: PathBuf, meet: PathBuf, rust_tests: PathBuf }
impl Paths {
    fn new() -> Self {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let root = fs::canonicalize(&base).unwrap_or(base);
        let fixture = root.join("botserver/crates/botcorepkg/testdata/edge");
        Self {
            caddyfile: fixture.join("Caddyfile.ha"), chat_vhost: fixture.join("chat-vhost.caddy"),
            zone: fixture.join("example.org.zone"), meet: fixture.join("meet-config.yaml"),
            rust_tests: root.join("botserver/crates/botcorepkg/src/edge_ha_tests.rs"), root,
        }
    }
}
fn orphan_errors(paths: &Paths) -> Res<Vec<String>> {
    if !paths.rust_tests.is_file() {
        let rel = paths.rust_tests.strip_prefix(&paths.root).unwrap_or(&paths.rust_tests);
        return Ok(vec![format!("{} is missing", rel.display())]);
    }
    let tests = fs::read_to_string(&paths.rust_tests)?;
    let mut errors = Vec::new();
    for fixture in [&paths.caddyfile, &paths.chat_vhost, &paths.zone, &paths.meet] {
        let name = file_name(fixture);
        if !tests.contains(&name) { errors.push(format!("{name} is not read by edge_ha_tests.rs")); }
    }
    Ok(errors)
}
fn scan(paths: &Paths) -> Res<Vec<(String, Vec<String>)>> {
    type Checker = fn(&str) -> Vec<String>;
    type Extra = fn(&Path) -> Result<Vec<String>, String>;
    let fixtures: Vec<(&Path, Checker, Option<Extra>)> = vec![
        (&paths.caddyfile, check_caddyfile, Some(external_caddy)),
        (&paths.chat_vhost, check_chat_vhost, None),
        (&paths.zone, check_zone, Some(external_zone)),
        (&paths.meet, check_meet, None),
    ];
    let mut results = Vec::new();
    for (fixture, checker, extra) in fixtures {
        let name = file_name(fixture);
        if !fixture.is_file() {
            results.push((name, vec![format!("missing fixture {}", fixture.display())]));
            continue;
        }
        let mut errors = checker(&fs::read_to_string(fixture)?);
        if let Some(extra) = extra { errors.extend(extra(fixture)?); }
        results.push((name, errors));
    }
    results.push(("testdata".to_string(), orphan_errors(paths)?));
    Ok(results)
}
fn self_test(paths: &Paths) -> Res<ExitCode> {
    let (caddy, chat) = (fs::read_to_string(&paths.caddyfile)?, fs::read_to_string(&paths.chat_vhost)?);
    let (zone, meet) = (fs::read_to_string(&paths.zone)?, fs::read_to_string(&paths.meet)?);
    let filtered: Vec<&str> = zone.lines()
        .filter(|l| *l != "system\tIN\tA\t192.0.2.21" && *l != "chat\tIN\tA\t192.0.2.21").collect();
    let cases: Vec<(&str, String, &str)> = vec![
        ("caddy redirect removed", caddy.replacen(&format!("\tredir {AUTH_MATCHER} https://login.example.org{{uri}} 308\n"), "", 1), "caddy"),
        ("caddy retry removed on two replicas", caddy.replace("\t\tlb_try_duration 5s\n", ""), "caddy"),
        ("chat vhost lost /ready", chat.replacen("/ws/* /ready /health", "/ws/* /health", 1), "chat"),
        ("chat vhost lost /health", chat.replacen("/ws/* /ready /health", "/ws/* /ready", 1), "chat"),
        ("chat vhost lost the botserver split", chat.replacen("@gb_chat_botserver path /api/* /ws /ws/* /ready /health", "@gb_chat_botserver path /api/*", 1), "chat"),
        ("chat vhost sends both sides to one upstream", chat.replacen("reverse_proxy 192.0.2.20:3000 192.0.2.21:3000 {", "reverse_proxy 192.0.2.20:8080 192.0.2.21:8080 {", 1), "chat"),
        ("zone address broken", zone.replace("system\tIN\tA\t192.0.2.21", "system\tIN\tA\tnot-an-address"), "zone"),
        ("zone duplicate record", zone.replace("chat\tIN\tA\t192.0.2.21\n", "chat\tIN\tA\t192.0.2.21\nchat\tIN\tA\t192.0.2.21\n"), "zone"),
        ("redis address removed", meet.replace("  address: \"cache:6379\"\n", ""), "meet"),
        ("zone lost its HA shape", format!("{}\n", filtered.join("\n")), "zone"),
    ];
    let mut failures = 0usize;
    for (name, text, kind) in &cases {
        let checker: fn(&str) -> Vec<String> = match *kind {
            "caddy" => check_caddyfile, "chat" => check_chat_vhost, "zone" => check_zone, _ => check_meet,
        };
        if !checker(text).is_empty() {
            println!("  OK   self-test caught: {name}");
        } else {
            failures += 1;
            println!("  FAIL self-test missed: {name}");
        }
    }
    if failures > 0 {
        println!("check_edge_configs --self-test: FAIL — {failures} case(s) not caught");
        return Ok(ExitCode::from(1));
    }
    println!("check_edge_configs --self-test: OK — {} mutations caught", cases.len());
    Ok(ExitCode::SUCCESS)
}
fn run() -> Res<ExitCode> {
    let args: Vec<String> = env::args().skip(1).collect();
    let paths = Paths::new();
    if args.iter().any(|a| a == "--self-test") { return self_test(&paths); }
    let check_flag = args.iter().any(|a| a == "--check");
    let results = scan(&paths)?;
    let mut failures = 0usize;
    for (name, errors) in &results {
        if errors.is_empty() {
            println!("OK   {name}");
        } else {
            failures += errors.len();
            for error in errors { println!("FAIL {name}: {error}"); }
        }
    }
    let parser = if external_available() { "caddy validate + named-checkzone" } else { "structural parser (no caddy/named-checkzone)" };
    if failures > 0 {
        println!("check_edge_configs: FAIL — {failures} violation(s) [parser: {parser}]");
        return Ok(if check_flag { ExitCode::from(1) } else { ExitCode::SUCCESS });
    }
    println!("check_edge_configs: OK — {} fixture group(s) [parser: {parser}]", results.len());
    Ok(ExitCode::SUCCESS)
}
fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => { eprintln!("check_edge_configs: {error}"); ExitCode::FAILURE }
    }
}
