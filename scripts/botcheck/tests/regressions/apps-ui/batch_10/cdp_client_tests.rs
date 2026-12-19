use crate::apps_ui::batch_10::batch_common::cdp_client::*;
use crate::apps_ui::batch_10::batch_common::common::{self, TestServer};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

fn env_for(port: u16) -> HashMap<String, String> {
    let mut env = HashMap::new();
    env.insert(
        "GB_CDP_ENDPOINT".to_string(),
        format!("http://127.0.0.1:{port}/"),
    );
    env
}

#[test]
fn detect_browser_detects_chrome_firefox_and_typed_failures() {
    let Some(chrome) = TestServer::start(|_method, path, _body| match path {
        "/json/version" => (
            200,
            "application/json".to_string(),
            json!({
                "Browser": "Chrome/999.0.0.0",
                "ProtocolVersion": "1.3",
                "webSocketDebuggerUrl": "ws://127.0.0.1:1/devtools/browser/fake"
            })
            .to_string(),
        ),
        _ => (404, "application/json".to_string(), "{}".to_string()),
    }) else {
        return;
    };
    match detect_browser(&env_for(chrome.port)) {
        Ok(found) => {
            assert_eq!(found.browser, "Chrome/999.0.0.0");
            assert_eq!(found.family, "chrome");
            assert_eq!(found.endpoint, format!("http://127.0.0.1:{}", chrome.port));
            assert_eq!(found.version.get("ProtocolVersion").and_then(Value::as_str), Some("1.3"));
            assert_eq!(found.websocket_debugger_url, "ws://127.0.0.1:1/devtools/browser/fake");
        }
        Err(error) => assert!(false, "detectBrowser failed: {} {}", error.code, error.message),
    }

    let Some(firefox) = TestServer::start(|_method, _path, _body| {
        (
            200,
            "application/json".to_string(),
            json!({
                "Browser": "Firefox/120.0",
                "webSocketDebuggerUrl": "ws://127.0.0.1:2/devtools/browser/firefox"
            })
            .to_string(),
        )
    }) else {
        return;
    };
    match detect_browser(&env_for(firefox.port)) {
        Ok(found) => assert_eq!(found.family, "firefox"),
        Err(error) => assert!(false, "firefox detection failed: {}", error.code),
    }

    let Some(not_browser) = TestServer::start(|_method, _path, _body| {
        (
            200,
            "application/json".to_string(),
            json!({
                "Browser": "Safari/17.0",
                "webSocketDebuggerUrl": "ws://127.0.0.1:3/devtools/browser/safari"
            })
            .to_string(),
        )
    }) else {
        return;
    };
    match detect_browser(&env_for(not_browser.port)) {
        Ok(_) => assert!(false, "Safari must not be accepted"),
        Err(error) => assert_eq!(error.code, "CDP_NOT_BROWSER"),
    }

    let Some(http_socket) = TestServer::start(|_method, _path, _body| {
        (
            200,
            "application/json".to_string(),
            json!({
                "Browser": "Chrome/999.0.0.0",
                "webSocketDebuggerUrl": "http://127.0.0.1:3/devtools/browser/fake"
            })
            .to_string(),
        )
    }) else {
        return;
    };
    match detect_browser(&env_for(http_socket.port)) {
        Ok(_) => assert!(false, "non-ws debugger url must not be accepted"),
        Err(error) => assert_eq!(error.code, "CDP_NOT_BROWSER"),
    }

    let Some(plain) = TestServer::start(|_method, _path, _body| {
        (404, "text/html".to_string(), "<h1>Not Found</h1>".to_string())
    }) else {
        return;
    };
    match detect_browser(&env_for(plain.port)) {
        Ok(_) => assert!(false, "404 service must not be a browser"),
        Err(error) => {
            assert_eq!(error.code, "CDP_ENDPOINT_UNREACHABLE");
            assert!(error.message.contains("HTTP_404"));
        }
    }

    if let Some(port) = common::dead_port() {
        match detect_browser(&env_for(port)) {
            Ok(_) => assert!(false, "closed port must not be a browser"),
            Err(error) => {
                assert_eq!(error.code, "CDP_ENDPOINT_UNREACHABLE");
                assert!(error.message.contains("no Chrome/Firefox DevTools endpoint"));
            }
        }
    }
}

