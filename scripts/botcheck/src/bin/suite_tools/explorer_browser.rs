//! Synthetic Explorer Root startup test (issue #3728), port of
//! suite/tests/issue_3728_explorer_browser.py. Serves a fixture over HTTP and
//! drives one CDP tab when a browser endpoint is available.

use super::cdp::{self, Session};
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::env;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const BUCKET: &str = "fixture.gborg";
const ROOT_PATH: &str = "fixture.gbai/fixture.gbdrive";
const FOLDER: &str = "fixture.gbai/fixture.gbdrive/Reports";
const PREVIEW_ASSET: &str = "/suite/drive/modules/08_preview_parse.js";

const INSTRUMENT: &str = r##"
<meta name="gb-version" content="3728-fixture">
<script>
window.__INITIAL_BOT_NAME__ = "fixture";
window.gbT = (key, fallback) => fallback || key;
sessionStorage.removeItem("drive-tab");
window.explorerFixture = { loads: [], listings: [], optional: "not started" };

const nativeFetch = window.fetch;
window.fetch = async function (input, options) {
    const url = new URL(input, location.href);
    if (url.pathname === "/api/auth/me") viewMode = FIXTURE_VIEW;
    const response = await nativeFetch(input, options);
    if (url.pathname === "/api/files/list" && response.ok) {
        explorerFixture.listings.push(Object.fromEntries(url.searchParams));
    }
    return response;
};

document.addEventListener("load", function (event) {
    if (event.target.tagName !== "SCRIPT" || !event.target.src) return;
    const path = new URL(event.target.src).pathname;
    if (!path.startsWith("/suite/drive/modules/")) return;
    explorerFixture.loads.push(path.split("/").pop());
    if (path.endsWith("/99_init.js")) {
        explorerFixture.optional = "pending";
        window.loadDriveFeature("preview").then(
            () => { explorerFixture.optional = "loaded"; },
            () => { explorerFixture.optional = "failed"; }
        );
    }
}, true);

new MutationObserver(function () {
    if (explorerFixture.firstFrame || explorerFixture.frameScheduled) return;
    if (!document.querySelector('#drive-content [data-type="folder"][data-name="Reports"]')) return;
    explorerFixture.frameScheduled = true;
    requestAnimationFrame(function () {
        const row = document.querySelector('#drive-content [data-type="folder"][data-name="Reports"]');
        const box = row?.getBoundingClientRect();
        const hit = box && document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2);
        explorerFixture.firstFrame = {
            ms: performance.now(),
            clickable: Boolean(hit && row.contains(hit)),
            busy: document.getElementById("drive-content").getAttribute("aria-busy"),
            activeTab: document.querySelector(".top-tab.active")?.dataset.tab,
            optional: explorerFixture.optional,
            renderer: row?.classList.contains("file-card") ? "grid" : "list"
        };
    });
}).observe(document.documentElement, { childList: true, subtree: true });
</script>
"##;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .to_path_buf()
}

fn drive_path() -> PathBuf {
    repo_root().join("botui/ui/suite/drive/drive.html")
}

struct FixtureState {
    known_bucket: bool,
    view: String,
    released: Mutex<bool>,
    release_signal: Condvar,
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out: Vec<u8> = Vec::new();
    let mut index = 0usize;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte == b'+' {
            out.push(b' ');
            index += 1;
        } else if byte == b'%' && index + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).ok();
            match hex.and_then(|value| u8::from_str_radix(value, 16).ok()) {
                Some(value) => {
                    out.push(value);
                    index += 3;
                }
                None => {
                    out.push(byte);
                    index += 1;
                }
            }
        } else {
            out.push(byte);
            index += 1;
        }
    }
    String::from_utf8_lossy(&out).to_string()
}

fn parse_query(query: &str) -> HashMap<String, Vec<String>> {
    let mut map: HashMap<String, Vec<String>> = HashMap::new();
    for part in query.split('&') {
        if part.is_empty() {
            continue;
        }
        let (key, value) = match part.split_once('=') {
            Some((key, value)) => (percent_decode(key), percent_decode(value)),
            None => (percent_decode(part), String::new()),
        };
        if value.is_empty() {
            continue;
        }
        map.entry(key).or_default().push(value);
    }
    map
}

