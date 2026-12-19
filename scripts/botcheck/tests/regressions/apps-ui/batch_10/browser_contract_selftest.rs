//! Port of botui/tests/lib/browser_contract_selftest.cjs — offline fake DevTools
//! HTTP + WebSocket server proving detection, CDP, page API and classification.

use crate::apps_ui::batch_10::batch_common::browser_contract::{
    classify_failure, detect_browser, format_failure, is_no_browser, open_page_with_env,
    run_contract, ContractError, EXIT_OK, EXIT_SKIP,
};
use crate::apps_ui::batch_10::batch_common::cdp_page::OpenOptions;
use crate::apps_ui::batch_10::batch_common::cdp_ws::{accept_key, encode_frame, parse_frame, OPCODE_CLOSE, OPCODE_PONG, OPCODE_TEXT};
use crate::apps_ui::batch_10::batch_common::common::{self, TestServer};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

#[derive(Default)]
struct FakeState {
    commands: Vec<String>,
    upgrades: usize,
}

struct FakeCdp {
    port: u16,
    stop: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
    state: Arc<Mutex<FakeState>>,
}

impl Drop for FakeCdp {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn read_headers(stream: &mut TcpStream) -> Option<String> {
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 1024];
    loop {
        if common::find_bytes(&buffer, b"\r\n\r\n").is_some() {
            return Some(String::from_utf8_lossy(&buffer).to_string());
        }
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return None,
            Ok(count) => buffer.extend_from_slice(&chunk[..count]),
        }
    }
}

fn serve_ws(stream: &mut TcpStream, state: &Arc<Mutex<FakeState>>, stop: &Arc<AtomicBool>) {
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        if stop.load(Ordering::SeqCst) {
            return;
        }
        match parse_frame(&buffer) {
            Ok(Some((frame, consumed))) => {
                buffer.drain(..consumed);
                if frame.opcode == OPCODE_CLOSE {
                    let _ = stream.write_all(&encode_frame(OPCODE_CLOSE, &[], None));
                    return;
                }
                if frame.opcode == OPCODE_PONG {
                    continue;
                }
                if frame.opcode != OPCODE_TEXT {
                    continue;
                }
                let Ok(message) = serde_json::from_slice::<Value>(&frame.payload) else {
                    continue;
                };
                let method = message
                    .get("method")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                if let Ok(mut guard) = state.lock() {
                    guard.commands.push(method.clone());
                }
                let result = if method == "Runtime.evaluate" {
                    json!({"result": {"type": "string", "value": "fake-eval"}})
                } else {
                    json!({})
                };
                let id = message.get("id").cloned().unwrap_or(json!(0));
                let response = json!({"id": id, "result": result}).to_string();
                let _ = stream.write_all(&encode_frame(OPCODE_TEXT, response.as_bytes(), None));
                continue;
            }
            Ok(None) => {}
            Err(_) => return,
        }
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return,
            Ok(count) => buffer.extend_from_slice(&chunk[..count]),
        }
    }
}

fn serve_connection(mut stream: TcpStream, port: u16, state: &Arc<Mutex<FakeState>>, stop: &Arc<AtomicBool>) {
    let _ = stream.set_read_timeout(Some(Duration::from_millis(2000)));
    let Some(head) = read_headers(&mut stream) else { return; };
    let mut lines = head.split("\r\n");
    let request_line = lines.next().unwrap_or("");
    let mut parts = request_line.split_whitespace();
    parts.next();
    let path = parts.next().unwrap_or("/").split('?').next().unwrap_or("/");
    let headers: HashMap<String, String> = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim().to_string()))
        .collect();
    let is_upgrade = headers
        .get("upgrade")
        .map(|value| value.eq_ignore_ascii_case("websocket"))
        .unwrap_or(false);
    if is_upgrade {
        if let Ok(mut guard) = state.lock() {
            guard.upgrades += 1;
        }
        let key = headers.get("sec-websocket-key").cloned().unwrap_or_default();
        let accept = accept_key(&key);
        let response = format!(
            "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n"
        );
        if stream.write_all(response.as_bytes()).is_err() {
            return;
        }
        serve_ws(&mut stream, state, stop);
        return;
    }
    let (status, body) = match path {
        "/json/version" => (
            200,
            json!({
                "Browser": "Chrome/999.0.0.0",
                "ProtocolVersion": "1.3",
                "webSocketDebuggerUrl": format!("ws://127.0.0.1:{port}/devtools/browser/fake")
            })
            .to_string(),
        ),
        "/json/list" => (
            200,
            json!([{
                "id": "tab-1",
                "type": "page",
                "url": "about:blank",
                "webSocketDebuggerUrl": format!("ws://127.0.0.1:{port}/devtools/page/tab-1")
            }])
            .to_string(),
        ),
        "/json/new" => (
            200,
            json!({
                "id": "tab-2",
                "type": "page",
                "url": "about:blank",
                "webSocketDebuggerUrl": format!("ws://127.0.0.1:{port}/devtools/page/tab-2")
            })
            .to_string(),
        ),
        _ => (404, "{}".to_string()),
    };
    let response = format!(
        "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.shutdown(std::net::Shutdown::Both);
}

