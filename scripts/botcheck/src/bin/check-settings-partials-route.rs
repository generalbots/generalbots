//! #2935 criterion 3 — Settings partials route guard (standalone, CI-callable).
//!
//! Two modes:
//!
//! * Offline (default): pin the source chain that decides whether the thirteen
//!   `/suite/settings/partials/*.html` requests are 200 or 404 in a deployment:
//!   the thirteen shipped files, the exact clean URLs in the Settings boot
//!   document, the botui `/suite/:dir/partials/*path` proxy to botserver, the
//!   botserver `ServeDir` rooted at `BOTUI_PATH`, and the whole-suite-tree
//!   release packaging. A stale/unset `BOTUI_PATH` on a host is the documented
//!   root cause of the source-vs-host gap; the offline checks make that chain
//!   visible.
//! * Live (`--base-url`): request the same thirteen URLs over HTTP and require
//!   200 with `text/html` (zero 404s) — the smoke test CI runs against a
//!   started suite. Requests go through botui, exercising the proxy chain end
//!   to end.
//!
//! This guard is intentionally standalone: it is not registered in
//! `scripts/prod_readiness_gates.py`. CI invokes it directly.
//!
//! Usage:
//!     check-settings-partials-route
//!     check-settings-partials-route --base-url http://127.0.0.1:3000
//!
//! Exit codes: 0 = every check passed, 1 = at least one check failed,
//! 2 = usage error.

use std::env;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

const BOOT_PARTIALS: &[&str] = &[
    "00_sidebar.html",
    "01_profile_security.html",
    "06_dialogs.html",
    "07_os.html",
    "08_shared_links.html",
    "10_system.html",
    "12_model.html",
    "17_limits.html",
    "13_instructions.html",
    "14_shortcuts.html",
    "15_os_appliance.html",
    "16_protection.html",
    "18_agent_runtime.html",
    "19_licenses.html",
    "20_sandbox.html",
];
const BOOT_PREFIX: &str = "/suite/settings/partials/";

struct Paths {
    root: PathBuf,
    partial_dir: PathBuf,
    index: PathBuf,
    registry: PathBuf,
    ui_router: PathBuf,
    proxy: PathBuf,
    axum: PathBuf,
    linux_pkg: PathBuf,
    release: PathBuf,
}

impl Paths {
    fn new() -> Self {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        Self {
            partial_dir: root.join("botui/ui/suite/settings/partials"),
            index: root.join("botui/ui/suite/settings/index.html"),
            registry: root.join("botui/ui/suite/js/window-manager/01_registry.js"),
            ui_router: root.join("botui/src/ui_server/mod.rs"),
            proxy: root.join("botui/src/ui_server/proxy.rs"),
            axum: root.join("botserver/src/main_module/server/run_axum_server.rs"),
            linux_pkg: root.join("desktop/linux/package.sh"),
            release: root.join(".github/workflows/release.yml"),
            root,
        }
    }
}

struct Guard {
    failures: Vec<String>,
}

impl Guard {
    fn new() -> Self {
        Self {
            failures: Vec::new(),
        }
    }

    fn check(&mut self, label: &str, condition: bool, detail: &str) {
        if condition {
            println!("[PASS] {label}");
        } else {
            self.failures.push(label.to_string());
            let suffix = if detail.is_empty() {
                String::new()
            } else {
                format!(" — {detail}")
            };
            println!("[FAIL] {label}{suffix}");
        }
    }
}

fn read(path: &Path) -> Result<String, std::io::Error> {
    fs::read_to_string(path)
}

