//! External contract test pinning the public SendPulse adapter surface (#4795).

use std::collections::VecDeque;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use botintegrations::providers::sendpulse::{
    SendPulseAdapter, SendPulseRequest, SendPulseResponse, SendPulseTransport,
    SENDPULSE_IMPLEMENTED_ACTIONS,
};
use botintegrations::providers::ProviderAdapter;
use serde_json::{json, Value};

const FIXTURE: &str = include_str!("fixtures/sendpulse_fixture.json");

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
                .map_err(|_| "fake transport lock poisoned".to_string())?;
            responses
                .pop_front()
                .unwrap_or_else(|| Err("unexpected SendPulse contract request".to_string()))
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

fn credentials() -> Value {
    json!({
        "client_id": "synthetic-contract-client",
        "client_secret": "synthetic-contract-secret"
    })
}

#[test]
fn public_surface_exposes_all_five_catalog_verbs() {
    let adapter = SendPulseAdapter::default();
    assert_eq!(adapter.provider(), "sendpulse");
    assert_eq!(
        adapter.implemented_actions(),
        SENDPULSE_IMPLEMENTED_ACTIONS
    );
    assert_eq!(adapter.implemented_actions().len(), 5);
    assert_eq!(adapter.safe_action_catalog().len(), 5);
}

#[test]
fn fixture_runs_every_sendpulse_verb_offline() -> Result<(), String> {
    let data = fixture()?;
    let calls = [
        (
            "sendpulse.messages.list",
            json!({"limit": 10}),
            "messages_list",
        ),
        (
            "sendpulse.messages.get",
            json!({"resource_id": "fixture-message-1"}),
            "message_get",
        ),
        ("sendpulse.domains.list", json!({}), "domains_list"),
        (
            "sendpulse.messages.send",
            json!({
                "to": "buyer@example.invalid",
                "subject": "Fixture contract",
                "body": "Fixture contract body"
            }),
            "message_send",
        ),
        (
            "sendpulse.domains.delete",
            json!({"resource_id": "example.invalid"}),
            "domain_delete",
        ),
    ];
    for (action, params, fixture_key) in calls {
        let transport = FakeTransport::new(vec![
            response(&data["token"]),
            response(&data[fixture_key]),
        ]);
        let adapter = SendPulseAdapter::with_transport(transport.clone());
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .map_err(|error| format!("tokio runtime failed: {error}"))?;
        let outcome = runtime.block_on(adapter.invoke(action, &credentials(), &params))?;
        assert_eq!(
            outcome.data,
            data[fixture_key],
            "{action} must return the fixture payload"
        );
        let requests = transport
            .requests
            .lock()
            .map_err(|_| "fake transport lock poisoned".to_string())?;
        assert_eq!(requests.len(), 2, "{action} must exchange then call once");
        assert_eq!(requests[0].url, "https://api.sendpulse.com/oauth/authorize");
        assert!(requests[1].url.starts_with("https://api.sendpulse.com/smtp/"));
    }
    Ok(())
}

#[test]
fn credentials_are_required_and_unknown_actions_are_rejected() -> Result<(), String> {
    let transport = FakeTransport::new(Vec::new());
    let adapter = SendPulseAdapter::with_transport(transport);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .map_err(|error| format!("tokio runtime failed: {error}"))?;
    let unknown = runtime.block_on(adapter.invoke("sendpulse.nope", &credentials(), &json!({})));
    assert_eq!(
        unknown.err().as_deref(),
        Some(botintegrations::providers::ERR_ACTION_NOT_AVAILABLE)
    );
    let missing = runtime.block_on(adapter.invoke("sendpulse.domains.list", &json!({}), &json!({})));
    assert!(missing
        .err()
        .as_deref()
        .is_some_and(|message| message.starts_with(botintegrations::providers::ERR_INVALID_REQUEST)));
    Ok(())
}