fn status_text(status: u16) -> &'static str {
    match status {
        200 => "OK",
        404 => "Not Found",
        500 => "Internal Server Error",
        503 => "Service Unavailable",
        _ => "OK",
    }
}

fn respond(stream: &mut TcpStream, status: u16, content_type: &str, body: &[u8]) {
    let head = format!(
        "HTTP/1.1 {status} {}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        status_text(status),
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

fn static_response(path: &str, state: &FixtureState) -> (u16, String, Vec<u8>) {
    if path == PREVIEW_ASSET {
        let released = state.released.lock();
        let mut guard = match released {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        if !*guard {
            let waited = state
                .release_signal
                .wait_timeout(guard, Duration::from_secs(25));
            guard = match waited {
                Ok((guard, _)) => guard,
                Err(poisoned) => poisoned.into_inner().0,
            };
            if !*guard {
                return (503, "text/plain".into(), b"Service Unavailable".to_vec());
            }
        }
    }
    let requested = path.split('?').next().unwrap_or(path);
    let relative = requested.trim_start_matches('/');
    let base = repo_root().join("botui/ui");
    let mut candidate = base.clone();
    for component in relative.split('/') {
        if component.is_empty() || component == "." {
            continue;
        }
        if component == ".." {
            return (404, "text/plain".into(), b"Not Found".to_vec());
        }
        candidate.push(component);
    }
    if !candidate.is_file() {
        return (404, "text/plain".into(), b"Not Found".to_vec());
    }
    let body = match fs::read(&candidate) {
        Ok(body) => body,
        Err(_) => return (500, "text/plain".into(), b"Error".to_vec()),
    };
    let content_type = match candidate
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("")
    {
        "html" => "text/html; charset=utf-8",
        "js" => "application/javascript",
        "css" => "text/css",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        _ => "application/octet-stream",
    };
    (200, content_type.to_string(), body)
}

fn handle_request(method: &str, target: &str, state: &Arc<FixtureState>, stream: &mut TcpStream) {
    if method != "GET" {
        respond(stream, 404, "text/plain", b"Not Found");
        return;
    }
    let (path, query) = match target.split_once('?') {
        Some((path, query)) => (path, query),
        None => (target, ""),
    };
    if path == "/fixture" {
        let instrument = INSTRUMENT.replace("FIXTURE_VIEW", &cdp::json_string_literal(&state.view));
        let drive = match fs::read_to_string(drive_path()) {
            Ok(text) => text,
            Err(_) => {
                respond(stream, 500, "text/plain", b"Error");
                return;
            }
        };
        let html = format!("<!doctype html><meta charset=utf-8>{instrument}{drive}");
        respond(stream, 200, "text/html; charset=utf-8", html.as_bytes());
        return;
    }
    if path == "/api/auth/me" {
        let mut profile = Map::new();
        profile.insert("username".into(), json!("fixture"));
        profile.insert("roles".into(), json!([]));
        if state.known_bucket {
            profile.insert("bucket".into(), json!(BUCKET));
        }
        let body = serde_json::to_string(&Value::Object(profile)).unwrap_or_default();
        respond(stream, 200, "application/json", body.as_bytes());
        return;
    }
    if path == "/api/files/list" {
        let query = parse_query(query);
        let equals_one = |values: Option<&Vec<String>>, expected: &str| -> bool {
            values
                .map(|items| items.len() == 1 && items.first().map(String::as_str) == Some(expected))
                .unwrap_or(false)
        };
        let matches = equals_one(query.get("bucket"), BUCKET)
            && equals_one(query.get("path"), ROOT_PATH)
            && equals_one(query.get("scope"), "bot");
        if !matches {
            respond(stream, 404, "text/plain", b"Not Found");
            return;
        }
        let page = json!({"items": [{"name": "Reports", "path": FOLDER, "bucket": BUCKET, "is_dir": true}]});
        let body = serde_json::to_string(&page).unwrap_or_default();
        respond(stream, 200, "application/json", body.as_bytes());
        return;
    }
    if path.starts_with("/api/") {
        respond(stream, 200, "application/json", b"[]");
        return;
    }
    let (status, content_type, body) = static_response(path, state);
    respond(stream, status, &content_type, &body);
}

fn spawn_server(
    state: Arc<FixtureState>,
) -> Result<(u16, Arc<AtomicBool>, Option<thread::JoinHandle<()>>), String> {
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|error| error.to_string())?;
    let port = listener.local_addr().map_err(|error| error.to_string())?.port();
    listener
        .set_nonblocking(true)
        .map_err(|error| error.to_string())?;
    let stop = Arc::new(AtomicBool::new(false));
    let stop_thread = Arc::clone(&stop);
    let handle = thread::spawn(move || {
        while !stop_thread.load(Ordering::Relaxed) {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    let state = Arc::clone(&state);
                    thread::spawn(move || {
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                        let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
                        let mut raw = Vec::new();
                        let mut chunk = [0u8; 4096];
                        loop {
                            match stream.read(&mut chunk) {
                                Ok(0) => break,
                                Ok(count) => {
                                    raw.extend_from_slice(&chunk[..count]);
                                    if raw.windows(4).any(|window| window == b"\r\n\r\n") {
                                        break;
                                    }
                                    if raw.len() > 65536 {
                                        break;
                                    }
                                }
                                Err(_) => break,
                            }
                        }
                        let text = String::from_utf8_lossy(&raw);
                        let request_line = text.lines().next().unwrap_or("");
                        let mut parts = request_line.split_whitespace();
                        let method = parts.next().unwrap_or("");
                        let target = parts.next().unwrap_or("/");
                        handle_request(method, target, &state, &mut stream);
                    });
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(5));
                }
                Err(_) => break,
            }
        }
    });
    Ok((port, stop, Some(handle)))
}

