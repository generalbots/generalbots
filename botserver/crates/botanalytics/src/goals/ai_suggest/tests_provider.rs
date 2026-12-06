//! Provider payload tests (#3252 follow-up): the post-deploy failure where a
//! reasoning model answered `200` with an empty `content`, and a gateway that
//! answered `200` with an error envelope.
//!
//! These are pure payload functions, so the exact live shapes are pinned
//! without HTTP, Vault or a model call.

use super::context::ExistingGoals;
use super::contract::interpret;
use super::errors::{AiSuggestError, CODE_PROVIDER_ERROR};
use super::provider::{read_completion, ProviderFailure};
use super::test_support::valid_answer;

fn payload_with_message(message: serde_json::Value) -> serde_json::Value {
    serde_json::json!({
        "id": "chatcmpl-test",
        "choices": [ { "index": 0, "message": message, "finish_reason": "stop" } ],
    })
}

#[test]
fn the_live_reasoning_only_answer_yields_a_suggestion() {
    // The production case: `content` empty, the JSON draft in
    // `reasoning_content`. Reading only `choices[0].message.content` produced
    // `empty_response`; reading the reasoning field recovers the draft.
    let existing = ExistingGoals::default();
    let draft = valid_answer("Cut the support first response time");
    let payload = payload_with_message(serde_json::json!({
        "role": "assistant",
        "content": "",
        "reasoning_content": draft,
    }));

    let text = match read_completion(&payload, 200) {
        Ok(text) => text,
        Err(error) => panic!("reasoning-only answer must be readable, got {error}"),
    };
    let interpreted = match interpret(&text, &existing, "reasoning-model", 3) {
        Ok(interpreted) => interpreted,
        Err(rejected) => panic!(
            "the recovered draft must satisfy the contract, got {}",
            rejected.reason()
        ),
    };
    assert_eq!(interpreted.suggestions.len(), 1);
    assert_eq!(
        interpreted.suggestions[0].objective.title,
        "Cut the support first response time"
    );
    assert_eq!(interpreted.suggestions[0].source, "reasoning-model");
}

#[test]
fn reasoning_at_the_choice_level_is_also_read() {
    let payload = serde_json::json!({
        "choices": [ {
            "message": { "role": "assistant", "content": "   " },
            "reasoning_content": valid_answer("Raise the self-service rate"),
            "finish_reason": "stop",
        } ],
    });
    assert!(read_completion(&payload, 200).is_ok());
}

#[test]
fn a_two_hundred_with_an_error_envelope_is_a_provider_refusal() {
    let payload = serde_json::json!({
        "error": { "message": "rate limit exceeded", "type": "quota" },
    });
    assert_eq!(
        read_completion(&payload, 200),
        Err(ProviderFailure::ErrorPayload(200))
    );
    // The engine maps that to `ai_provider_error`, not `empty_response`.
    let refusal = AiSuggestError::ProviderError { status: Some(200) };
    assert_eq!(refusal.code(), CODE_PROVIDER_ERROR);
    assert_eq!(refusal.status(), axum::http::StatusCode::BAD_GATEWAY);
    // The refusal never echoes the gateway body.
    assert!(!refusal.log_line().contains("quota"));
}

#[test]
fn a_payload_with_no_text_in_any_field_is_empty() {
    let payload = payload_with_message(serde_json::json!({
        "role": "assistant",
        "content": "",
        "reasoning_content": "  ",
    }));
    assert_eq!(
        read_completion(&payload, 200),
        Err(ProviderFailure::EmptyBody)
    );

    let no_choices = serde_json::json!({ "choices": [] });
    assert_eq!(
        read_completion(&no_choices, 200),
        Err(ProviderFailure::EmptyBody)
    );
}

#[test]
fn a_legacy_completion_text_field_is_still_read() {
    let payload = serde_json::json!({
        "choices": [ { "text": valid_answer("Ship the migration") } ],
    });
    assert!(read_completion(&payload, 200).is_ok());
}

#[test]
fn a_reasoning_answer_with_prose_and_a_fenced_draft_is_usable() {
    // The live shape after the extraction fix: the reasoning field holds prose
    // plus a fenced draft, `content` is empty. The reader returns the reasoning
    // text and the contract find the fenced object.
    let existing = ExistingGoals::default();
    let draft = valid_answer("Cut the support first response time");
    let reasoning = format!(
        "I need to consider the support queue.\n```json\n{draft}\n```\nThis draft is measurable."
    );
    let payload = payload_with_message(serde_json::json!({
        "role": "assistant",
        "content": "",
        "reasoning_content": reasoning,
    }));

    let text = match read_completion(&payload, 200) {
        Ok(text) => text,
        Err(error) => panic!("the reasoning text must be readable, got {error}"),
    };
    let interpreted = match interpret(&text, &existing, "reasoning-model", 3) {
        Ok(interpreted) => interpreted,
        Err(rejected) => panic!(
            "the fenced draft inside prose must validate, got {}",
            rejected.reason()
        ),
    };
    assert_eq!(interpreted.suggestions.len(), 1);
    assert_eq!(
        interpreted.suggestions[0].objective.title,
        "Cut the support first response time"
    );
}

#[test]
fn a_content_fragment_does_not_hide_the_reasoning_draft() {
    // Some gateways put a fragment in `content` and the real draft in
    // `reasoning_content`; both fields are returned so the extractor can try
    // each candidate in order and keep the one that validates.
    let existing = ExistingGoals::default();
    let draft = valid_answer("Cut the support first response time");
    let payload = payload_with_message(serde_json::json!({
        "role": "assistant",
        "content": "{\"step\": 1}",
        "reasoning_content": draft,
    }));

    let text = match read_completion(&payload, 200) {
        Ok(text) => text,
        Err(error) => panic!("both fields must be readable, got {error}"),
    };
    assert!(text.contains("step"));
    assert!(text.contains("suggestions"));
    let interpreted = match interpret(&text, &existing, "reasoning-model", 3) {
        Ok(interpreted) => interpreted,
        Err(rejected) => panic!(
            "the reasoning draft must win over the fragment, got {}",
            rejected.reason()
        ),
    };
    assert_eq!(interpreted.suggestions.len(), 1);
}
