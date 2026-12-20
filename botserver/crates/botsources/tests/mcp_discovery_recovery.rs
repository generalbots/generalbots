//! Recovery, timeout and credential-redaction checks for #4339 discovery.

mod common;

use botsources::mcp_discovery::{invalidate_bot, probe_and_record, snapshot};
use common::{
    handler, initialize_reply, rpc_error, test_server, tools_reply, unique_bot, Fixture, Reply,
};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

#[tokio::test]
async fn timeout_is_bounded_and_measured() {
    let bot = unique_bot("timeout");
    invalidate_bot(&bot);
    let fixture = Fixture::start(handler(|request, _| {
        Reply::json(initialize_reply(request, json!({ "tools": {} }))).delayed(1_400)
    }));
    let server = test_server(&bot, "slow", &fixture.url, true, 1);
    let result = probe_and_record(&bot, &server).await;
    assert_eq!(result.health, "unavailable");
    assert!(!result.tools_active);
    assert_eq!(result.tools_count, None);
    let error = result.error.unwrap_or_default();
    assert!(error.contains("timed out"), "{error}");
    let elapsed = result.response_time_ms.expect("measured timeout");
    assert!(elapsed >= 900, "timeout must reflect observed elapsed time, got {elapsed} ms");
    invalidate_bot(&bot);
}

#[tokio::test]
async fn previous_discovery_becomes_stale_then_recovers() {
    #[derive(Clone, Copy)]
    enum Mode {
        TwoTools,
        ZeroTools,
        Fail,
    }

    let bot = unique_bot("recovery");
    invalidate_bot(&bot);
    let mode = Arc::new(Mutex::new(Mode::TwoTools));
    let fixture_mode = Arc::clone(&mode);
    let fixture = Fixture::start(handler(move |request, _| {
        let current = *fixture_mode.lock().expect("mode lock");
        match request.get("method").and_then(Value::as_str) {
            Some("initialize") => match current {
                Mode::Fail => Reply::raw(503, "application/json", "{}"),
                _ => Reply::json(initialize_reply(request, json!({ "tools": {} }))),
            },
            Some("notifications/initialized") => Reply::empty(202),
            Some("tools/list") => match current {
                Mode::TwoTools => Reply::json(tools_reply(
                    request,
                    json!([
                        { "name": "alpha", "description": "" },
                        { "name": "beta", "description": "" }
                    ]),
                    None,
                )),
                Mode::ZeroTools => Reply::json(tools_reply(request, json!([]), None)),
                Mode::Fail => Reply::json(rpc_error(request, -32603)),
            },
            _ => Reply::json(rpc_error(request, -32601)),
        }
    }));
    let mut server = test_server(&bot, "recover", &fixture.url, true, 2);

    let first = probe_and_record(&bot, &server).await;
    assert_eq!(first.health, "connected");
    assert_eq!(first.tools_count, Some(2));
    let first_probe_requests = fixture.requests().len();

    *mode.lock().expect("mode lock") = Mode::Fail;
    let stale = probe_and_record(&bot, &server).await;
    assert_eq!(stale.health, "stale");
    assert!(stale.stale);
    assert_eq!(stale.reachable, Some(false));
    assert!(!stale.tools_active);
    assert_eq!(stale.tools_count, None);
    let stale_names: Vec<&str> = stale.tools.iter().map(|tool| tool.name.as_str()).collect();
    assert_eq!(stale_names, vec!["alpha", "beta"]);
    assert!(stale.error.is_some());

    *mode.lock().expect("mode lock") = Mode::ZeroTools;
    let recovered = probe_and_record(&bot, &server).await;
    assert_eq!(recovered.health, "connected");
    assert!(!recovered.stale);
    assert!(recovered.tools_active);
    assert_eq!(recovered.tools_count, Some(0));
    assert!(recovered.error.is_none());
    assert!(fixture.requests().iter().skip(first_probe_requests).any(|request| {
        request.get("method").and_then(Value::as_str) == Some("tools/list")
    }), "recovery must fetch a fresh tool list");

    *mode.lock().expect("mode lock") = Mode::Fail;
    let stale_zero = probe_and_record(&bot, &server).await;
    assert_eq!(stale_zero.health, "stale");
    assert!(stale_zero.stale);
    assert_eq!(stale_zero.tools_count, None);
    assert!(stale_zero.tools.is_empty());
    assert!(!stale_zero.tools_active);

    *mode.lock().expect("mode lock") = Mode::TwoTools;
    let recovered_again = probe_and_record(&bot, &server).await;
    assert_eq!(recovered_again.health, "connected");
    assert_eq!(recovered_again.tools_count, Some(2));

    server.url = format!("{}?changed=1", fixture.url);
    let changed = snapshot(&bot, &server);
    assert_eq!(changed.health, "stale");
    assert!(changed.stale);
    assert!(!changed.tools_active);
    assert_eq!(changed.tools_count, None);
    invalidate_bot(&bot);
}

#[tokio::test]
async fn auth_failure_never_leaks_credential_or_endpoint() {
    let bot = unique_bot("auth");
    invalidate_bot(&bot);
    let secret = "issue-4339-secret-sentinel";
    let env_name = format!("GB_ISSUE_4339_TOKEN_{}", std::process::id());
    std::env::set_var(&env_name, secret);
    let fixture = Fixture::start(handler(|_, _| {
        Reply::raw(401, "application/json", "{\"error\":\"unauthorized\"}")
    }));
    let mut server = test_server(&bot, "auth", &fixture.url, true, 2);
    server.auth_type = "bearer".to_string();
    server.auth_ref = env_name.clone();
    let result = probe_and_record(&bot, &server).await;
    std::env::remove_var(&env_name);
    assert_eq!(result.health, "unavailable");
    let error = result.error.unwrap_or_default();
    assert!(error.contains("authentication failed"), "{error}");
    assert!(!error.contains(secret));
    assert!(!error.contains(&env_name));
    assert!(!error.contains("127.0.0.1"));
    assert!(!error.contains(fixture.url.as_str()));
    invalidate_bot(&bot);
}
