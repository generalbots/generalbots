//! Client-facing error bodies must never carry raw internal error text (#3179).
//!
//! The leaking chain is `agent::decide_next_action` → `agent::call_llm`: a
//! `reqwest` error whose `Display` embeds the server-configured LLM endpoint,
//! wrapped in two `anyhow::Context` layers. These tests drive the same helpers
//! the handlers call, so a regression at a call site fails here.

use super::*;
use axum::http::StatusCode;

/// Fragments of the failing chain that must never reach a client. The URL is
/// server-configured internal infrastructure, not caller input.
const INTERNAL_FRAGMENTS: [&str; 6] = [
    "http://",
    "internal-llm",
    "8081",
    "chat/completions",
    "LLM API request failed",
    "LLM failed to decide next action",
];

/// Reproduces the error an unreachable LLM produces in `agent.rs`.
fn internal_llm_failure() -> anyhow::Error {
    anyhow::anyhow!(
        "error sending request for url (http://internal-llm.svc:8081/v1/chat/completions)"
    )
    .context("LLM API request failed")
    .context("LLM failed to decide next action")
}

fn assert_no_internal_details(body: &str) {
    for fragment in INTERNAL_FRAGMENTS {
        assert!(
            !body.contains(fragment),
            "client body leaked {fragment:?}: {body}"
        );
    }
}

#[test]
fn http_error_body_is_generic_and_keeps_the_status() {
    let (status, body) = log_and_sanitize_tuple(
        &internal_llm_failure(),
        "botbrowser::api::tests",
        StatusCode::INTERNAL_SERVER_ERROR,
    );
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(body, "An internal error occurred");
    assert_no_internal_details(&body);
}

#[test]
fn ws_error_frame_is_generic_and_stays_a_json_object() {
    let frame = handle_agent_ws_stream::ws_error_frame(&internal_llm_failure());
    assert_no_internal_details(&frame);

    let parsed = serde_json::from_str::<serde_json::Value>(&frame).unwrap_or_default();
    assert_eq!(parsed["type"], "error");
    assert_eq!(parsed["message"]["message"], "An internal error occurred");
}

#[test]
fn action_error_payload_is_generic() {
    let payload = log_and_sanitize_json(&internal_llm_failure(), "botbrowser::api::tests", None);
    assert_eq!(payload["message"], "An internal error occurred");
    assert_no_internal_details(&payload.to_string());
}

#[test]
fn the_reported_sites_use_the_shared_sanitizer() {
    let stream = include_str!("handle_agent_ws_stream.rs");
    assert!(stream.contains("log_and_sanitize_json"));
    assert!(stream.contains("log_and_sanitize_tuple"));
    assert!(include_str!("handle_agent.rs").contains("log_and_sanitize_tuple"));
    assert!(include_str!("handle_proxy.rs").contains("log_and_sanitize_tuple"));
    assert!(include_str!("configure_routes.rs").contains("/api/browser/bookmarks"));
    assert!(include_str!("configure_routes.rs").contains("/api/browser/history"));
    assert!(include_str!("configure_routes.rs").contains("/api/browser/fixtures/seed"));
}

/// True when `needle` appears in `text` as a whole token, so `value.to_string()`
/// is not mistaken for `e.to_string()`.
fn contains_token(text: &str, needle: &str) -> bool {
    text.match_indices(needle).any(|(index, _)| {
        text[..index]
            .chars()
            .next_back()
            .is_none_or(|c| !(c.is_alphanumeric() || c == '_' || c == '.'))
    })
}

/// Lines outside `log::`/`//` that format an error value into a response body.
fn raw_error_lines(source: &str) -> Vec<String> {
    let mut hits = Vec::new();
    for (index, line) in source.lines().enumerate() {
        let text = line.trim();
        if text.starts_with("log::") || text.starts_with("//") {
            continue;
        }
        let interpolates_error = text.contains("{e}")
            || text.contains("{e:?}")
            || text.contains("{err}")
            || text.contains("{err:?}");
        let formats_error = text.contains("format!(") && interpolates_error;
        let stringifies_error =
            contains_token(text, "e.to_string()") || contains_token(text, "err.to_string()");
        if formats_error || stringifies_error {
            hits.push(format!("line {}: {text}", index + 1));
        }
    }
    hits
}

/// Guards the sweep itself: no `src/api/` source may format an error value into
/// a client-facing body again. Server-side `log::` calls keep the raw text.
#[test]
fn no_api_source_formats_a_raw_error_into_a_response() {
    const SOURCES: [(&str, &str); 13] = [
        ("caller.rs", include_str!("caller.rs")),
        ("configure_routes.rs", include_str!("configure_routes.rs")),
        ("create_session.rs", include_str!("create_session.rs")),
        ("handle_agent.rs", include_str!("handle_agent.rs")),
        (
            "handle_agent_ws_stream.rs",
            include_str!("handle_agent_ws_stream.rs"),
        ),
        ("handle_click.rs", include_str!("handle_click.rs")),
        ("handle_execute.rs", include_str!("handle_execute.rs")),
        ("handle_fill.rs", include_str!("handle_fill.rs")),
        ("handle_library.rs", include_str!("handle_library.rs")),
        ("handle_navigate.rs", include_str!("handle_navigate.rs")),
        ("handle_proxy.rs", include_str!("handle_proxy.rs")),
        ("handle_tabs.rs", include_str!("handle_tabs.rs")),
    ];
    for (name, source) in SOURCES {
        let hits = raw_error_lines(source);
        assert!(hits.is_empty(), "{name} returns raw errors: {hits:?}");
    }
}
