use super::super::contracts;
use super::super::session::ChatSessionKey;
use super::super::turn::{OutboundTurn, ReplyTarget};
use super::{build_body, build_url, method_of, placeholders, read_path, resolve_literal, set_path};
use serde_json::Map;
use uuid::Uuid;

fn chat_key() -> ChatSessionKey {
    ChatSessionKey::new(Uuid::new_v4(), "slack", "C123")
}

fn turn(text: &str) -> OutboundTurn {
    OutboundTurn {
        key: chat_key(),
        session_id: Uuid::new_v4(),
        text: text.to_string(),
        attachments: Vec::new(),
        reply: None,
        is_final: true,
        chunk_index: None,
    }
}

#[test]
fn a_dotted_path_builds_the_nesting_the_api_expects() {
    let mut fields = Map::new();
    set_path(&mut fields, "message.text", "hello");
    set_path(&mut fields, "recipient.id", "1001");
    set_path(&mut fields, "thread.name", "spaces/x/threads/y");
    assert_eq!(fields["message"]["text"], "hello");
    assert_eq!(fields["recipient"]["id"], "1001");
    assert_eq!(fields["thread"]["name"], "spaces/x/threads/y");
}

#[test]
fn a_flat_path_is_a_plain_field() {
    let mut fields = Map::new();
    set_path(&mut fields, "text", "hello");
    assert_eq!(fields["text"], "hello");
}

#[test]
fn an_empty_path_writes_nothing() {
    let mut fields = Map::new();
    set_path(&mut fields, "", "hello");
    set_path(&mut fields, ".", "hello");
    assert!(fields.is_empty());
}

#[test]
fn the_message_id_is_read_back_from_the_documented_path() {
    let payload = serde_json::json!({ "ts": "1710000.000100" });
    assert_eq!(read_path(&payload, "ts").as_deref(), Some("1710000.000100"));
    assert_eq!(read_path(&payload, "message.id"), None);
    assert_eq!(read_path(&payload, ""), None);
    assert_eq!(read_path(&serde_json::json!("plain"), "ts"), None);
}

#[test]
fn the_method_defaults_to_post_for_an_unknown_verb() {
    assert_eq!(method_of("PUT"), reqwest::Method::PUT);
    assert_eq!(method_of("patch"), reqwest::Method::PATCH);
    assert_eq!(method_of(""), reqwest::Method::POST);
}

/// A placeholder the contract forgot must fail the turn with a message
/// instead of sending a URL that still contains `{chat}`.
#[test]
fn an_unsubstituted_placeholder_is_refused() {
    let ok = build_url(contracts::DISCORD, "", "channel-1", "token", "txn-1");
    assert_eq!(
        ok.as_ref().map(|url| url.as_str()),
        Ok("https://discord.com/api/v10/channels/channel-1/messages")
    );

    let mut broken = contracts::DISCORD;
    broken.url = "https://example.invalid/{room}/messages";
    let error = build_url(broken, "", "channel-1", "token", "txn-1")
        .expect_err("placeholder must be refused");
    assert!(error.contains("placeholder"), "{error}");
    assert!(error.contains("{room}"), "{error}");
}

/// AC3 — a threaded reply carries the thread id the contract names, in the
/// chat it answers.
#[test]
fn a_threaded_reply_carries_the_thread_field() {
    let contract = contracts::SLACK;
    let mut reply_turn = turn("answer");
    reply_turn.reply = Some(ReplyTarget {
        platform_thread_id: Some("1710000.000100".to_string()),
        turn_id: Some("turn-9".to_string()),
    });
    let body = build_body(contract, &reply_turn, &[]);
    assert_eq!(body["channel"], "C123");
    assert_eq!(body["text"], "answer");
    assert_eq!(body["thread_ts"], "1710000.000100");
}

/// A literal `{field}` in a contract is substituted with the credential, so
/// a platform that needs a sender id never carries one in source.
#[test]
fn a_literal_credential_placeholder_is_substituted() {
    let literals = vec![("sender-id".to_string(), "abc123".to_string())];
    assert_eq!(resolve_literal("{sender-id}", &literals), "abc123");
    assert_eq!(resolve_literal("text", &literals), "text");
    assert_eq!(resolve_literal("{missing}", &literals), "{missing}");
}

