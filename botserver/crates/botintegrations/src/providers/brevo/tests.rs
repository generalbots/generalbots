//! Deterministic offline tests for the Brevo adapter (#4793).

use std::collections::VecDeque;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use super::*;
use crate::providers::{redact_credentials, ProviderAdapter};

const FIXTURE: &str = include_str!("../../../tests/fixtures/brevo_fixture.json");

struct FakeTransport {
    requests: Mutex<Vec<BrevoRequest>>,
    responses: Mutex<VecDeque<Result<BrevoResponse, String>>>,
}

impl FakeTransport {
    fn new(responses: Vec<Result<BrevoResponse, String>>) -> Arc<Self> {
        Arc::new(Self {
            requests: Mutex::new(Vec::new()),
            responses: Mutex::new(responses.into()),
        })
    }

    fn requests(&self) -> Result<Vec<BrevoRequest>, String> {
        self.requests
            .lock()
            .map(|requests| requests.clone())
            .map_err(|_| "fake transport request lock poisoned".to_string())
    }
}

impl BrevoTransport for FakeTransport {
    fn send<'a>(
        &'a self,
        request: BrevoRequest,
    ) -> Pin<Box<dyn Future<Output = Result<BrevoResponse, String>> + Send + 'a>> {
        Box::pin(async move {
            if let Ok(mut requests) = self.requests.lock() {
                requests.push(request);
            }
            let mut responses = self
                .responses
                .lock()
                .map_err(|_| "fake transport response lock poisoned".to_string())?;
            responses
                .pop_front()
                .unwrap_or_else(|| Err("unexpected Brevo request".to_string()))
        })
    }
}

fn fixture() -> Result<Value, String> {
    serde_json::from_str(FIXTURE).map_err(|error| format!("fixture JSON invalid: {error}"))
}

fn response(value: &Value) -> Result<BrevoResponse, String> {
    Ok(BrevoResponse {
        status: 200,
        body: value.to_string().into_bytes(),
    })
}

fn status_response(status: u16, body: &str) -> Result<BrevoResponse, String> {
    Ok(BrevoResponse {
        status,
        body: body.as_bytes().to_vec(),
    })
}

fn adapter_with(
    responses: Vec<Result<BrevoResponse, String>>,
) -> (BrevoAdapter, Arc<FakeTransport>) {
    let transport = FakeTransport::new(responses);
    (BrevoAdapter::with_transport(transport.clone()), transport)
}

fn credentials() -> Value {
    json!({ "api_key": "synthetic-brevo-api-key" })
}

fn runtime() -> Result<tokio::runtime::Runtime, String> {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .map_err(|error| format!("tokio runtime failed: {error}"))
}

fn header<'a>(request: &'a BrevoRequest, name: &str) -> Option<&'a str> {
    request
        .headers
        .iter()
        .find(|(key, _)| *key == name)
        .map(|(_, value)| value.as_str())
}

fn body_json(request: &BrevoRequest) -> Result<Value, String> {
    let body = request
        .body
        .as_deref()
        .ok_or_else(|| "request body missing".to_string())?;
    serde_json::from_slice(body).map_err(|error| format!("request body invalid JSON: {error}"))
}

#[test]
fn catalog_exposes_all_five_verbs_with_risks_and_approval() {
    let adapter = BrevoAdapter::default();
    assert_eq!(adapter.provider(), "brevo");
    assert_eq!(adapter.implemented_actions(), BREVO_IMPLEMENTED_ACTIONS);
    assert_eq!(adapter.implemented_actions().len(), 5);
    let actions = adapter.safe_action_catalog();
    let names: Vec<&str> = actions.iter().map(|action| action.name.as_str()).collect();
    assert_eq!(
        names,
        vec![
            "brevo.messages.list",
            "brevo.messages.get",
            "brevo.domains.list",
            "brevo.messages.send",
            "brevo.domains.delete",
        ]
    );
    let risks: Vec<(&str, &str, bool)> = actions
        .iter()
        .map(|action| {
            (
                action.name.as_str(),
                action.risk.as_str(),
                action.requires_approval,
            )
        })
        .collect();
    assert_eq!(
        risks,
        vec![
            ("brevo.messages.list", "low", false),
            ("brevo.messages.get", "low", false),
            ("brevo.domains.list", "low", false),
            ("brevo.messages.send", "medium", true),
            ("brevo.domains.delete", "high", true),
        ]
    );
    let rendered = serde_json::to_string(&actions).unwrap_or_default().to_lowercase();
    for banned in ["secret", "token", "vault", "api_key", "password", "authorization"] {
        assert!(!rendered.contains(banned), "chat-safe metadata leaked {banned}");
    }
}