#[test]
fn http_json_maps_status_not_json_timeout_and_headers() {
    let seen = Arc::new(Mutex::new(Vec::<(String, String)>::new()));
    let log = Arc::clone(&seen);
    let Some(server) = TestServer::start(move |method, path, _body| {
        log.lock().map(|mut items| items.push((method.to_string(), path.to_string()))).ok();
        match path {
            "/ok" => (200, "application/json".to_string(), r#"{"apps":[]}"#.to_string()),
            "/missing" => (404, "application/json".to_string(), "{}".to_string()),
            "/bad" => (200, "application/json".to_string(), "not json".to_string()),
            "/slow" => {
                thread::sleep(Duration::from_millis(150));
                (200, "application/json".to_string(), "{}".to_string())
            }
            _ => (500, "application/json".to_string(), "{}".to_string()),
        }
    }) else {
        return;
    };
    let base = format!("http://127.0.0.1:{}", server.port);
    match http_json(&format!("{base}/ok"), "GET", 1000) {
        Ok(value) => assert_eq!(value.get("apps").and_then(Value::as_array).map(|items| items.len()), Some(0)),
        Err(error) => assert!(false, "http_json /ok failed: {} {}", error.code, error.message),
    }
    match http_json(&format!("{base}/missing"), "GET", 1000) {
        Ok(_) => assert!(false, "404 must fail"),
        Err(error) => {
            assert_eq!(error.code, "HTTP_404");
            assert_eq!(error.message, "GET /missing returned 404");
        }
    }
    match http_json(&format!("{base}/bad"), "GET", 1000) {
        Ok(_) => assert!(false, "non-json must fail"),
        Err(error) => {
            assert_eq!(error.code, "NOT_JSON");
            assert!(error.message.contains("/bad did not answer with JSON"));
        }
    }
    match http_json(&format!("{base}/slow"), "GET", 50) {
        Ok(_) => assert!(false, "slow response must time out"),
        Err(error) => {
            assert_eq!(error.code, "TIMEOUT");
            assert_eq!(error.message, "/slow timed out after 50 ms");
        }
    }
    let entries = seen.lock().map(|value| value.clone()).unwrap_or_default();
    assert!(entries.contains(&("GET".to_string(), "/ok".to_string())));
    assert_eq!(endpoint_url("http://127.0.0.1:9222///", "/json/version"), "http://127.0.0.1:9222/json/version");
}

#[test]
fn list_create_and_close_targets_cover_put_fallback_and_errors() {
    let seen = Arc::new(Mutex::new(Vec::<(String, String)>::new()));
    let log = Arc::clone(&seen);
    let Some(server) = TestServer::start(move |method, path, _body| {
        log.lock().map(|mut items| items.push((method.to_string(), path.to_string()))).ok();
        if path == "/json/list" {
            return (
                200,
                "application/json".to_string(),
                r#"[{"id":"tab-1","type":"page","url":"about:blank"}]"#.to_string(),
            );
        }
        if path.starts_with("/json/new?about%3Ablank") {
            if method == "PUT" {
                return (405, "application/json".to_string(), "{}".to_string());
            }
            return (
                200,
                "application/json".to_string(),
                json!({
                    "id": "tab-2",
                    "type": "page",
                    "url": "about:blank",
                    "webSocketDebuggerUrl": "ws://127.0.0.1:9/devtools/page/tab-2"
                })
                .to_string(),
            );
        }
        if path.starts_with("/json/close/") {
            return (404, "application/json".to_string(), "{}".to_string());
        }
        (500, "application/json".to_string(), "{}".to_string())
    }) else {
        return;
    };
    let endpoint = format!("http://127.0.0.1:{}", server.port);
    match list_targets(&endpoint) {
        Ok(targets) => {
            assert_eq!(targets.len(), 1);
            assert_eq!(targets.first().and_then(|item| item.get("id")).and_then(Value::as_str), Some("tab-1"));
        }
        Err(error) => assert!(false, "listTargets failed: {}", error.message),
    }
    match create_target(&endpoint, "about:blank") {
        Ok(target) => assert_eq!(target.get("id").and_then(Value::as_str), Some("tab-2")),
        Err(error) => assert!(false, "createTarget fallback failed: {} {}", error.code, error.message),
    }
    match close_target(&endpoint, Some("tab-2")) {
        Ok(()) => {}
        Err(error) => assert!(false, "closeTarget should ignore HTTP errors: {}", error.message),
    }
    match close_target(&endpoint, None) {
        Ok(()) => {}
        Err(_) => assert!(false, "closeTarget(None) should be a no-op"),
    }
    match close_target(&endpoint, Some("")) {
        Ok(()) => {}
        Err(_) => assert!(false, "closeTarget(empty) should be a no-op"),
    }
    let entries = seen.lock().map(|value| value.clone()).unwrap_or_default();
    assert!(entries.contains(&("GET".to_string(), "/json/list".to_string())));
    assert!(entries.contains(&("PUT".to_string(), "/json/new?about%3Ablank".to_string())));
    assert!(entries.contains(&("GET".to_string(), "/json/new?about%3Ablank".to_string())));
    assert!(entries.contains(&("GET".to_string(), "/json/close/tab-2".to_string())));
    assert_eq!(
        entries.iter().filter(|(_, path)| path.starts_with("/json/close/")).count(),
        1
    );

    let Some(other) = TestServer::start(|_method, _path, _body| {
        (200, "application/json".to_string(), "{}".to_string())
    }) else {
        return;
    };
    match list_targets(&format!("http://127.0.0.1:{}", other.port)) {
        Ok(_) => assert!(false, "object is not a target array"),
        Err(error) => {
            assert_eq!(error.code, "CDP_TARGETS");
            assert!(error.message.contains("/json/list did not return an array"));
        }
    }
    let seen_put = Arc::new(Mutex::new(Vec::<String>::new()));
    let log_put = Arc::clone(&seen_put);
    let Some(put_only) = TestServer::start(move |method, path, _body| {
        log_put.lock().map(|mut items| items.push(format!("{method} {path}"))).ok();
        (
            200,
            "application/json".to_string(),
            json!({"id":"tab-3","webSocketDebuggerUrl":"ws://127.0.0.1:9/devtools/page/tab-3"}).to_string(),
        )
    }) else {
        return;
    };
    match create_target(&format!("http://127.0.0.1:{}", put_only.port), "about:blank") {
        Ok(target) => assert_eq!(target.get("id").and_then(Value::as_str), Some("tab-3")),
        Err(error) => assert!(false, "createTarget PUT failed: {}", error.message),
    }
    let put_log = seen_put.lock().map(|value| value.clone()).unwrap_or_default();
    assert_eq!(put_log.len(), 1);
    assert!(put_log.first().map(|value| value.starts_with("PUT ")).unwrap_or(false));
}

