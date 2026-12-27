//! Deterministic offline tests for the SendPulse adapter (#4795).

use std::collections::VecDeque;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use super::*;
use crate::providers::{redact_credentials, ProviderAdapter};

const FIXTURE: &str = include_str!("../../../tests/fixtures/sendpulse_fixture.json");

struct FakeTransport {
    requests: Mutex<Vec<SendPulseRequest>>,
    responses: Mutex<VecDeque<Result<SendPulseResponse, String>>>,
}

impl FakeTransport {
    fn new(responses: Vec<Result<SendPulseResponse, String>>) -> Arc<Self> {
        Arc::new(Self {
            requests: Mutex::new(Vec::new()),
            responses: Mutex::new(responses.into()),
        })
    }

    fn requests(&self) -> Result<Vec<SendPulseRequest>, String> {
        self.requests
            .lock()
            .map(|requests| requests.clone())
            .map_err(|_| "fake transport request lock poisoned".to_string())
    }
}

impl SendPulseTransport for FakeTransport {
    fn send<'a>(
        &'a self,
        request: SendPulseRequest,
    ) -> Pin<Box<dyn Future<Output = Result<SendPulseResponse, String>> + Send + 'a>> {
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
                .unwrap_or_else(|| Err("unexpected SendPulse request".to_string()))
        })
    }
}

fn fixture() -> Result<Value, String> {
    serde_json::from_str(FIXTURE).map_err(|error| format!("fixture JSON invalid: {error}"))
}

fn response(value: &Value) -> Result<SendPulseResponse, String> {
    Ok(SendPulseResponse {
        status: 200,
        body: value.to_string().into_bytes(),
    })
}

fn adapter_with(
    responses: Vec<Result<SendPulseResponse, String>>,
) -> (SendPulseAdapter, Arc<FakeTransport>) {
    let transport = FakeTransport::new(responses);
    (SendPulseAdapter::with_transport(transport.clone()), transport)
}

fn credentials() -> Value {
    json!({
        "client_id": "synthetic-sendpulse-client-id",
        "client_secret": "synthetic-sendpulse-client-secret"
    })
}

fn runtime() -> Result<tokio::runtime::Runtime, String> {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .map_err(|error| format!("tokio runtime failed: {error}"))
}

fn header<'a>(request: &'a SendPulseRequest, name: &str) -> Option<&'a str> {
    request
        .headers
        .iter()
        .find(|(key, _)| *key == name)
        .map(|(_, value)| value.as_str())
}

fn body_json(request: &SendPulseRequest) -> Result<Value, String> {
    let body = request
        .body
        .as_deref()
        .ok_or_else(|| "request body missing".to_string())?;
    serde_json::from_slice(body).map_err(|error| format!("request body invalid JSON: {error}"))
}

#[test]
fn messages_list_exchanges_oauth_credentials_and_returns_fixture() -> Result<(), String> {
    let data = fixture()?;
    let (adapter, transport) = adapter_with(vec![
        response(&data["token"]),
        response(&data["messages_list"]),
    ]);
    let outcome = runtime()?.block_on(adapter.invoke(
        "sendpulse.messages.list",
        &credentials(),
        &json!({"limit": 10, "offset": "20"}),
    ))?;
    assert!(outcome.summary.contains("Listed SendPulse email messages."));
    assert!(outcome.summary.contains("status 200"));
    assert!(!outcome.truncated);
    assert_eq!(outcome.data["count"], json!(2));
    assert_eq!(outcome.data["result"].as_array().map(Vec::len), Some(2));

    let requests = transport.requests()?;
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0].method, reqwest::Method::POST);
    assert_eq!(requests[0].url, "https://api.sendpulse.com/oauth/authorize");
    let token_body = body_json(&requests[0])?;
    assert_eq!(token_body["grant_type"], json!("client_credentials"));
    assert_eq!(token_body["client_id"], json!("synthetic-sendpulse-client-id"));
    assert_eq!(
        token_body["client_secret"],
        json!("synthetic-sendpulse-client-secret")
    );
    assert_eq!(requests[1].method, reqwest::Method::GET);
    assert_eq!(
        requests[1].url,
        "https://api.sendpulse.com/smtp/emails?limit=10&offset=20"
    );
    assert_eq!(
        header(&requests[1], "authorization"),
        Some("Bearer synthetic-sendpulse-access-token")
    );
    Ok(())
}

