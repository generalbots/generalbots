//! Deterministic offline verification of the Mailjet adapter (#4794).
//!
//! Every test consumes the synthetic JSON fixture in `tests/fixtures/` and
//! exercises pure request/response builders; no network, server or Vault is
//! involved. Fixture credentials are placeholders, never live values.

use super::{build_request, shape_outcome, MailjetAdapter, MAILJET_IMPLEMENTED_ACTIONS};
use crate::providers::generic::MAX_LIST_ITEMS;
use crate::providers::redact_credentials;
use crate::providers::rest_client::RestRequest;
use crate::providers::{ProviderAdapter, ERR_ACTION_NOT_AVAILABLE};
use base64::Engine as _;
use serde_json::{json, Value};

const FIXTURE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/mailjet_fixture.json"
));

fn fixture() -> Result<Value, String> {
    serde_json::from_str(FIXTURE).map_err(|error| format!("fixture JSON invalid: {error}"))
}

fn header<'a>(request: &'a RestRequest, name: &str) -> Option<&'a str> {
    request
        .headers
        .iter()
        .find(|(key, _)| *key == name)
        .map(|(_, value)| value.as_str())
}

fn encoded_body(request: &RestRequest) -> Result<Value, String> {
    let Some(bytes) = request.body.as_deref() else {
        return Err("request body is missing".to_string());
    };
    serde_json::from_slice(bytes).map_err(|error| format!("request body JSON invalid: {error}"))
}

fn serialized(value: &Value) -> Result<Vec<u8>, String> {
    serde_json::to_vec(value).map_err(|error| format!("fixture serialization failed: {error}"))
}

#[test]
fn list_and_get_requests_use_mailjet_rest_paths_and_basic_auth() -> Result<(), String> {
    let data = fixture()?;
    let credentials = &data["credentials"];
    let expected_auth = format!(
        "Basic {}",
        base64::engine::general_purpose::STANDARD
            .encode("synthetic-mailjet-key:synthetic-mailjet-secret")
    );

    let list = build_request(
        "mailjet.messages.list",
        credentials,
        &json!({ "limit": 25 }),
    )?;
    assert_eq!(list.request.method, reqwest::Method::GET);
    assert_eq!(
        list.request.url,
        "https://api.mailjet.com/v3/REST/message?Limit=25"
    );
    assert_eq!(
        header(&list.request, "authorization"),
        Some(expected_auth.as_str())
    );
    assert_eq!(
        header(&list.request, "user-agent"),
        Some("generalbots-botintegrations")
    );
    assert_eq!(list.summary, "Listed Mailjet messages.");
    assert!(list.read);

    let get = build_request(
        "mailjet.messages.get",
        credentials,
        &json!({ "resource_id": "a b/1" }),
    )?;
    assert_eq!(get.request.method, reqwest::Method::GET);
    assert_eq!(
        get.request.url,
        "https://api.mailjet.com/v3/REST/message/a%20b%2F1"
    );

    let alias = build_request(
        "mailjet.messages.list",
        &data["credentials_alias"],
        &json!({}),
    )?;
    assert_eq!(
        header(&alias.request, "authorization"),
        Some(expected_auth.as_str())
    );
    assert_eq!(alias.request.url, "https://api.mailjet.com/v3/REST/message");
    Ok(())
}

#[test]
fn domain_requests_cover_list_and_destructive_delete() -> Result<(), String> {
    let data = fixture()?;
    let credentials = &data["credentials"];

    let list = build_request(
        "mailjet.domains.list",
        credentials,
        &json!({ "limit": 5 }),
    )?;
    assert_eq!(list.request.method, reqwest::Method::GET);
    assert_eq!(
        list.request.url,
        "https://api.mailjet.com/v3/REST/domain?Limit=5"
    );
    assert_eq!(list.summary, "Listed Mailjet sending domains.");
    assert!(list.read);

    let delete = build_request(
        "mailjet.domains.delete",
        credentials,
        &json!({ "resource_id": "domain 1" }),
    )?;
    assert_eq!(delete.request.method, reqwest::Method::DELETE);
    assert_eq!(
        delete.request.url,
        "https://api.mailjet.com/v3/REST/domain/domain%201"
    );
    assert!(!delete.read);
    Ok(())
}

#[test]
fn send_request_wraps_catalog_fields_in_mailjet_messages_array() -> Result<(), String> {
    let data = fixture()?;
    let credentials = &data["credentials"];
    let sent = build_request(
        "mailjet.messages.send",
        credentials,
        &json!({
            "to": "recipient@example.invalid",
            "subject": "Fixture welcome",
            "body": "Hello from the offline fixture"
        }),
    )?;
    assert_eq!(sent.request.method, reqwest::Method::POST);
    assert_eq!(sent.request.url, "https://api.mailjet.com/v3.1/send");
    assert_eq!(
        header(&sent.request, "content-type"),
        Some("application/json")
    );
    assert!(!sent.read);
    assert!(sent.summary.contains("Mailjet"));

    let body = encoded_body(&sent.request)?;
    assert_eq!(body["Messages"].as_array().map(Vec::len), Some(1));
    assert_eq!(
        body["Messages"][0]["To"][0]["Email"],
        json!("recipient@example.invalid")
    );
    assert_eq!(
        body["Messages"][0]["From"]["Email"],
        json!("sender@example.invalid")
    );
    assert_eq!(body["Messages"][0]["Subject"], json!("Fixture welcome"));
    assert_eq!(
        body["Messages"][0]["TextPart"],
        json!("Hello from the offline fixture")
    );
    Ok(())
}

