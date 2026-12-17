//! Offline regression matrix for #4339 verified MCP discovery.
//!
//! Each test uses a loopback HTTP fixture; no external server or command is
//! invoked. The fixture records every JSON-RPC request so pagination, disabled
//! no-probe behavior and error paths are asserted from the transcript.

mod common;

use botsources::mcp_discovery::{invalidate_bot, probe_and_record, snapshot};
use common::{
    handler, initialize_reply, request_id, rpc_error, test_server, tools_reply, unique_bot,
    Fixture, Reply,
};
use serde_json::{json, Value};

#[tokio::test]
async fn discovers_paginated_tools_with_measured_latency_and_transcript() {
    let bot = unique_bot("paginated");
    invalidate_bot(&bot);
    let fixture = Fixture::start(handler(|request, _| match request
        .get("method")
        .and_then(Value::as_str)
    {
        Some("initialize") => Reply::json(initialize_reply(request, json!({ "tools": {} })))
            .delayed(120),
        Some("notifications/initialized") => Reply::empty(202),
        Some("tools/list") => {
            let cursor = request
                .get("params")
                .and_then(|params| params.get("cursor"))
                .and_then(Value::as_str);
            match cursor {
                None => Reply::json(tools_reply(
                    request,
                    json!([{ "name": "alpha", "description": "first tool" }]),
                    Some("page-2"),
                )),
                Some("page-2") => Reply::json(tools_reply(
                    request,
                    json!([{ "name": "beta", "description": "second tool" }]),
                    None,
                )),
                _ => Reply::json(rpc_error(request, -32602)),
            }
        }
        _ => Reply::json(rpc_error(request, -32601)),
    }));
    let server = test_server(&bot, "pages", &fixture.url, true, 5);

    let before = snapshot(&bot, &server);
    assert_eq!(before.health, "unchecked");
    assert_eq!(before.tools_count, None);
    assert!(!before.tools_active);

    let result = probe_and_record(&bot, &server).await;
    assert_eq!(result.health, "connected");
    assert_eq!(result.reachable, Some(true));
    assert_eq!(result.tools_count, Some(2));
    assert!(result.tools_active);
    assert!(!result.stale);
    let names: Vec<&str> = result.tools.iter().map(|tool| tool.name.as_str()).collect();
    assert_eq!(names, vec!["alpha", "beta"]);
    assert!(result.last_checked.is_some());
    let elapsed = result.response_time_ms.expect("measured latency");
    assert!(elapsed >= 100, "actual elapsed time must be observed, got {elapsed} ms");

    let requests = fixture.requests();
    let methods: Vec<&str> = requests
        .iter()
        .filter_map(|request| request.get("method").and_then(Value::as_str))
        .collect();
    assert_eq!(
        methods,
        vec!["initialize", "notifications/initialized", "tools/list", "tools/list"]
    );
    assert!(requests[2]
        .get("params")
        .and_then(|params| params.get("cursor"))
        .is_none());
    assert_eq!(
        requests[3]
            .get("params")
            .and_then(|params| params.get("cursor"))
            .and_then(Value::as_str),
        Some("page-2")
    );

    let cached = snapshot(&bot, &server);
    assert_eq!(cached.health, "connected");
    assert_eq!(cached.tools_count, Some(2));
    invalidate_bot(&bot);
}

#[tokio::test]
async fn disabled_endpoint_receives_no_probe_and_is_distinct_from_unchecked() {
    let bot = unique_bot("disabled");
    invalidate_bot(&bot);
    let fixture = Fixture::start(handler(|_, _| Reply::json(json!({}))));
    let server = test_server(&bot, "offline", &fixture.url, false, 1);
    let result = probe_and_record(&bot, &server).await;
    assert_eq!(result.health, "disabled");
    assert_eq!(result.reachable, None);
    assert_eq!(result.tools_count, None);
    assert!(!result.tools_active);
    assert!(fixture.requests().is_empty(), "disabled endpoint must not be probed");
    let listed = snapshot(&bot, &server);
    assert_eq!(listed.health, "disabled");
    invalidate_bot(&bot);
}

