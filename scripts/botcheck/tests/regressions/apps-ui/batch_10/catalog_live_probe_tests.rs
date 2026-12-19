use crate::apps_ui::batch_10::batch_common::catalog_live_probe::*;
use crate::apps_ui::batch_10::batch_common::common::{self, TestServer};
use serde_json::json;
use std::cell::RefCell;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

#[derive(Debug, Clone)]
struct Check {
    condition: bool,
    label: String,
    detail: Option<String>,
}

fn run_collect(options: &LiveProbeOptions) -> (ProbeOutcome, Vec<Check>) {
    let checks = Rc::new(RefCell::new(Vec::<Check>::new()));
    let sink = Rc::clone(&checks);
    let outcome = run_live_probe(options, &mut |condition: bool, label: &str, detail: Option<&str>| {
        sink.borrow_mut().push(Check {
            condition,
            label: label.to_string(),
            detail: detail.map(str::to_string),
        });
        condition
    });
    let collected = checks.borrow().clone();
    (outcome, collected)
}

fn catalog_server(status: u16, body: String) -> Option<TestServer> {
    TestServer::start(move |_method, _path, _body| {
        (status, "application/json".to_string(), body.clone())
    })
}

fn base_url(server: &TestServer) -> String {
    format!("http://127.0.0.1:{}", server.port)
}

#[test]
fn catalog_url_normalizes_base_and_api_suffixes() {
    assert_eq!(catalog_url("https://host"), "https://host/api/apps/catalog");
    assert_eq!(catalog_url("https://host/"), "https://host/api/apps/catalog");
    assert_eq!(catalog_url("https://host///"), "https://host/api/apps/catalog");
    assert_eq!(catalog_url("https://host/api"), "https://host/api/apps/catalog");
    assert_eq!(catalog_url("https://host/api/"), "https://host/api/apps/catalog");
    assert_eq!(
        catalog_url("https://host/api/apps/catalog"),
        "https://host/api/apps/catalog"
    );
    assert_eq!(
        catalog_url("https://host/api/apps/catalog/"),
        "https://host/api/apps/catalog"
    );
    assert_eq!(
        catalog_url("http://127.0.0.1:8080/prefix"),
        "http://127.0.0.1:8080/prefix/api/apps/catalog"
    );
}

#[test]
fn request_json_sends_bearer_headers_and_reports_errors() {
    let listener = match TcpListener::bind("127.0.0.1:0") {
        Ok(value) => value,
        Err(_) => return,
    };
    let port = listener.local_addr().map(|addr| addr.port()).unwrap_or(0);
    let captured = Arc::new(Mutex::new(String::new()));
    let request_sink = Arc::clone(&captured);
    let handle = thread::spawn(move || {
        let Ok((mut stream, _addr)) = listener.accept() else { return; };
        let mut request = Vec::new();
        let mut chunk = [0u8; 1024];
        loop {
            if common::find_bytes(&request, b"\r\n\r\n").is_some() {
                break;
            }
            match stream.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(count) => request.extend_from_slice(&chunk[..count]),
            }
        }
        request_sink
            .lock()
            .map(|mut value| *value = String::from_utf8_lossy(&request).to_string())
            .ok();
        let body = r#"{"apps":[]}"#;
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let _ = stream.write_all(response.as_bytes());
    });
    let url = format!("http://127.0.0.1:{port}/api/apps/catalog");
    match request_json_with_timeout(&url, "secret-token", 1000) {
        Ok(response) => {
            assert_eq!(response.status, 200);
            assert_eq!(response.body, r#"{"apps":[]}"#);
        }
        Err(error) => assert!(false, "requestJson failed: {error}"),
    }
    let _ = handle.join();
    let request = captured
        .lock()
        .map(|value| value.to_lowercase())
        .unwrap_or_default();
    assert!(request.contains("get /api/apps/catalog http/1.1"));
    assert!(request.contains("authorization: bearer secret-token"));
    assert!(request.contains("accept: application/json"));

    match request_json_with_limit("not a url", "t", 1000, None) {
        Ok(_) => assert!(false, "invalid URL must fail"),
        Err(error) => assert_eq!(error, "invalid GB_CATALOG_URL: not a url"),
    }

    let Some(service_error) = catalog_server(503, r#"{"error":"down"}"#.to_string()) else {
        return;
    };
    match request_json_with_timeout(&format!("{}/api/apps/catalog", base_url(&service_error)), "t", 1000) {
        Ok(response) => assert_eq!(response.status, 503),
        Err(error) => assert!(false, "HTTP errors resolve with status: {error}"),
    }

    let Some(slow) = TestServer::start(|_method, _path, _body| {
        thread::sleep(Duration::from_millis(150));
        (200, "application/json".to_string(), "{}".to_string())
    }) else {
        return;
    };
    match request_json_with_timeout(&format!("{}/api/apps/catalog", base_url(&slow)), "t", 30) {
        Ok(_) => assert!(false, "slow catalog request must time out"),
        Err(error) => assert_eq!(error, "catalog request timed out"),
    }

    let Some(large) = catalog_server(200, r#"{"apps":[]}"#.to_string()) else {
        return;
    };
    match request_json_with_limit(
        &format!("{}/api/apps/catalog", base_url(&large)),
        "t",
        1000,
        Some(5),
    ) {
        Ok(_) => assert!(false, "oversized response must fail"),
        Err(error) => assert_eq!(error, "catalog response is larger than 5 MiB"),
    }
}