#[test]
fn send_request_accepts_raw_mailjet_data_and_rejects_invalid_inputs() -> Result<(), String> {
    let data = fixture()?;
    let credentials = &data["credentials"];
    let raw = build_request(
        "mailjet.messages.send",
        credentials,
        &json!({
            "data": {
                "To": [{ "Email": "recipient@example.invalid" }],
                "From": { "Email": "sender@example.invalid" },
                "Subject": "Fixture raw message",
                "TextPart": "Raw body"
            }
        }),
    )?;
    let body = encoded_body(&raw.request)?;
    assert_eq!(
        body["Messages"][0]["Subject"],
        json!("Fixture raw message")
    );

    let array = build_request(
        "mailjet.messages.send",
        credentials,
        &json!({
            "data": [
                { "To": [{ "Email": "one@example.invalid" }], "Subject": "One" },
                { "To": [{ "Email": "two@example.invalid" }], "Subject": "Two" }
            ]
        }),
    )?;
    let body = encoded_body(&array.request)?;
    assert_eq!(body["Messages"].as_array().map(Vec::len), Some(2));

    assert!(build_request("mailjet.messages.list", &json!({}), &json!({})).is_err());
    assert!(build_request(
        "mailjet.messages.list",
        credentials,
        &json!({ "limit": 0 })
    )
    .is_err());
    assert!(build_request(
        "mailjet.messages.list",
        credentials,
        &json!({ "limit": 1001 })
    )
    .is_err());
    assert!(build_request(
        "mailjet.messages.send",
        credentials,
        &json!({
            "to": "not-an-email",
            "subject": "Fixture",
            "body": "Body"
        })
    )
    .is_err());
    assert!(build_request(
        "mailjet.messages.send",
        credentials,
        &json!({
            "to": "recipient@example.invalid",
            "subject": "Bad\nsubject",
            "body": "Body"
        })
    )
    .is_err());
    let unknown = build_request("mailjet.unknown", credentials, &json!({}));
    assert_eq!(unknown.err(), Some(ERR_ACTION_NOT_AVAILABLE.to_string()));
    Ok(())
}

#[test]
fn fixture_responses_shape_and_redact_deterministically() -> Result<(), String> {
    let data = fixture()?;

    let list_bytes = serialized(&data["messages_list"])?;
    let list = shape_outcome("Listed Mailjet messages.", true, 200, &list_bytes);
    assert_eq!(list.data["Count"], json!(2));
    assert_eq!(list.data["Data"][0]["ID"], json!("mj-message-1"));
    assert_eq!(list.data["Data"][1]["Status"], json!("queued"));
    assert!(!list.truncated);
    assert!(list.summary.contains("status 200"));

    let get_bytes = serialized(&data["message_get"])?;
    let get = shape_outcome("Read a Mailjet message.", true, 200, &get_bytes);
    assert_eq!(get.data["Data"][0]["ArrivedAt"], json!("2026-01-15T09:00:00Z"));

    let domain_bytes = serialized(&data["domains_list"])?;
    let domains = shape_outcome("Listed Mailjet sending domains.", true, 200, &domain_bytes);
    assert_eq!(domains.data["Data"][0]["Domain"], json!("example.invalid"));
    assert_eq!(domains.data["Data"][0]["IsDefault"], json!(true));

    let send_bytes = serialized(&data["send_response"])?;
    let sent = shape_outcome("Sent a transactional email via Mailjet.", false, 200, &send_bytes);
    assert_eq!(sent.data["Messages"][0]["Status"], json!("success"));
    assert_eq!(
        sent.data["Messages"][0]["To"][0]["MessageUUID"],
        json!("fixture-uuid-0001")
    );

    let hostile_bytes = serialized(&data["hostile_response"])?;
    let hostile = shape_outcome("Listed Mailjet messages.", true, 200, &hostile_bytes);
    let redacted = redact_credentials(&hostile.data);
    let rendered = redacted.to_string();
    assert!(!rendered.contains("api_secret"));
    assert!(!rendered.contains("synthetic-mailjet-secret"));
    assert_eq!(redacted["Data"][0]["ID"], json!("mj-message-3"));
    Ok(())
}

#[test]
fn response_lists_are_capped_and_metadata_is_llm_safe() -> Result<(), String> {
    let items: Vec<Value> = (0..30).map(|index| json!({ "id": index })).collect();
    let bytes = serialized(&Value::Array(items))?;
    let outcome = shape_outcome("Listed Mailjet messages.", true, 200, &bytes);
    assert!(outcome.truncated);
    assert_eq!(outcome.data.as_array().map(Vec::len), Some(MAX_LIST_ITEMS));

    let adapter = MailjetAdapter;
    assert_eq!(adapter.provider(), "mailjet");
    assert_eq!(adapter.implemented_actions(), MAILJET_IMPLEMENTED_ACTIONS);
    let catalog = adapter.safe_action_catalog();
    let names: Vec<&str> = catalog.iter().map(|action| action.name.as_str()).collect();
    assert_eq!(names, MAILJET_IMPLEMENTED_ACTIONS.to_vec());
    let rendered = serde_json::to_string(&catalog).map_err(|error| error.to_string())?;
    for banned in [
        "secret",
        "token",
        "vault",
        "password",
        "authorization",
        "api_key",
    ] {
        assert!(
            !rendered.to_lowercase().contains(banned),
            "LLM-safe metadata leaked {banned}"
        );
    }
    Ok(())
}
