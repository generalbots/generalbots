//! External contract test pinning the public Brevo adapter surface (#4793).

use std::collections::VecDeque;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use botintegrations::providers::brevo::{
    BrevoAdapter, BrevoRequest, BrevoResponse, BrevoTransport, RestBrevoTransport,
    BREVO_IMPLEMENTED_ACTIONS,
};
use botintegrations::providers::ProviderAdapter;
use serde_json::{json, Value};

const FIXTURE: &str = include_str!("fixtures/brevo_fixture.json");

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
                .map_err(|_| "fake transport lock poisoned".to_string())?;
            responses
                .pop_front()
                .unwrap_or_else(|| Err("unexpected Brevo contract request".to_string()))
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

fn credentials() -> Value {
    json!({"api_key": "synthetic-contract-brevo-key"})
}

#[test]
fn public_surface_exposes_all_five_catalog_verbs() {
    let adapter = BrevoAdapter::default();
    assert_eq!(adapter.provider(), "brevo");
    assert_eq!(adapter.implemented_actions(), BREVO_IMPLEMENTED_ACTIONS);
    assert_eq!(adapter.implemented_actions().len(), 5);
    assert_eq!(adapter.safe_action_catalog().len(), 5);
    let _ = RestBrevoTransport;
}

#[test]
fn fixture_runs_every_brevo_verb_offline() -> Result<(), String> {
    let data = fixture()?;
    let calls = [
        ("brevo.messages.list", json!({"limit": 10}), "messages_list"),
        (
            "brevo.messages.get",
            json!({"resource_id": "00000000-0000-4000-8000-000000000001"}),
            "message_get",
        ),
        ("brevo.domains.list", json!({}), "domains_list"),
        (
            "brevo.messages.send",
            json!({
                "to": "buyer@example.invalid",
                "subject": "Fixture contract",
                "body": "Fixture contract body",
                "sender": "sender@example.invalid"
            }),
            "message_send",
        ),
        (
            "brevo.domains.delete",
            json!({"domain_name": "example.invalid"}),
            "domain_delete",
        ),
    ];
    for (action, params, fixture_key) in calls {
        let transport = FakeTransport::new(vec![response(&data[fixture_key])]);
        let adapter = BrevoAdapter::with_transport(transport.clone());
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .map_err(|error| format!("tokio runtime failed: {error}"))?;
        let outcome = runtime.block_on(adapter.invoke(action, &credentials(), &params))?;
        if action == "brevo.domains.delete" {
            assert_eq!(outcome.data["deleted"], json!(true));
        } else {
            assert_eq!(
                outcome.data, data[fixture_key],
                "{action} must return the fixture payload"
            );
        }
        let requests = transport
            .requests
            .lock()
            .map_err(|_| "fake transport lock poisoned".to_string())?;
        assert_eq!(requests.len(), 1, "{action} must call the provider once");
        assert!(requests[0].url.starts_with("https://api.brevo.com/v3/"));
        let api_key = requests[0]
            .headers
            .iter()
            .find(|(key, _)| *key == "api-key")
            .map(|(_, value)| value.as_str());
        assert_eq!(api_key, Some("synthetic-contract-brevo-key"));
    }
    Ok(())
}

#[test]
fn credentials_are_required_and_unknown_actions_are_rejected() -> Result<(), String> {
    let transport = FakeTransport::new(Vec::new());
    let adapter = BrevoAdapter::with_transport(transport);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .map_err(|error| format!("tokio runtime failed: {error}"))?;
    let unknown = runtime.block_on(adapter.invoke("brevo.nope", &credentials(), &json!({})));
    assert_eq!(
        unknown.err().as_deref(),
        Some(botintegrations::providers::ERR_ACTION_NOT_AVAILABLE)
    );
    let missing = runtime.block_on(adapter.invoke("brevo.domains.list", &json!({}), &json!({})));
    assert!(missing
        .err()
        .as_deref()
        .is_some_and(|message| message.starts_with(botintegrations::providers::ERR_INVALID_REQUEST)));
    Ok(())
}