struct Args {
    cdp: String,
    known_bucket: bool,
    view: String,
}

fn parse_args(raw: &[String]) -> Result<Result<Args, i32>, String> {
    let mut args = Args {
        cdp: "http://127.0.0.1:9222".into(),
        known_bucket: false,
        view: "list".into(),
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
            "--known-bucket" => {
                if inline.is_some() {
                    return Err("argument --known-bucket: ignored explicit argument".into());
                }
                args.known_bucket = true;
            }
            "--view" => {
                let value = need_value(&mut index)?;
                if value != "list" && value != "grid" {
                    return Err(format!(
                        "argument --view: invalid choice: '{value}' (choose from 'list', 'grid')"
                    ));
                }
                args.view = value;
            }
            other => return Err(format!("unrecognized arguments: {other}")),
        }
        index += 1;
    }
    Ok(Ok(args))
}

fn check_result(result: &Value, view: &str) -> Result<(), String> {
    let first = result
        .get("firstFrame")
        .filter(|value| value.is_object())
        .ok_or_else(|| "Root never rendered a folder".to_string())?;
    if first.get("clickable").and_then(Value::as_bool) != Some(true)
        || !first.get("busy").map_or(true, Value::is_null)
    {
        return Err(format!("first folder frame invalid: {first}"));
    }
    if first.get("activeTab").and_then(Value::as_str) != Some("branchdrive")
        || first.get("renderer").and_then(Value::as_str) != Some(view)
    {
        return Err(format!("first folder frame mismatch: {first}"));
    }
    if first.get("optional").and_then(Value::as_str) != Some("pending") {
        return Err("The folder must appear while preview is pending".to_string());
    }
    let listings = result
        .get("listings")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let root_lists = listings
        .iter()
        .filter(|entry| {
            entry.get("bucket").and_then(Value::as_str) == Some(BUCKET)
                && entry.get("path").and_then(Value::as_str) == Some(ROOT_PATH)
                && entry.get("scope").and_then(Value::as_str) == Some("bot")
        })
        .count();
    if root_lists != 1 {
        return Err(format!("expected one root listing, got {root_lists}"));
    }
    let loads: Vec<String> = result
        .get("loads")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(|text| text.to_string()))
                .collect()
        })
        .unwrap_or_default();
    let position = |name: &str| -> Result<usize, String> {
        loads
            .iter()
            .position(|item| item.as_str() == name)
            .ok_or_else(|| format!("script load missing: {name}"))
    };
    let first_index = position("01_state.js")?;
    let render_index = position("06_render.js")?;
    let init_index = position("99_init.js")?;
    if !(first_index < render_index && render_index < init_index) {
        return Err(format!("script load order invalid: {loads:?}"));
    }
    Ok(())
}