#[test]
fn the_placeholders_a_template_references_are_listed_in_order() {
    assert_eq!(placeholders("{sender-id}"), vec!["sender-id".to_string()]);
    assert_eq!(
        placeholders("{a}-{b}"),
        vec!["a".to_string(), "b".to_string()]
    );
    assert!(placeholders("text").is_empty());
}

/// A contract with no text and no attachments must still be a valid body,
/// so a platform that only accepts a chat id is not sent an empty string.
#[test]
fn an_empty_turn_builds_a_body_without_a_text_field() {
    let body = build_body(contracts::MESSENGER, &turn(""), &[]);
    assert!(body.get("message").is_none());
    assert_eq!(body["messaging_type"], "RESPONSE");
}

#[test]
fn a_numeric_segment_writes_an_array_the_platform_array_apis_need() {
    let mut fields = Map::new();
    set_path(&mut fields, "messages.0.text", "hello");
    set_path(&mut fields, "messages.0.type", "text");
    assert_eq!(fields["messages"][0]["text"], "hello");
    assert_eq!(fields["messages"][0]["type"], "text");
}

#[test]
fn the_message_id_is_read_back_from_an_array_element() {
    let payload = serde_json::json!({ "successful_receiver_uuids": ["abc"] });
    assert_eq!(
        read_path(&payload, "successful_receiver_uuids.0").as_deref(),
        Some("abc")
    );
}

#[test]
fn a_form_encoded_contract_encodes_arrays_and_objects_as_json_text() {
    let body = build_body(contracts::KAKAO, &turn("hello"), &[]);
    let encoded = super::form_body(&body);
    assert!(
        encoded.contains("receiver_uuids=%5B%22C123%22%5D"),
        "{encoded}"
    );
    assert!(
        encoded.contains(
            "template_object=%7B%22object_type%22%3A%22text%22%2C%22text%22%3A%22hello%22%7D"
        ),
        "{encoded}"
    );
}

#[test]
fn a_form_encoded_contract_resolves_credential_literals() {
    let body = build_body(
        contracts::THREEMA,
        &turn("hello"),
        &[
            ("from-id".to_string(), "*GATEWAY".to_string()),
            ("gateway-secret".to_string(), "secret".to_string()),
        ],
    );
    assert_eq!(body["from"], "*GATEWAY");
    assert_eq!(body["secret"], "secret");
    assert_eq!(body["to"], "C123");
    let encoded = super::form_body(&body);
    assert!(encoded.contains("from=%2AGATEWAY"), "{encoded}");
    assert!(encoded.contains("secret=secret"), "{encoded}");
}

#[test]
fn a_rocket_chat_carries_the_user_id_header_from_a_credential() {
    let contract = contracts::ROCKET_CHAT;
    assert_eq!(contract.auth_header, "X-Auth-Token");
    assert_eq!(contract.const_headers[0].0, "X-User-Id");
}

/// A credential source a test can hand the transport: the production reader
/// resolves Vault, and this one resolves a map, so the exact request a
/// provider receives is provable offline (#3094).
#[derive(Debug)]
struct FixedCredentials(std::collections::HashMap<String, String>);

impl FixedCredentials {
    fn new(fields: &[(&str, &str)]) -> std::sync::Arc<Self> {
        std::sync::Arc::new(Self(
            fields
                .iter()
                .map(|(key, value)| ((*key).to_string(), (*value).to_string()))
                .collect(),
        ))
    }
}

impl super::super::credentials::CredentialSource for FixedCredentials {
    fn read(&self, _bot_id: &Uuid, field: &str) -> Option<String> {
        self.0.get(field).cloned()
    }
}

fn mattermost_turn(text: &str) -> OutboundTurn {
    OutboundTurn {
        key: ChatSessionKey::new(Uuid::new_v4(), "mattermost", "chan-1"),
        session_id: Uuid::new_v4(),
        text: text.to_string(),
        attachments: Vec::new(),
        reply: None,
        is_final: true,
        chunk_index: None,
    }
}