#[test]
fn messages_list_builds_paginated_filtered_request_and_returns_fixture() -> Result<(), String> {
    let data = fixture()?;
    let (adapter, transport) = adapter_with(vec![response(&data["messages_list"])]);
    let outcome = runtime()?.block_on(adapter.invoke(
        "brevo.messages.list",
        &credentials(),
        &json!({
            "limit": 10,
            "offset": "20",
            "email": "buyer@example.invalid",
            "message_id": "fixture-message-1",
            "template_id": 7,
            "date_from": "2026-01-01",
            "date_to": "2026-01-31T23:59:59Z",
            "sort": "asc"
        }),
    ))?;
    assert!(outcome.summary.contains("Listed Brevo transactional email messages."));
    assert!(outcome.summary.contains("status 200"));
    assert!(!outcome.truncated);
    assert_eq!(outcome.data["count"], json!(2));
    assert_eq!(
        outcome.data["transactionalEmails"].as_array().map(Vec::len),
        Some(2)
    );

    let requests = transport.requests()?;
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].method, reqwest::Method::GET);
    assert_eq!(
        requests[0].url,
        "https://api.brevo.com/v3/smtp/emails?limit=10&offset=20&email=buyer%40example.invalid&messageId=fixture-message-1&templateId=7&startDate=2026-01-01&endDate=2026-01-31T23%3A59%3A59Z&sort=asc"
    );
    assert_eq!(header(&requests[0], "api-key"), Some("synthetic-brevo-api-key"));
    assert_eq!(header(&requests[0], "authorization"), None);
    Ok(())
}

#[test]
fn messages_get_validates_and_encodes_the_message_id() -> Result<(), String> {
    let data = fixture()?;
    let (adapter, transport) = adapter_with(vec![response(&data["message_get"])]);
    let outcome = runtime()?.block_on(adapter.invoke(
        "messages.get",
        &credentials(),
        &json!({"resource_id": "00000000-0000-4000-8000-000000000001"}),
    ))?;
    assert_eq!(outcome.data["event"], json!("delivered"));
    let requests = transport.requests()?;
    assert_eq!(
        requests[0].url,
        "https://api.brevo.com/v3/smtp/emails/00000000-0000-4000-8000-000000000001"
    );
    Ok(())
}

#[test]
fn domains_list_returns_the_fixture_domains() -> Result<(), String> {
    let data = fixture()?;
    let (adapter, transport) = adapter_with(vec![response(&data["domains_list"])]);
    let outcome = runtime()?.block_on(adapter.invoke(
        "brevo.domains.list",
        &credentials(),
        &json!({}),
    ))?;
    assert_eq!(outcome.data["domains"][0]["domain_name"], json!("example.invalid"));
    let requests = transport.requests()?;
    assert_eq!(requests[0].url, "https://api.brevo.com/v3/senders/domains");
    Ok(())
}