#[test]
fn messages_get_encodes_the_message_id() -> Result<(), String> {
    let data = fixture()?;
    let (adapter, transport) = adapter_with(vec![
        response(&data["token"]),
        response(&data["message_get"]),
    ]);
    let outcome = runtime()?.block_on(adapter.invoke(
        "messages.get",
        &credentials(),
        &json!({"resource_id": "fixture/message 1"}),
    ))?;
    assert_eq!(outcome.data["status"], json!("delivered"));
    let requests = transport.requests()?;
    assert_eq!(requests.len(), 2);
    assert_eq!(
        requests[1].url,
        "https://api.sendpulse.com/smtp/emails/fixture%2Fmessage%201"
    );
    Ok(())
}

#[test]
fn domains_list_returns_the_fixture_domains() -> Result<(), String> {
    let data = fixture()?;
    let (adapter, transport) = adapter_with(vec![
        response(&data["token"]),
        response(&data["domains_list"]),
    ]);
    let outcome = runtime()?.block_on(adapter.invoke(
        "sendpulse.domains.list",
        &credentials(),
        &json!({"limit": 5}),
    ))?;
    assert_eq!(outcome.data["result"][0]["domain"], json!("example.invalid"));
    let requests = transport.requests()?;
    assert_eq!(
        requests[1].url,
        "https://api.sendpulse.com/smtp/domains?limit=5"
    );
    Ok(())
}

#[test]
fn messages_send_builds_the_official_email_envelope() -> Result<(), String> {
    let data = fixture()?;
    let (adapter, transport) = adapter_with(vec![
        response(&data["token"]),
        response(&data["message_send"]),
    ]);
    let outcome = runtime()?.block_on(adapter.invoke(
        "sendpulse.messages.send",
        &credentials(),
        &json!({
            "to": "buyer@example.invalid",
            "subject": "Fixture order",
            "body": "Your fixture order is ready.",
            "from": "sender@example.invalid"
        }),
    ))?;
    assert_eq!(outcome.data["result"], json!(true));
    assert_eq!(outcome.data["id"], json!("fixture-sent-message"));
    let requests = transport.requests()?;
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[1].method, reqwest::Method::POST);
    assert_eq!(requests[1].url, "https://api.sendpulse.com/smtp/emails");
    let body = body_json(&requests[1])?;
    assert_eq!(body["email"]["subject"], json!("Fixture order"));
    assert_eq!(body["email"]["text"], json!("Your fixture order is ready."));
    assert_eq!(body["email"]["to"][0]["email"], json!("buyer@example.invalid"));
    assert_eq!(body["email"]["from"]["email"], json!("sender@example.invalid"));
    Ok(())
}

#[test]
fn messages_send_accepts_a_structured_data_envelope() -> Result<(), String> {
    let data = fixture()?;
    let (adapter, transport) = adapter_with(vec![
        response(&data["token"]),
        response(&data["message_send"]),
    ]);
    let outcome = runtime()?.block_on(adapter.invoke(
        "messages.send",
        &credentials(),
        &json!({
            "data": {
                "subject": "Fixture HTML",
                "html": "<p>Fixture</p>",
                "to": [{"email": "buyer@example.invalid"}],
                "from": {"name": "Fixture", "email": "sender@example.invalid"}
            }
        }),
    ))?;
    assert_eq!(outcome.data["result"], json!(true));
    let requests = transport.requests()?;
    let body = body_json(&requests[1])?;
    assert_eq!(body["email"]["html"], json!("<p>Fixture</p>"));
    assert_eq!(body["email"]["from"]["name"], json!("Fixture"));
    Ok(())
}

#[test]
fn domains_delete_uses_delete_and_returns_fixture() -> Result<(), String> {
    let data = fixture()?;
    let (adapter, transport) = adapter_with(vec![
        response(&data["token"]),
        response(&data["domain_delete"]),
    ]);
    let outcome = runtime()?.block_on(adapter.invoke(
        "sendpulse.domains.delete",
        &credentials(),
        &json!({"resource_id": "example.invalid"}),
    ))?;
    assert_eq!(outcome.data["result"], json!(true));
    let requests = transport.requests()?;
    assert_eq!(requests[1].method, reqwest::Method::DELETE);
    assert_eq!(
        requests[1].url,
        "https://api.sendpulse.com/smtp/domains/example.invalid"
    );
    Ok(())
}