fn partial_refs(src: &str) -> Vec<String> {
    let marker = format!("hx-get=\"{BOOT_PREFIX}");
    let mut refs = Vec::new();
    let mut at = 0usize;
    loop {
        let rest = match src.get(at..) {
            Some(rest) => rest,
            None => return refs,
        };
        let start = match rest.find(&marker) {
            Some(offset) => at + offset,
            None => return refs,
        };
        let after = start + marker.len();
        let tail = src.get(after..).unwrap_or("");
        match tail.find('"') {
            None => {
                refs.push("<unterminated hx-get>".to_string());
                return refs;
            }
            Some(offset) => {
                let end = after + offset;
                let value = src.get(after..end).unwrap_or("");
                refs.push(format!("{BOOT_PREFIX}{value}"));
                at = end + 1;
            }
        }
    }
}

fn count_in(src: &str, needle: &str) -> usize {
    src.matches(needle).count()
}

fn py_list(items: &[String]) -> String {
    let rendered: Vec<String> = items
        .iter()
        .map(|item| format!("'{}'", item.replace('\\', "\\\\").replace('\'', "\\'")))
        .collect();
    format!("[{}]", rendered.join(", "))
}

fn check_shipped_files(paths: &Paths, guard: &mut Guard) -> Result<(), std::io::Error> {
    guard.check(
        "#2935 the issue partials plus the gbgov/gblite tabs",
        BOOT_PARTIALS.len() == 15,
        "",
    );
    for name in BOOT_PARTIALS {
        let path = paths.partial_dir.join(name);
        if !path.is_file() {
            guard.check(&format!("#2935 partial {name} ships"), false, "file missing");
            continue;
        }
        let body = read(&path)?;
        let len = body.chars().count();
        guard.check(
            &format!("#2935 partial {name} ships as non-trivial HTML"),
            len > 500 && body.contains('<') && body.contains('>'),
            &format!("{len} bytes"),
        );
    }
    Ok(())
}

fn collect_html_files(dir: &Path, out: &mut Vec<PathBuf>) {
    if !dir.is_dir() {
        return;
    }
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_html_files(&path, out);
        } else if path.is_file() {
            let is_html = path
                .file_name()
                .map(|name| name.to_string_lossy().ends_with(".html"))
                .unwrap_or(false);
            if is_html {
                out.push(path);
            }
        }
    }
}

fn check_boot_urls(paths: &Paths, guard: &mut Guard) -> Result<(), std::io::Error> {
    let index = read(&paths.index)?;
    let refs = partial_refs(&index);
    let expected: Vec<String> = BOOT_PARTIALS
        .iter()
        .map(|name| format!("{BOOT_PREFIX}{name}"))
        .collect();
    guard.check(
        "#2935 boot document issues exactly fifteen partial requests",
        refs.len() == 15,
        &format!("found {}: {}", refs.len(), py_list(&refs)),
    );
    let mut unique = std::collections::BTreeSet::new();
    for url in &refs {
        unique.insert(url.as_str());
    }
    guard.check(
        "#2935 boot document requests each partial once",
        unique.len() == refs.len(),
        "",
    );
    for url in &expected {
        guard.check(
            &format!("#2935 boot document keeps {url}"),
            refs.iter().any(|candidate| candidate == url),
            "",
        );
    }
    for url in &refs {
        guard.check(
            &format!("#2935 no stale or renamed boot partial {url}"),
            expected.iter().any(|candidate| candidate == url),
            "",
        );
        guard.check(
            &format!("#2935 no ?v= query on partial {url}"),
            !url.contains('?'),
            "",
        );
    }

    let registry = read(&paths.registry)?;
    let entry = registry
        .lines()
        .find(|line| line.contains("id: \"settings\""))
        .unwrap_or("");
    guard.check(
        "#2935 Settings deep link fetches the boot document",
        entry.contains("hxGet: \"/suite/settings/index.html\""),
        entry.trim(),
    );

    let mut html_files = Vec::new();
    collect_html_files(&paths.root.join("botui/ui/suite/settings"), &mut html_files);
    html_files.sort();
    for path in html_files {
        let source = read(&path)?;
        let file_name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        for url in partial_refs(&source) {
            guard.check(
                &format!("#2935 no query string on {url} in {file_name}"),
                !url.contains('?'),
                "",
            );
            let name = url.get(BOOT_PREFIX.len()..).unwrap_or("");
            guard.check(
                &format!("#2935 {url} referenced by {file_name} resolves"),
                (paths.partial_dir.join(name)).is_file(),
                "",
            );
        }
    }
    Ok(())
}