#[test]
fn live_probe_skips_without_configuration_and_requires_both_values() {
    let removed = vec!["legacy-id".to_string()];
    let skipped = LiveProbeOptions {
        base: None,
        token: None,
        removed: removed.as_slice(),
        admin_title: "Event stream (Admin)",
    };
    let (outcome, checks) = run_collect(&skipped);
    assert!(outcome.skipped);
    assert_eq!(
        outcome.messages,
        vec![
            "live probe skipped (set GB_CATALOG_URL and GB_TEST_TOKEN to probe a deployed catalog)"
                .to_string()
        ]
    );
    assert!(checks.is_empty());

    let empty = LiveProbeOptions {
        base: Some(""),
        token: Some(""),
        removed: removed.as_slice(),
        admin_title: "Event stream (Admin)",
    };
    let (outcome_empty, checks_empty) = run_collect(&empty);
    assert!(outcome_empty.skipped);
    assert!(checks_empty.is_empty());

    let missing_token = LiveProbeOptions {
        base: Some("http://127.0.0.1:1"),
        token: None,
        removed: removed.as_slice(),
        admin_title: "Event stream (Admin)",
    };
    let (outcome_a, checks_a) = run_collect(&missing_token);
    assert!(!outcome_a.skipped);
    assert_eq!(checks_a.len(), 1);
    assert!(!checks_a[0].condition);
    assert_eq!(checks_a[0].label, "live probe needs both GB_CATALOG_URL and GB_TEST_TOKEN");

    let missing_base = LiveProbeOptions {
        base: None,
        token: Some("token"),
        removed: removed.as_slice(),
        admin_title: "Event stream (Admin)",
    };
    let (_outcome_b, checks_b) = run_collect(&missing_base);
    assert_eq!(checks_b.len(), 1);
    assert!(!checks_b[0].condition);
    assert_eq!(checks_b[0].label, "live probe needs both GB_CATALOG_URL and GB_TEST_TOKEN");
}