#[test]
fn a_preissued_access_token_skips_the_oauth_exchange() -> Result<(), String> {
    let data = fixture()?;
    let (adapter, transport) = adapter_with(vec![response(&data["domains_list"])]);
    let outcome = runtime()?.block_on(adapter.invoke(
        "sendpulse.domains.list",
        &json!({"access_token": "synthetic-preissued-token"}),
        &json!({}),
    ))?;
    assert_eq!(outcome.data["count"], json!(1));
    let requests = transport.requests()?;
    assert_eq!(requests.len(), 1);
    assert_eq!(
        requests[0].url,
        "https://api.sendpulse.com/smtp/domains"
    );
    assert_eq!(
        header(&requests[0], "authorization"),
        Some("Bearer synthetic-preissued-token")
    );
    Ok(())
}

#[test]
fn invalid_inputs_fail_before_any_network_call() -> Result<(), String> {
    let (adapter, transport) = adapter_with(Vec::new());
    let unknown = runtime()?.block_on(adapter.invoke("sendpulse.unknown", &credentials(), &json!({})));
    assert_eq!(
        unknown.err().as_deref(),
        Some(crate::providers::ERR_ACTION_NOT_AVAILABLE)
    );
    let missing_id = runtime()?.block_on(adapter.invoke(
        "sendpulse.messages.get",
        &credentials(),
        &json!({}),
    ));
    assert!(missing_id
        .err()
        .as_deref()
        .is_some_and(|message| message.starts_with(crate::providers::ERR_INVALID_REQUEST)));
    let bad_limit = runtime()?.block_on(adapter.invoke(
        "sendpulse.messages.list",
        &credentials(),
        &json!({"limit": 0}),
    ));
    assert!(bad_limit
        .err()
        .as_deref()
        .is_some_and(|message| message.starts_with(crate::providers::ERR_INVALID_REQUEST)));
    let missing_credentials =
        runtime()?.block_on(adapter.invoke("sendpulse.domains.list", &json!({}), &json!({})));
    assert!(missing_credentials
        .err()
        .as_deref()
        .is_some_and(|message| message.starts_with(crate::providers::ERR_INVALID_REQUEST)));
    assert!(transport.requests()?.is_empty());
    Ok(())
}

#[test]
fn large_lists_are_capped_and_flagged_truncated() -> Result<(), String> {
    let data = fixture()?;
    let items: Vec<Value> = (0..30)
        .map(|index| json!({"id": format!("fixture-{index}"), "status": "sent"}))
        .collect();
    let many = json!({"result": items, "count": 30});
    let (adapter, _transport) = adapter_with(vec![response(&data["token"]), response(&many)]);
    let outcome = runtime()?.block_on(adapter.invoke(
        "sendpulse.messages.list",
        &credentials(),
        &json!({}),
    ))?;
    assert!(outcome.truncated);
    assert_eq!(outcome.data["result"].as_array().map(Vec::len), Some(25));
    Ok(())
}

#[test]
fn echoed_tokens_are_redacted_from_outcomes() -> Result<(), String> {
    let data = fixture()?;
    let echoed = json!({
        "result": true,
        "access_token": "synthetic-echoed-token",
        "client_secret": "synthetic-echoed-secret"
    });
    let (adapter, _transport) = adapter_with(vec![response(&data["token"]), response(&echoed)]);
    let outcome = runtime()?.block_on(adapter.invoke(
        "sendpulse.messages.send",
        &credentials(),
        &json!({"to": "buyer@example.invalid", "subject": "Fixture", "body": "Fixture"}),
    ))?;
    let rendered = redact_credentials(&outcome.data).to_string();
    assert!(rendered.contains("\"result\":true"));
    assert!(!rendered.contains("synthetic-echoed-token"));
    assert!(!rendered.contains("synthetic-echoed-secret"));
    Ok(())
}

#[test]
fn verify_with_transport_exchanges_token_and_reads_domains() -> Result<(), String> {
    let data = fixture()?;
    let transport = FakeTransport::new(vec![
        response(&data["token"]),
        response(&data["domains_list"]),
    ]);
    let creds = SendPulseCredentials::from_parts(
        Some("synthetic-id"),
        Some("synthetic-secret"),
        None,
    )?;
    runtime()?.block_on(verify_with_transport(&creds, transport.as_ref()))?;
    let requests = transport.requests()?;
    assert_eq!(requests.len(), 2);
    assert_eq!(
        requests[1].url,
        "https://api.sendpulse.com/smtp/domains"
    );
    Ok(())
}