fn find_index(text: &str, needle: &str) -> i64 {
    match text.find(needle) {
        Some(index) => index as i64,
        None => -1,
    }
}

fn check_serving_chain(paths: &Paths, guard: &mut Guard) -> Result<(), std::io::Error> {
    let ui = read(&paths.ui_router)?;
    let generic = ".route(\"/suite/:dir/partials/*path\", any(proxy_api))";
    let count = count_in(&ui, generic);
    guard.check(
        "#2935 both ui_server branches proxy /suite/:dir/partials/*path",
        count == 2,
        &format!("found {count}"),
    );
    guard.check(
        "#2935 SUITE_DIRS gets an explicit partials proxy route",
        ui.contains("for dir in SUITE_DIRS")
            && ui.contains(".route(&format!(\"/suite/{dir}/partials/*path\"), any(proxy_api))"),
        "",
    );
    guard.check(
        "#2935 proxy/serve precedence is documented in source",
        ui.contains("matchit ranks static segments"),
        "",
    );

    let proxy = read(&paths.proxy)?;
    guard.check(
        "#2935 botui forwards requests to botserver",
        proxy.contains("pub async fn proxy_api(") && proxy.contains("state.client.base_url()"),
        "",
    );

    let axum = read(&paths.axum)?;
    let mount = ".nest_service(\"/suite\", ServeDir::new(&ui_path))";
    guard.check(
        "#2935 botserver static router reads BOTUI_PATH",
        axum.contains("pub(super) fn build_base_router(")
            && axum.contains("std::env::var(\"BOTUI_PATH\")")
            && axum.contains("let ui_path_exists"),
        "",
    );
    guard.check(
        "#2935 /suite is served by ServeDir from BOTUI_PATH",
        axum.contains(mount),
        "",
    );
    guard.check(
        "#2935 path-existence check gates the ServeDir mount",
        find_index(&axum, "let ui_path_exists") < find_index(&axum, mount),
        "",
    );
    guard.check(
        "#2935 effective UI root is logged for diagnosis",
        axum.contains("Serving UI from external folder"),
        "",
    );
    Ok(())
}

fn check_packaging(paths: &Paths, guard: &mut Guard) -> Result<(), std::io::Error> {
    let pkg = read(&paths.linux_pkg)?;
    let linux_line = pkg
        .lines()
        .find(|line| line.contains("\"$ROOT/botui/ui/suite\""))
        .unwrap_or("");
    guard.check(
        "#2935 Linux packaging recursively copies the whole suite tree",
        linux_line.contains("cp -a") && linux_line.contains("\"$DEST/ui/suite\""),
        linux_line.trim(),
    );

    let release = read(&paths.release)?;
    guard.check(
        "#2935 Linux release payload contains the full suite tree",
        release.contains("cp -a botui/ui/suite  dist/payload/ui/suite"),
        "",
    );
    guard.check(
        "#2935 Windows release payload recursively copies the suite tree",
        release.contains("Copy-Item -Recurse botui/ui/suite  dist/payload/ui/suite"),
        "",
    );
    guard.check(
        "#2935 CI smoke test points botserver at the packaged suite root",
        release.contains("BOTUI_PATH=\"$PWD/ui/suite\""),
        "",
    );
    Ok(())
}

struct Fetched {
    status: u16,
    content_type: String,
    body_len: usize,
}