pub(crate) fn run(raw: &[String]) -> i32 {
    if raw.iter().any(|arg| arg == "-h" || arg == "--help") {
        println!("usage: issue_3728_explorer_browser [--cdp CDP] [--known-bucket] [--view {{list,grid}}]");
        return 0;
    }
    let args = match parse_args(raw) {
        Ok(Ok(args)) => args,
        Ok(Err(code)) => return code,
        Err(message) => {
            eprintln!("issue_3728_explorer_browser.py: error: {message}");
            return 2;
        }
    };
    let state = Arc::new(FixtureState {
        known_bucket: args.known_bucket,
        view: args.view.clone(),
        released: Mutex::new(false),
        release_signal: Condvar::new(),
    });
    let (port, stop, handle) = match spawn_server(Arc::clone(&state)) {
        Ok(values) => values,
        Err(error) => {
            eprintln!("fixture server failed: {error}");
            return 1;
        }
    };
    let fixture_url = format!("http://127.0.0.1:{port}/fixture");
    let mut target: Option<String> = None;
    let mut session: Option<Session> = None;
    let mut exit_code = 1;
    let outcome = (|| -> Result<(), String> {
        let (id, ws_url) = cdp::new_tab(&args.cdp, &fixture_url)?;
        target = Some(id);
        let mut connected = Session::connect(&ws_url)?;
        let deadline = Instant::now() + Duration::from_secs(15);
        let mut last = Value::Null;
        while Instant::now() < deadline {
            let value = connected
                .evaluate("window.explorerFixture || null", false)
                .unwrap_or(Value::Null);
            if value
                .get("firstFrame")
                .map(cdp::truthy)
                .unwrap_or(false)
            {
                last = value;
                break;
            }
            if !value.is_null() {
                last = value;
            }
            thread::sleep(Duration::from_millis(30));
        }
        let payload = json!({
            "known_bucket": args.known_bucket,
            "view": args.view,
            "result": last,
        });
        println!(
            "{}",
            serde_json::to_string(&payload).unwrap_or_else(|_| "{}".into())
        );
        if !last
            .get("firstFrame")
            .map(cdp::truthy)
            .unwrap_or(false)
        {
            return Err("Root never rendered a folder".to_string());
        }
        check_result(&last, &args.view)?;
        session = Some(connected);
        exit_code = 0;
        Ok(())
    })();
    if let Err(error) = outcome {
        eprintln!("{error}");
        exit_code = 1;
    }
    if let Some(mut guard) = state.released.lock().ok() {
        *guard = true;
    }
    state.release_signal.notify_all();
    if let Some(mut connected) = session.take() {
        connected.close();
    }
    if let Some(id) = target {
        cdp::close_tab(&args.cdp, &id);
    }
    stop.store(true, Ordering::Relaxed);
    if let Some(handle) = handle {
        let _ = handle.join();
    }
    exit_code
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_parser_keeps_expected_fields() {
        let parsed = parse_query("bucket=fixture.gborg&path=fixture.gbai%2Ffixture.gbdrive&scope=bot&empty=");
        assert_eq!(
            parsed.get("bucket").and_then(|values| values.first()).map(String::as_str),
            Some(BUCKET)
        );
        assert_eq!(
            parsed.get("path").and_then(|values| values.first()).map(String::as_str),
            Some(ROOT_PATH)
        );
        assert!(!parsed.contains_key("empty"));
    }

    #[test]
    fn result_validation_requires_load_order_and_pending_preview() {
        let result = json!({
            "firstFrame": {
                "clickable": true, "busy": null, "activeTab": "branchdrive",
                "optional": "pending", "renderer": "list"
            },
            "listings": [{"bucket": BUCKET, "path": ROOT_PATH, "scope": "bot"}],
            "loads": ["01_state.js", "06_render.js", "99_init.js"],
        });
        assert!(check_result(&result, "list").is_ok());
        let mut broken = result.clone();
        broken["loads"] = json!(["01_state.js", "99_init.js", "06_render.js"]);
        assert!(check_result(&broken, "list").is_err());
    }
}