#[tokio::test]
async fn zero_tools_is_only_reported_after_completion() {
    let bot = unique_bot("zero");
    invalidate_bot(&bot);
    let fixture = Fixture::start(handler(|request, _| match request
        .get("method")
        .and_then(Value::as_str)
    {
        Some("initialize") => Reply::json(initialize_reply(request, json!({ "tools": {} }))),
        Some("notifications/initialized") => Reply::empty(202),
        Some("tools/list") => Reply::json(tools_reply(request, json!([]), None)),
        _ => Reply::json(rpc_error(request, -32601)),
    }));
    let server = test_server(&bot, "empty", &fixture.url, true, 2);
    let before = snapshot(&bot, &server);
    assert_eq!(before.health, "unchecked");
    assert_eq!(before.tools_count, None, "undiscovered count stays unknown");

    let result = probe_and_record(&bot, &server).await;
    assert_eq!(result.health, "connected");
    assert_eq!(result.tools_count, Some(0));
    assert!(result.tools.is_empty());
    assert!(result.tools_active);
    invalidate_bot(&bot);
}

#[tokio::test]
async fn reports_missing_tools_capability_and_malformed_responses() {
    let bot = unique_bot("capability");
    invalidate_bot(&bot);
    let no_capability = Fixture::start(handler(|request, _| match request
        .get("method")
        .and_then(Value::as_str)
    {
        Some("initialize") => Reply::json(initialize_reply(request, json!({}))),
        Some("notifications/initialized") => Reply::empty(202),
        _ => Reply::json(rpc_error(request, -32601)),
    }));
    let server = test_server(&bot, "no-capability", &no_capability.url, true, 2);
    let result = probe_and_record(&bot, &server).await;
    assert_eq!(result.health, "unavailable");
    assert!(!result.tools_active);
    assert_eq!(result.tools_count, None);
    assert!(result
        .error
        .as_deref()
        .unwrap_or("")
        .contains("tools capability"));
    assert_eq!(no_capability.requests().len(), 1);
    let detail = result.error.unwrap_or_default();
    assert!(!detail.contains(no_capability.url.as_str()));

    let malformed = Fixture::start(handler(|request, _| match request
        .get("method")
        .and_then(Value::as_str)
    {
        Some("initialize") => Reply::raw(200, "application/json", "not-json"),
        _ => Reply::json(rpc_error(request, -32601)),
    }));
    let server = test_server(&bot, "malformed-init", &malformed.url, true, 2);
    let result = probe_and_record(&bot, &server).await;
    assert_eq!(result.health, "unavailable");
    assert!(result
        .error
        .as_deref()
        .unwrap_or("")
        .contains("malformed JSON-RPC"));

    let malformed_tools = Fixture::start(handler(|request, _| match request
        .get("method")
        .and_then(Value::as_str)
    {
        Some("initialize") => Reply::json(initialize_reply(request, json!({ "tools": {} }))),
        Some("notifications/initialized") => Reply::empty(202),
        Some("tools/list") => Reply::json(json!({
            "jsonrpc": "2.0",
            "id": request_id(request),
            "result": { "tools": "not-an-array" }
        })),
        _ => Reply::json(rpc_error(request, -32601)),
    }));
    let server = test_server(&bot, "malformed-tools", &malformed_tools.url, true, 2);
    let result = probe_and_record(&bot, &server).await;
    assert_eq!(result.health, "unavailable");
    assert!(result
        .error
        .as_deref()
        .unwrap_or("")
        .contains("malformed tools/list"));
    invalidate_bot(&bot);
}

#[tokio::test]
async fn later_page_failure_is_reported_and_discarded() {
    let bot = unique_bot("page-failure");
    invalidate_bot(&bot);
    let fixture = Fixture::start(handler(|request, _| match request
        .get("method")
        .and_then(Value::as_str)
    {
        Some("initialize") => Reply::json(initialize_reply(request, json!({ "tools": {} }))),
        Some("notifications/initialized") => Reply::empty(202),
        Some("tools/list") => {
            let cursor = request
                .get("params")
                .and_then(|params| params.get("cursor"))
                .and_then(Value::as_str);
            if cursor.is_none() {
                Reply::json(tools_reply(
                    request,
                    json!([{ "name": "partial", "description": "" }]),
                    Some("next"),
                ))
            } else {
                Reply::json(rpc_error(request, -32603))
            }
        }
        _ => Reply::json(rpc_error(request, -32601)),
    }));
    let server = test_server(&bot, "page-fail", &fixture.url, true, 2);
    let result = probe_and_record(&bot, &server).await;
    assert_eq!(result.health, "unavailable");
    assert!(!result.tools_active);
    assert!(result.tools.is_empty());
    assert_eq!(result.tools_count, None);
    let error = result.error.unwrap_or_default();
    assert!(error.contains("tools/list page 2"), "{error}");
    invalidate_bot(&bot);
}