fn start_fake_cdp() -> Option<FakeCdp> {
    let listener = TcpListener::bind("127.0.0.1:0").ok()?;
    listener.set_nonblocking(true).ok()?;
    let port = listener.local_addr().ok()?.port();
    let stop = Arc::new(AtomicBool::new(false));
    let state = Arc::new(Mutex::new(FakeState::default()));
    let thread_stop = Arc::clone(&stop);
    let thread_state = Arc::clone(&state);
    let handle = thread::spawn(move || {
        while !thread_stop.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((stream, _addr)) => {
                    serve_connection(stream, port, &thread_state, &thread_stop);
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(2));
                }
                Err(_) => break,
            }
        }
    });
    Some(FakeCdp {
        port,
        stop,
        handle: Some(handle),
        state,
    })
}

fn env_for(endpoint: &str) -> HashMap<String, String> {
    let mut env = HashMap::new();
    env.insert("GB_CDP_ENDPOINT".to_string(), endpoint.to_string());
    env
}

#[test]
fn offline_fake_cdp_selftest_matches_browser_contract() {
    let Some(fake) = start_fake_cdp() else { return; };
    let endpoint = format!("http://127.0.0.1:{}", fake.port);
    let env = env_for(&endpoint);

    if let Some(dead) = common::dead_port() {
        let dead_env = env_for(&format!("http://127.0.0.1:{dead}"));
        match detect_browser(&dead_env) {
            Ok(_) => assert!(false, "a closed port must be a typed no-browser skip"),
            Err(error) => {
                assert_eq!(error.kind.as_deref(), Some("launch"));
                assert_eq!(error.code.as_deref(), Some("CDP_ENDPOINT_UNREACHABLE"));
            }
        }
    }

    let Some(plain) = TestServer::start(|_method, _path, _body| {
        (404, "text/html".to_string(), "<h1>Not Found</h1>".to_string())
    }) else {
        return;
    };
    let plain_env = env_for(&format!("http://127.0.0.1:{}", plain.port));
    match detect_browser(&plain_env) {
        Ok(_) => assert!(false, "plain HTTP service must not be detected as DevTools"),
        Err(error) => assert_eq!(error.code.as_deref(), Some("CDP_ENDPOINT_UNREACHABLE")),
    }

    match detect_browser(&env) {
        Ok(found) => {
            assert_eq!(found.browser, "Chrome/999.0.0.0");
            assert_eq!(found.family, "chrome");
        }
        Err(error) => assert!(false, "detectBrowser failed: {} {}", error.code.unwrap_or_default(), error.message),
    }

    let mut page = match open_page_with_env(OpenOptions::default(), &env) {
        Ok(value) => value,
        Err(error) => {
            assert!(false, "openPage failed: {} {}", error.code.unwrap_or_default(), error.message);
            return;
        }
    };
    match page.evaluate("1 + 1") {
        Ok(value) => assert_eq!(value, Value::String("fake-eval".to_string())),
        Err(error) => assert!(false, "page.evaluate failed: {}", error.message),
    }
    let commands = fake
        .state
        .lock()
        .map(|guard| guard.commands.clone())
        .unwrap_or_default();
    assert!(commands.iter().any(|item| item == "Page.enable"));
    assert!(commands.iter().any(|item| item == "Runtime.enable"));
    let upgrades = fake
        .state
        .lock()
        .map(|guard| guard.upgrades)
        .unwrap_or(0);
    assert_eq!(upgrades, 1, "the WebSocket handshake reached the DevTools socket");
    page.close();

    let outcome = run_contract(
        "offline fake contract",
        || open_page_with_env(OpenOptions::default(), &env),
        |contract_page: &mut crate::apps_ui::batch_10::batch_common::cdp_page::CdpPage| match contract_page.evaluate("document.title") {
            Ok(value) if value == Value::String("fake-eval".to_string()) => Ok(()),
            Ok(value) => Err(ContractError::assertion(format!("unexpected title: {value}"))),
            Err(error) => {
                let code = error.code.clone();
                Err(ContractError::launch_failure(&code, error.message, None))
            }
        },
    );
    assert_eq!(outcome.status, "passed");
    assert_eq!(outcome.exit_code, EXIT_OK);

    let outcome_skip = run_contract::<crate::apps_ui::batch_10::batch_common::cdp_page::CdpPage, _, _>(
        "missing browser contract",
        || open_page_with_env(OpenOptions::default(), &env_for(&format!("http://127.0.0.1:{}", common::dead_port().unwrap_or(1)))),
        |_page: &mut crate::apps_ui::batch_10::batch_common::cdp_page::CdpPage| -> Result<(), ContractError> {
            Err(ContractError::assertion(
                "the contract body must not run without a browser",
            ))
        },
    );
    assert_eq!(outcome_skip.status, "skipped");
    assert_eq!(outcome_skip.exit_code, EXIT_SKIP);

    assert_eq!(EXIT_SKIP, 4);
    assert_eq!(EXIT_OK, 0);
    assert!(is_no_browser(&ContractError::launch_failure(
        "CDP_ENDPOINT_UNREACHABLE",
        "x",
        None
    )));
    assert!(!is_no_browser(&ContractError::launch_failure(
        "CDP_TAB_LIMIT",
        "x",
        None
    )));
    let assertion = ContractError::assertion("expected true");
    assert_eq!(classify_failure(&assertion), "assertion");
    assert_eq!(
        classify_failure(&ContractError::launch_failure("X", "no browser", None)),
        "launch"
    );
    assert!(format_failure(&assertion).starts_with("FAIL expected true"));
    assert!(format_failure(&ContractError::launch_failure("X", "no browser", None))
        .starts_with("LAUNCH-FAIL X: no browser"));
}