#[test]
fn messages_send_builds_the_official_email_envelope() -> Result<(), String> {
    let data = fixture()?;
    let (adapter, transport) = adapter_with(vec![response(&data["message_send"])]);
    let outcome = runtime()?.block_on(adapter.invoke(
        "brevo.messages.send",
        &credentials(),
        &json!({
            "to": "buyer@example.invalid",
            "subject": "Fixture order",
            "body": "Your fixture order is ready.",
            "sender": "sender@example.invalid",
            "sender_name": "Fixture Sender",
            "html": "<p>Your fixture order is ready.</p>"
        }),
    ))?;
    assert_eq!(outcome.data["messageId"], json!("<fixture-message@example.invalid>"));
    let requests = transport.requests()?;
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].method, reqwest::Method::POST);
    assert_eq!(requests[0].url, "https://api.brevo.com/v3/smtp/email");
    assert_eq!(header(&requests[0], "api-key"), Some("synthetic-brevo-api-key"));
    let body = body_json(&requests[0])?;
    assert_eq!(
        body["sender"],
        json!({"email": "sender@example.invalid", "name": "Fixture Sender"})
    );
    assert_eq!(body["to"], json!([{"email": "buyer@example.invalid"}]));
    assert_eq!(body["subject"], json!("Fixture order"));
    assert_eq!(body["textContent"], json!("Your fixture order is ready."));
    assert_eq!(body["htmlContent"], json!("<p>Your fixture order is ready.</p>"));
    Ok(())
}

#[test]
fn messages_send_accepts_a_structured_data_envelope() -> Result<(), String> {
    let data = fixture()?;
    let (adapter, transport) = adapter_with(vec![response(&data["message_send"])]);
    runtime()?.block_on(adapter.invoke(
        "brevo.messages.send",
        &credentials(),
        &json!({
            "data": {
                "sender": {"name": "Fixture", "email": "sender@example.invalid"},
                "to": [{"email": "buyer@example.invalid"}],
                "subject": "Fixture HTML",
                "textContent": "Fixture text",
                "htmlContent": "<p>Fixture</p>"
            }
        }),
    ))?;
    let requests = transport.requests()?;
    let body = body_json(&requests[0])?;
    assert_eq!(body["htmlContent"], json!("<p>Fixture</p>"));
    assert_eq!(body["textContent"], json!("Fixture text"));
    assert_eq!(body["sender"]["name"], json!("Fixture"));
    Ok(())
}

#[test]
fn domains_delete_sends_delete_and_handles_no_content() -> Result<(), String> {
    let (adapter, transport) = adapter_with(vec![status_response(204, "")]);
    let outcome = runtime()?.block_on(adapter.invoke(
        "brevo.domains.delete",
        &credentials(),
        &json!({"domain_name": "Example.Invalid."}),
    ))?;
    assert_eq!(outcome.data["deleted"], json!(true));
    assert_eq!(outcome.data["status"], json!(204));
    let requests = transport.requests()?;
    assert_eq!(requests[0].method, reqwest::Method::DELETE);
    assert_eq!(
        requests[0].url,
        "https://api.brevo.com/v3/senders/domains/example.invalid"
    );
    Ok(())
}

#[test]
fn invalid_inputs_fail_before_any_network_call() -> Result<(), String> {
    let (adapter, transport) = adapter_with(Vec::new());
    let runtime = runtime()?;
    let unknown = runtime.block_on(adapter.invoke("brevo.unknown", &credentials(), &json!({})));
    assert_eq!(
        unknown.err().as_deref(),
        Some(crate::providers::ERR_ACTION_NOT_AVAILABLE)
    );
    let cases = [
        ("brevo.messages.get", json!({})),
        ("brevo.messages.list", json!({"limit": 0})),
        ("brevo.messages.list", json!({"limit": 101})),
        ("brevo.messages.list", json!({"sort": "sideways"})),
        ("brevo.messages.list", json!({"date_from": "yesterday"})),
        ("brevo.messages.list", json!({"email": "not-an-email"})),
        ("brevo.messages.send", json!({"to": "buyer@example.invalid", "subject": "Hi", "body": "Body"})),
        ("brevo.messages.send", json!({"to": "bad", "subject": "Hi", "body": "Body", "sender": "sender@example.invalid"})),
        ("brevo.domains.delete", json!({"domain_name": "https://evil.invalid/path"})),
    ];
    for (action, params) in cases {
        let result = runtime.block_on(adapter.invoke(action, &credentials(), &params));
        assert!(
            result
                .err()
                .as_deref()
                .is_some_and(|message| message.starts_with(crate::providers::ERR_INVALID_REQUEST)),
            "{action} must reject invalid input"
        );
    }
    let missing = runtime.block_on(adapter.invoke("brevo.domains.list", &json!({}), &json!({})));
    assert!(missing
        .err()
        .as_deref()
        .is_some_and(|message| message.starts_with(crate::providers::ERR_INVALID_REQUEST)));
    assert!(transport.requests()?.is_empty());
    Ok(())
}