fn mattermost(server: &str, token: Option<&str>) -> super::HttpJsonAdapter {
    let mut fields = vec![("mattermost-server-url", server)];
    if let Some(token) = token {
        fields.push(("mattermost-access-token", token));
    }
    super::HttpJsonAdapter::with_source(
        "mattermost",
        Uuid::new_v4(),
        contracts::MATTERMOST,
        FixedCredentials::new(&fields),
    )
}

/// The provider receives exactly the documented body: the channel, the text,
/// and — only when the turn is a reply — the root post it answers (#3094).
#[test]
fn the_mattermost_request_carries_the_documented_body() {
    let adapter = mattermost("https://mm.example.org", Some("test-token"));
    let request = adapter
        .request(&mattermost_turn("hello bot"))
        .expect("request");

    assert_eq!(request.method, reqwest::Method::POST);
    assert_eq!(request.url, "https://mm.example.org/api/v4/posts");
    assert!(request.headers.iter().any(|(name, value)| {
        name.eq_ignore_ascii_case("authorization") && value.as_str() == "Bearer test-token"
    }));
    assert_eq!(
        request.body,
        serde_json::json!({ "channel_id": "chan-1", "message": "hello bot" })
    );
    assert!(!request.form_encoded);

    let mut reply_turn = mattermost_turn("an answer");
    reply_turn.reply = Some(ReplyTarget {
        platform_thread_id: Some("root-7".to_string()),
        turn_id: Some("post-9".to_string()),
    });
    let request = adapter.request(&reply_turn).expect("reply request");
    assert_eq!(
        request.body,
        serde_json::json!({
            "channel_id": "chan-1",
            "message": "an answer",
            "root_id": "root-7",
        })
    );
}

/// A bot without the token the contract names fails with the field an operator
/// has to write, and never builds a request for the provider to reject.
#[test]
fn a_turn_without_the_channel_credential_builds_no_request() {
    let adapter = mattermost("https://mm.example.org", None);
    // `err()` rather than `expect_err`: a built request must never be
    // printable, so the success side carries no `Debug`.
    let error = adapter
        .request(&mattermost_turn("hello"))
        .err()
        .unwrap_or_else(String::new);
    assert!(error.contains("mattermost-access-token"), "{error}");
    assert!(
        !error.contains("mm.example.org"),
        "the url is not an error: {error}"
    );
}

/// End to end at the transport boundary: a real POST reaches a listening
/// provider, and the provider reads the documented JSON body, the bearer token
/// and the created post id read back from its answer.
#[tokio::test]
async fn the_provider_receives_the_documented_mattermost_post() {
    use super::super::adapter::GatewayAdapter;

    let mut server = mockito::Server::new_async().await;
    let provider = server
        .mock("POST", "/api/v4/posts")
        .match_header("authorization", "Bearer test-token")
        .match_header("content-type", "application/json")
        .match_body(mockito::Matcher::Json(serde_json::json!({
            "channel_id": "chan-1",
            "message": "hello bot",
        })))
        .with_status(200)
        .with_header("content-type", "application/json")
        .with_body(serde_json::json!({ "id": "post-42" }).to_string())
        .create_async()
        .await;

    let adapter = mattermost(&server.url(), Some("test-token"));
    let outcome = adapter
        .deliver(&mattermost_turn("hello bot"))
        .await
        .expect("the provider accepted the turn");

    assert!(outcome.delivered);
    assert_eq!(outcome.platform_message_id.as_deref(), Some("post-42"));
    provider.assert_async().await;
}

/// A provider that rejects the turn is reported as a failure, so the caller
/// can retry instead of publishing a delivery that never happened.
#[tokio::test]
async fn a_rejected_turn_is_not_reported_as_delivered() {
    use super::super::adapter::GatewayAdapter;

    let mut server = mockito::Server::new_async().await;
    let provider = server
        .mock("POST", "/api/v4/posts")
        .with_status(403)
        .with_header("content-type", "application/json")
        .with_body(serde_json::json!({ "id": "ignored", "message": "forbidden" }).to_string())
        .create_async()
        .await;

    let adapter = mattermost(&server.url(), Some("test-token"));
    let error = adapter
        .deliver(&mattermost_turn("hello bot"))
        .await
        .expect_err("a 403 is not a delivery");
    assert!(error.contains("403"), "{error}");
    assert!(
        !error.contains("test-token"),
        "the error never carries the token"
    );
    provider.assert_async().await;
}