fn parse_http_url(url: &str) -> Result<(String, u16, String), ()> {
    let rest = match url.strip_prefix("http://") {
        Some(rest) => rest,
        None => {
            let lower = url.to_ascii_lowercase();
            if lower.starts_with("http://") {
                url.get(7..).unwrap_or("")
            } else {
                return Err(());
            }
        }
    };
    let authority_end = rest
        .find(|ch| ch == '/' || ch == '?' || ch == '#')
        .unwrap_or(rest.len());
    let authority = rest.get(..authority_end).unwrap_or("");
    if authority.is_empty() {
        return Err(());
    }
    let remainder = rest.get(authority_end..).unwrap_or("");
    let mut path = if remainder.is_empty() {
        "/".to_string()
    } else if remainder.starts_with('/') {
        remainder.to_string()
    } else {
        format!("/{remainder}")
    };
    if let Some(hash) = path.find('#') {
        path.truncate(hash);
    }

    let (host, port) = if let Some(after_bracket) = authority.strip_prefix('[') {
        let close = after_bracket.find(']').ok_or(())?;
        let host = after_bracket.get(..close).unwrap_or("").to_string();
        let tail = after_bracket.get(close + 1..).unwrap_or("");
        let port = if let Some(port_str) = tail.strip_prefix(':') {
            port_str.parse::<u16>().map_err(|_| ())?
        } else if tail.is_empty() {
            80
        } else {
            return Err(());
        };
        (host, port)
    } else if let Some((host, port_str)) = authority.rsplit_once(':') {
        let port = port_str.parse::<u16>().map_err(|_| ())?;
        (host.to_string(), port)
    } else {
        (authority.to_string(), 80)
    };
    if host.is_empty() {
        return Err(());
    }
    Ok((host, port, path))
}