#[test]
fn large_lists_are_capped_and_flagged_truncated() -> Result<(), String> {
    let items: Vec<Value> = (0..30)
        .map(|index| json!({"uuid": format!("fixture-{index}"), "event": "delivered"}))
        .collect();
    let many = json!({"count": 30, "transactionalEmails": items});
    let (adapter, _transport) = adapter_with(vec![response(&many)]);
    let outcome = runtime()?.block_on(adapter.invoke(
        "brevo.messages.list",
        &credentials(),
        &json!({}),
    ))?;
    assert!(outcome.truncated);
    assert_eq!(
        outcome.data["transactionalEmails"].as_array().map(Vec::len),
        Some(25)
    );
    Ok(())
}

#[test]
fn provider_errors_and_echoed_secrets_are_sanitized() -> Result<(), String> {
    let key_fragment = ["xkeysib-", "syntheticfixturekey123456"].concat();
    let echoed = json!({
        "messageId": "<fixture@example.invalid>",
        "api_key": key_fragment.clone(),
        "note": format!("leaked {key_fragment}")
    });
    let (adapter, _transport) = adapter_with(vec![
        status_response(429, "{\"message\":\"rate limited\"}"),
        response(&echoed),
    ]);
    let runtime = runtime()?;
    let limited = runtime.block_on(adapter.invoke(
        "brevo.messages.list",
        &credentials(),
        &json!({}),
    ));
    let error = limited.err().unwrap_or_default();
    assert!(error.contains("429"));
    assert!(!error.contains("rate limited"));
    let outcome = runtime.block_on(adapter.invoke(
        "brevo.messages.list",
        &credentials(),
        &json!({}),
    ))?;
    let rendered = redact_credentials(&outcome.data).to_string();
    assert!(rendered.contains("fixture@example.invalid"));
    assert!(!rendered.contains("xkeysib-"));
    assert!(!rendered.contains("syntheticfixturekey123456"));
    Ok(())
}

#[test]
fn verify_with_transport_calls_the_account_endpoint() -> Result<(), String> {
    let data = fixture()?;
    let transport = FakeTransport::new(vec![response(&data["account"])]);
    let credentials = BrevoCredentials::from_parts("synthetic-brevo-api-key")?;
    runtime()?.block_on(verify_with_transport(&credentials, transport.as_ref()))?;
    let requests = transport.requests()?;
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].url, "https://api.brevo.com/v3/account");
    assert_eq!(header(&requests[0], "api-key"), Some("synthetic-brevo-api-key"));
    Ok(())
}

#[test]
fn credentials_are_normalized_rotated_and_kept_out_of_configuration() -> Result<(), String> {
    let parsed = crate::request::split_request(&json!({
        "provider_slug": "brevo",
        "display_name": "Brevo Fixture",
        "auth_kind": "api_key",
        "api_key": "synthetic-brevo-api-key"
    }))
    .map_err(|error| error.to_string())?;
    assert_eq!(parsed.secrets, json!({"api_key": "synthetic-brevo-api-key"}));
    assert!(parsed.configuration.get("api_key").is_none());

    let stored = BrevoCredentials::from_stored(
        &parsed.secrets,
        &parsed.configuration,
    )?;
    assert_eq!(stored.api_key, "synthetic-brevo-api-key");
    let leaked = BrevoCredentials::from_stored(&json!({}), &json!({"api_key": "leaked"}));
    assert!(leaked.is_err());

    let mut rotation = json!({"api_key": "rotated-brevo-key"});
    merge_rotation("brevo", &mut rotation, &parsed.secrets)
        .map_err(|error| error.to_string())?;
    assert_eq!(rotation, json!({"api_key": "rotated-brevo-key"}));
    Ok(())
}