#[test]
fn live_probe_reports_transport_status_json_and_shape_failures() {
    let removed: Vec<String> = Vec::new();
    if let Some(dead) = common::dead_port() {
        let base = format!("http://127.0.0.1:{dead}");
        let options = LiveProbeOptions {
            base: Some(base.as_str()),
            token: Some("token"),
            removed: removed.as_slice(),
            admin_title: "Event stream (Admin)",
        };
        let (_outcome, checks) = run_collect(&options);
        assert_eq!(checks.len(), 1);
        assert!(!checks[0].condition);
        assert_eq!(checks[0].label, format!("live catalog request to {base}/api/apps/catalog"));
        assert!(checks[0].detail.as_deref().map(|value| !value.is_empty()).unwrap_or(false));
    }

    let Some(down) = catalog_server(503, "{}".to_string()) else { return; };
    let base = base_url(&down);
    let options = LiveProbeOptions {
        base: Some(base.as_str()),
        token: Some("token"),
        removed: removed.as_slice(),
        admin_title: "Event stream (Admin)",
    };
    let (_outcome, checks) = run_collect(&options);
    assert_eq!(checks.len(), 1);
    assert!(!checks[0].condition);
    assert_eq!(checks[0].label, format!("live catalog HTTP status at {base}/api/apps/catalog"));
    assert_eq!(checks[0].detail.as_deref(), Some("503"));

    let Some(not_json) = catalog_server(200, "not json".to_string()) else { return; };
    let base = base_url(&not_json);
    let options = LiveProbeOptions {
        base: Some(base.as_str()),
        token: Some("token"),
        removed: removed.as_slice(),
        admin_title: "Event stream (Admin)",
    };
    let (_outcome, checks) = run_collect(&options);
    assert_eq!(checks.len(), 1);
    assert!(!checks[0].condition);
    assert_eq!(checks[0].label, "live catalog response is JSON");
    assert!(checks[0].detail.is_some());

    let Some(shape) = catalog_server(200, r#"{"apps":{}}"#.to_string()) else { return; };
    let base = base_url(&shape);
    let options = LiveProbeOptions {
        base: Some(base.as_str()),
        token: Some("token"),
        removed: removed.as_slice(),
        admin_title: "Event stream (Admin)",
    };
    let (_outcome, checks) = run_collect(&options);
    assert_eq!(checks.len(), 1);
    assert!(!checks[0].condition);
    assert_eq!(checks[0].label, "live catalog has an apps array");
    assert_eq!(checks[0].detail, None);
}

#[test]
fn live_probe_success_reports_removed_events_preview_minutes_and_clock() {
    let payload = json!({"apps": [
        {"id": "events", "title": "Event stream (Admin)", "launcher_visibility": "admin", "launcher_default": false},
        {"id": "preview", "launcher_visibility": "internal"},
        {"id": "minutes", "launcher_visibility": "internal", "launcher_default": false},
        {"id": "clock", "launcher_visibility": "always"},
        {"id": "legacy-b", "launcher_visibility": "app"},
        {"id": "legacy-c", "launcher_default": true},
        {"id": "legacy-d", "launcher_visibility": "always"},
        {"id": "other", "title": "Other"}
    ]});
    let removed = ["legacy-a", "legacy-b", "legacy-c", "legacy-d"]
        .iter()
        .map(|item| item.to_string())
        .collect::<Vec<_>>();
    let Some(server) = catalog_server(200, payload.to_string()) else { return; };
    let base = base_url(&server);
    let options = LiveProbeOptions {
        base: Some(base.as_str()),
        token: Some("secret"),
        removed: removed.as_slice(),
        admin_title: "Event stream (Admin)",
    };
    let (outcome, checks) = run_collect(&options);
    assert!(!outcome.skipped);
    assert_eq!(outcome.messages, Vec::<String>::new());
    assert_eq!(checks.len(), 11);
    assert_eq!(checks[0].label, "live catalog has an apps array");
    assert!(checks[0].condition);
    assert_eq!(checks[0].detail, None);
    assert_eq!(checks[1].label, "live catalog does not emit \"legacy-a\"");
    assert!(checks[1].condition);
    assert_eq!(checks[1].detail, None);
    assert_eq!(checks[2].label, "live catalog still advertises removed launcher id \"legacy-b\"");
    assert!(checks[2].condition);
    assert!(checks[2].detail.as_deref().map(|value| value.contains("\"legacy-b\"")).unwrap_or(false));
    assert_eq!(checks[3].label, "live catalog still advertises removed launcher id \"legacy-c\"");
    assert!(!checks[3].condition);
    assert!(checks[3].detail.as_deref().map(|value| value.contains("\"legacy-c\"")).unwrap_or(false));
    assert_eq!(checks[4].label, "live catalog still advertises removed launcher id \"legacy-d\"");
    assert!(!checks[4].condition);
    assert_eq!(checks[5].label, "live Events title is \"Event stream (Admin)\"");
    assert!(checks[5].condition);
    assert!(checks[5].detail.as_deref().map(|value| value.contains("\"events\"")).unwrap_or(false));
    assert_eq!(checks[6].label, "live Events is admin-only and not launcher-pinned (#3436)");
    assert!(checks[6].condition);
    assert_eq!(checks[7].label, "live preview is internal and not launcher-pinned (#3377/#3378)");
    assert!(checks[7].condition);
    assert_eq!(checks[8].label, "live minutes is internal and not launcher-pinned (#3377/#3378)");
    assert!(checks[8].condition);
    assert_eq!(checks[9].label, "live catalog emits Clock exactly once (#3424)");
    assert!(checks[9].condition);
    assert_eq!(checks[9].detail.as_deref(), Some("1"));
    assert_eq!(checks[10].label, "live Clock is the always-visible replacement (#3424)");
    assert!(checks[10].condition);
    assert_eq!(outcome.errors.len(), 2);
    assert!(outcome.errors[0].starts_with("Offending entry: "));
    assert!(outcome.errors[0].contains("\"legacy-c\""));
    assert!(outcome.errors[1].contains("\"legacy-d\""));
}

#[test]
fn live_probe_failures_and_first_id_wins() {
    let payload = json!({"apps": [
        {"id": "events", "title": "Wrong title", "launcher_visibility": "app", "launcher_default": true},
        {"id": "preview", "launcher_visibility": "internal", "launcher_default": true},
        {"id": "clock", "launcher_visibility": "always"},
        {"id": "clock", "launcher_visibility": "internal"}
    ]});
    let removed: Vec<String> = Vec::new();
    let Some(server) = catalog_server(200, payload.to_string()) else { return; };
    let base = base_url(&server);
    let options = LiveProbeOptions {
        base: Some(base.as_str()),
        token: Some("secret"),
        removed: removed.as_slice(),
        admin_title: "Event stream (Admin)",
    };
    let (_outcome, checks) = run_collect(&options);
    assert_eq!(checks.len(), 7);
    assert_eq!(checks[0].label, "live catalog has an apps array");
    assert!(checks[0].condition);
    assert_eq!(checks[1].label, "live Events title is \"Event stream (Admin)\"");
    assert!(!checks[1].condition);
    assert_eq!(checks[2].label, "live Events is admin-only and not launcher-pinned (#3436)");
    assert!(!checks[2].condition);
    assert_eq!(checks[3].label, "live preview is internal and not launcher-pinned (#3377/#3378)");
    assert!(!checks[3].condition);
    assert_eq!(checks[4].label, "live minutes is internal and not launcher-pinned (#3377/#3378)");
    assert!(!checks[4].condition);
    assert_eq!(checks[4].detail, None);
    assert_eq!(checks[5].label, "live catalog emits Clock exactly once (#3424)");
    assert!(!checks[5].condition);
    assert_eq!(checks[5].detail.as_deref(), Some("2"));
    assert_eq!(checks[6].label, "live Clock is the always-visible replacement (#3424)");
    assert!(!checks[6].condition);
    assert_eq!(checks[6].detail.as_deref(), Some(""));

    let duplicate = json!({"apps": [
        {"id": "templates", "launcher_visibility": "app"},
        {"id": "templates", "launcher_visibility": "always"},
        {"id": "events", "title": "Event stream (Admin)", "launcher_visibility": "admin"},
        {"id": "preview", "launcher_visibility": "internal"},
        {"id": "minutes", "launcher_visibility": "internal"},
        {"id": "clock", "launcher_visibility": "always"}
    ]});
    let removed_first = vec!["templates".to_string()];
    let Some(server_first) = catalog_server(200, duplicate.to_string()) else { return; };
    let base_first = base_url(&server_first);
    let options_first = LiveProbeOptions {
        base: Some(base_first.as_str()),
        token: Some("secret"),
        removed: removed_first.as_slice(),
        admin_title: "Event stream (Admin)",
    };
    let (outcome_first, checks_first) = run_collect(&options_first);
    assert_eq!(checks_first.len(), 8);
    assert_eq!(checks_first[0].label, "live catalog has an apps array");
    assert!(checks_first[0].condition);
    assert!(checks_first[1].condition);
    assert!(checks_first[1]
        .detail
        .as_deref()
        .map(|value| value.contains("\"app\""))
        .unwrap_or(false));
    assert!(outcome_first.errors.is_empty());
    assert!(checks_first.iter().skip(1).all(|check| check.condition));

    let Some(custom_server) = catalog_server(
        200,
        json!({"apps": [{"id": "events", "title": "Event stream (Admin)", "launcher_visibility": "admin"}]})
            .to_string(),
    ) else {
        return;
    };
    let custom_base = base_url(&custom_server);
    let options_custom = LiveProbeOptions {
        base: Some(custom_base.as_str()),
        token: Some("secret"),
        removed: removed.as_slice(),
        admin_title: "Custom title",
    };
    let (_outcome_custom, checks_custom) = run_collect(&options_custom);
    assert_eq!(checks_custom[1].label, "live Events title is \"Custom title\"");
    assert!(!checks_custom[1].condition);
}