fn resolve_location(base: &str, location: &str) -> String {
    let loc = location.trim();
    if loc.starts_with("http://") || loc.starts_with("https://") {
        return loc.to_string();
    }
    let scheme_end = match base.find("://") {
        Some(index) => index,
        None => return loc.to_string(),
    };
    let after_scheme = scheme_end + 3;
    if loc.starts_with("//") {
        let scheme = base.get(..scheme_end).unwrap_or("http");
        return format!("{scheme}:{loc}");
    }
    let authority_end = base
        .get(after_scheme..)
        .and_then(|rest| rest.find('/').map(|offset| after_scheme + offset))
        .unwrap_or(base.len());
    let origin = base.get(..authority_end).unwrap_or(base);
    if loc.starts_with('/') {
        return format!("{origin}{loc}");
    }
    let base_path = base.get(authority_end..).unwrap_or("/");
    let base_path = match base_path.find('?') {
        Some(index) => base_path.get(..index).unwrap_or(base_path),
        None => base_path,
    };
    let dir = match base_path.rfind('/') {
        Some(index) => base_path.get(..=index).unwrap_or("/"),
        None => "/",
    };
    format!("{origin}{dir}{loc}")
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn decode_chunked(body: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut index = 0usize;
    loop {
        let remaining = match body.get(index..) {
            Some(remaining) => remaining,
            None => break,
        };
        let line_end = match find_bytes(remaining, b"\r\n") {
            Some(position) => position,
            None => break,
        };
        let size_line = match remaining.get(..line_end) {
            Some(line) => line,
            None => break,
        };
        let size_text = match std::str::from_utf8(size_line) {
            Ok(text) => text,
            Err(_) => break,
        };
        let size_token = size_text.split(';').next().unwrap_or("").trim();
        let size = match usize::from_str_radix(size_token, 16) {
            Ok(size) => size,
            Err(_) => break,
        };
        index += line_end + 2;
        if size == 0 {
            break;
        }
        let chunk_start = index;
        let chunk_end = match chunk_start.checked_add(size) {
            Some(end) => end,
            None => break,
        };
        match body.get(chunk_start..chunk_end) {
            Some(chunk) => out.extend_from_slice(chunk),
            None => break,
        }
        index = chunk_end;
        if body
            .get(index..index.saturating_add(2))
            .map(|slice| slice == b"\r\n")
            .unwrap_or(false)
        {
            index += 2;
        }
    }
    out
}

fn declared_body_len(raw_body: &[u8], header_value: &dyn Fn(&str) -> Option<String>) -> usize {
    match header_value("content-length").and_then(|value| value.parse::<usize>().ok()) {
        Some(length) => raw_body.len().min(length),
        None => raw_body.len(),
    }
}

enum FetchOutcome {
    Response(Fetched),
    HttpError(u16),
    Network(&'static str),
}

fn fetch_with_redirects(url: &str, depth: usize) -> FetchOutcome {
    let (host, port, path) = match parse_http_url(url) {
        Ok(parsed) => parsed,
        Err(()) => return FetchOutcome::Network("URLError"),
    };
    let addresses = match (host.as_str(), port).to_socket_addrs() {
        Ok(addresses) => addresses,
        Err(_) => return FetchOutcome::Network("URLError"),
    };
    let mut stream = None;
    for address in addresses {
        if let Ok(connected) = TcpStream::connect_timeout(&address, Duration::from_secs(10)) {
            stream = Some(connected);
            break;
        }
    }
    let mut stream = match stream {
        Some(stream) => stream,
        None => return FetchOutcome::Network("URLError"),
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    let host_header = if host.contains(':') {
        format!("[{host}]:{port}")
    } else if port == 80 {
        host.clone()
    } else {
        format!("{host}:{port}")
    };
    let request = format!(
        "GET {path} HTTP/1.1\r\nHost: {host_header}\r\nUser-Agent: gb-settings-route-guard\r\nCache-Control: no-cache\r\nAccept: */*\r\nConnection: close\r\n\r\n"
    );
    if stream.write_all(request.as_bytes()).is_err() {
        return FetchOutcome::Network("URLError");
    }
    let _ = stream.flush();
    let mut raw = Vec::new();
    if stream.read_to_end(&mut raw).is_err() {
        return FetchOutcome::Network("URLError");
    }
    let (header_end, separator_len) = match find_bytes(&raw, b"\r\n\r\n") {
        Some(position) => (position, 4usize),
        None => match find_bytes(&raw, b"\n\n") {
            Some(position) => (position, 2usize),
            None => return FetchOutcome::Network("URLError"),
        },
    };
    let header_bytes = raw.get(..header_end).unwrap_or(&[]);
    let header_text = String::from_utf8_lossy(header_bytes);
    let mut lines = header_text.split('\n');
    let status_line = lines.next().unwrap_or("");
    let status = match status_line
        .split_whitespace()
        .nth(1)
        .and_then(|token| token.parse::<u16>().ok())
    {
        Some(status) => status,
        None => return FetchOutcome::Network("URLError"),
    };
    let mut headers: Vec<(String, String)> = Vec::new();
    for line in lines {
        let line = line.trim_end_matches('\r');
        if let Some((name, value)) = line.split_once(':') {
            headers.push((name.trim().to_ascii_lowercase(), value.trim().to_string()));
        }
    }
    let header_value = |lookup: &str| -> Option<String> {
        headers
            .iter()
            .find(|(name, _)| name == lookup)
            .map(|(_, value)| value.clone())
    };

    if matches!(status, 301 | 302 | 303 | 307 | 308) {
        if let Some(location) = header_value("location") {
            if depth >= 10 {
                return FetchOutcome::HttpError(status);
            }
            let next = resolve_location(url, &location);
            return fetch_with_redirects(&next, depth + 1);
        }
    }
    if !(200..300).contains(&status) {
        return FetchOutcome::HttpError(status);
    }
    let body_start = header_end + separator_len;
    let raw_body = raw.get(body_start..).unwrap_or(&[]);
    let body_len = if let Some(encoding) = header_value("transfer-encoding") {
        if encoding.to_ascii_lowercase().contains("chunked") {
            decode_chunked(raw_body).len()
        } else {
            declared_body_len(raw_body, &header_value)
        }
    } else {
        declared_body_len(raw_body, &header_value)
    };
    let content_type = header_value("content-type").unwrap_or_default();
    FetchOutcome::Response(Fetched {
        status,
        content_type,
        body_len,
    })
}

fn check_live(base_url: &str, guard: &mut Guard) {
    let trimmed = base_url.trim_end_matches('/');
    let base = format!("{trimmed}/");
    for name in BOOT_PARTIALS {
        let path = format!("{BOOT_PREFIX}{name}");
        let relative = path.trim_start_matches('/');
        let target = format!("{base}{relative}");
        match fetch_with_redirects(&target, 0) {
            FetchOutcome::Response(fetched) => {
                let content_type_display = if fetched.content_type.is_empty() {
                    "-".to_string()
                } else {
                    fetched.content_type.clone()
                };
                guard.check(
                    &format!("#2935 live {path} returns 200 text/html (not 404)"),
                    fetched.status == 200
                        && fetched.content_type.starts_with("text/html")
                        && fetched.body_len > 500,
                    &format!(
                        "status={} content-type={} bytes={}",
                        fetched.status, content_type_display, fetched.body_len
                    ),
                );
            }
            FetchOutcome::HttpError(status) => {
                guard.check(
                    &format!("#2935 live {path} returns 200 text/html (not 404)"),
                    false,
                    &format!("status={status} content-type=- bytes=0"),
                );
            }
            FetchOutcome::Network(kind) => {
                guard.check(
                    &format!("#2935 live {path} reachable"),
                    false,
                    kind,
                );
            }
        }
    }
}

fn usage_error(message: &str) -> ExitCode {
    eprintln!("usage: check-settings-partials-route [--base-url URL]");
    eprintln!("check-settings-partials-route: error: {message}");
    ExitCode::from(2)
}

fn print_help() {
    println!("usage: check-settings-partials-route [--base-url URL]");
    println!();
    println!("#2935 criterion 3 — Settings partials route guard (standalone, CI-callable).");
    println!();
    println!("options:");
    println!("  --base-url URL  suite origin (port 3000) to smoke-test the thirteen partial URLs live");
    println!("  -h, --help      show this help message and exit");
}

fn run() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let paths = Paths::new();
    let args: Vec<String> = env::args().skip(1).collect();
    let mut base_url: Option<String> = None;
    let mut index = 0usize;
    while index < args.len() {
        let arg = match args.get(index) {
            Some(arg) => arg.as_str(),
            None => break,
        };
        match arg {
            "-h" | "--help" => {
                print_help();
                return Ok(ExitCode::SUCCESS);
            }
            "--base-url" => {
                index += 1;
                match args.get(index) {
                    Some(value) => base_url = Some(value.clone()),
                    None => return Ok(usage_error("argument --base-url: expected one argument")),
                }
            }
            other => {
                if let Some(value) = other.strip_prefix("--base-url=") {
                    base_url = Some(value.to_string());
                } else {
                    return Ok(usage_error(&format!("unrecognized arguments: {other}")));
                }
            }
        }
        index += 1;
    }

    let mut guard = Guard::new();
    check_shipped_files(&paths, &mut guard)?;
    check_boot_urls(&paths, &mut guard)?;
    check_serving_chain(&paths, &mut guard)?;
    check_packaging(&paths, &mut guard)?;
    if let Some(url) = base_url.as_deref() {
        if !url.is_empty() {
            check_live(url, &mut guard);
        }
    }

    let total = guard.failures.len();
    println!("{}", "-".repeat(70));
    println!(
        "#2935 Settings route guard: {} ({} failure(s))",
        if total == 0 { "OK" } else { "FAILED" },
        total
    );
    if total > 0 {
        for label in &guard.failures {
            println!("  - {label}");
        }
    }
    Ok(if total > 0 {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

#[cfg(test)]
#[path = "../../tests/regressions/apps-ui/lists_detail/lists_detail.rs"]
mod issue_regressions;

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("check-settings-partials-route: {error}");
            ExitCode::FAILURE
        }
    }
}
