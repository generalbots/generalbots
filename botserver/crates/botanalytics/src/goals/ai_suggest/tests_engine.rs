//! Offline tests of the suggestion engine (#3252): the model is really called,
//! the repair retry happens once, the refusals are typed, the cache and limiter
//! work, and a dry-run answer carries no persisted ids.
//!
//! Every test uses the fake provider from `test_support`: no test spends a real
//! model call, touches Vault, or writes to the database.

use std::time::{Duration, Instant};

use axum::http::StatusCode;

use super::engine::{
    suggest, RateLimiter, SuggestionCache, CACHE_CAPACITY, CACHE_TTL, RATE_LIMIT_WINDOW,
};
use super::errors::AiSuggestError;
use super::provider::CompletionShape;
use super::test_support::{
    prompt_context, valid_answer, FakeProvider, ShapeProvider, SlowProvider,
};

fn fresh_cache() -> SuggestionCache {
    SuggestionCache::new(CACHE_TTL, CACHE_CAPACITY)
}

fn fresh_limiter(limit: u32) -> RateLimiter {
    RateLimiter::new(limit, RATE_LIMIT_WINDOW)
}

#[tokio::test]
async fn the_llm_is_called_and_the_answer_is_a_draft_with_provenance() {
    let existing = super::context::ExistingGoals::default();
    let context = prompt_context("reduce support first response to 2h", "q4-2026", &existing);
    let answer = valid_answer("Cut the support first response time");
    let provider = FakeProvider::new(vec![answer.as_str()]);

    let outcome = suggest(
        &provider,
        &fresh_cache(),
        &fresh_limiter(5),
        uuid::Uuid::from_u128(1),
        &context,
        Duration::from_millis(500),
        3,
        Instant::now(),
    )
    .await;

    let outcome = match outcome {
        Ok(value) => value,
        Err(error) => panic!("suggestions must succeed, got {}", error.log_line()),
    };
    assert_eq!(provider.calls(), 1, "the model must actually be called");
    assert!(!outcome.cached);
    assert_eq!(outcome.suggestions.len(), 1);
    assert_eq!(outcome.suggestions[0].source, "fake-model");

    // A dry run: the draft carries no persisted id, only the wire shape the
    // apply path (`POST /api/goals/objectives`) consumes.
    let serialized = serde_json::to_value(&outcome.suggestions[0]).unwrap_or_default();
    assert!(serialized.get("objective_id").is_none());
    assert!(serialized.get("key_result_id").is_none());
    assert_eq!(serialized["source"], "fake-model");
    assert!(serialized["confidence"].as_f64().unwrap_or(0.0) > 0.0);
}

#[tokio::test]
async fn a_rejected_answer_is_repaired_exactly_once() {
    let existing = super::context::ExistingGoals::default();
    let context = prompt_context("reduce first response time", "q4-2026", &existing);
    let answer = valid_answer("Cut the support first response time");
    let provider = FakeProvider::new(vec!["Sure! Here is a plan: do better.", answer.as_str()]);

    let outcome = match suggest(
        &provider,
        &fresh_cache(),
        &fresh_limiter(5),
        uuid::Uuid::from_u128(2),
        &context,
        Duration::from_millis(500),
        3,
        Instant::now(),
    )
    .await
    {
        Ok(value) => value,
        Err(error) => panic!("the repaired answer must succeed, got {}", error.log_line()),
    };

    assert_eq!(provider.calls(), 2, "one repair retry, exactly");
    assert_eq!(outcome.suggestions.len(), 1);
}

#[tokio::test]
async fn two_unusable_answers_are_a_typed_refusal() {
    let existing = super::context::ExistingGoals::default();
    let context = prompt_context("reduce first response time", "q4-2026", &existing);
    let provider = FakeProvider::new(vec!["not json", "still not json"]);

    let error = match suggest(
        &provider,
        &fresh_cache(),
        &fresh_limiter(5),
        uuid::Uuid::from_u128(3),
        &context,
        Duration::from_millis(500),
        3,
        Instant::now(),
    )
    .await
    {
        Ok(_) => panic!("unusable JSON must be refused, never replaced by a template"),
        Err(error) => error,
    };

    assert_eq!(provider.calls(), 2);
    assert_eq!(error.code(), super::errors::CODE_INVALID_OUTPUT);
    assert_eq!(error.status(), StatusCode::BAD_GATEWAY);
    match error {
        AiSuggestError::InvalidOutput { reason, attempts } => {
            assert_eq!(reason, "unreadable_json");
            assert_eq!(attempts, 2);
        }
        other => panic!("unexpected refusal {}", other.log_line()),
    }
}

#[tokio::test]
async fn the_cache_answers_a_repeated_request_without_a_second_call() {
    let existing = super::context::ExistingGoals::default();
    let context = prompt_context("reduce support first response to 2h", "q4-2026", &existing);
    let answer = valid_answer("Cut the support first response time");
    let provider = FakeProvider::new(vec![answer.as_str()]);
    let cache = fresh_cache();
    let limiter = fresh_limiter(5);
    let now = Instant::now();

    let first = suggest(
        &provider,
        &cache,
        &limiter,
        uuid::Uuid::from_u128(4),
        &context,
        Duration::from_millis(500),
        3,
        now,
    )
    .await;
    let second = suggest(
        &provider,
        &cache,
        &limiter,
        uuid::Uuid::from_u128(4),
        &context,
        Duration::from_millis(500),
        3,
        now,
    )
    .await;

    assert!(first.is_ok() && second.is_ok());
    assert_eq!(provider.calls(), 1, "the cache must answer the repeat");
    match second {
        Ok(outcome) => {
            assert!(outcome.cached);
            assert_eq!(outcome.suggestions.len(), 1);
        }
        Err(error) => panic!("cached answer must succeed, got {}", error.log_line()),
    }
}

#[tokio::test]
async fn the_cache_is_keyed_by_intent() {
    let existing = super::context::ExistingGoals::default();
    let first_context = prompt_context("reduce first response time", "q4-2026", &existing);
    let second_context = prompt_context("raise self-service deflection", "q4-2026", &existing);
    let answer = valid_answer("Cut the support first response time");
    let provider = FakeProvider::new(vec![answer.as_str(), answer.as_str()]);
    let cache = fresh_cache();
    let limiter = fresh_limiter(5);

    let first = suggest(
        &provider,
        &cache,
        &limiter,
        uuid::Uuid::from_u128(5),
        &first_context,
        Duration::from_millis(500),
        3,
        Instant::now(),
    )
    .await;
    let second = suggest(
        &provider,
        &cache,
        &limiter,
        uuid::Uuid::from_u128(5),
        &second_context,
        Duration::from_millis(500),
        3,
        Instant::now(),
    )
    .await;

    assert!(first.is_ok() && second.is_ok());
    assert_eq!(provider.calls(), 2, "a different intent is a different key");
}

#[tokio::test]
async fn the_limiter_refuses_the_call_after_the_allowance() {
    let existing = super::context::ExistingGoals::default();
    let context = prompt_context("reduce first response time", "q4-2026", &existing);
    let answer = valid_answer("Cut the support first response time");
    let provider = FakeProvider::new(vec![answer.as_str(), answer.as_str()]);
    let cache = fresh_cache();
    let limiter = fresh_limiter(2);
    let user = uuid::Uuid::from_u128(6);
    let now = Instant::now();

    for attempt in 0..2 {
        let allowed = suggest(
            &provider,
            &cache,
            &limiter,
            user,
            &context,
            Duration::from_millis(500),
            3,
            now,
        )
        .await;
        assert!(
            allowed.is_ok(),
            "allowed call {attempt} must succeed, got {:?}",
            allowed.err().map(|error| error.log_line())
        );
    }

    let error = match suggest(
        &provider,
        &cache,
        &limiter,
        user,
        &context,
        Duration::from_millis(500),
        3,
        now,
    )
    .await
    {
        Ok(_) => panic!("the third call must be refused"),
        Err(error) => error,
    };
    assert_eq!(error.code(), super::errors::CODE_RATE_LIMITED);
    assert_eq!(error.status(), StatusCode::TOO_MANY_REQUESTS);
    match error {
        AiSuggestError::RateLimited {
            retry_after_seconds,
        } => assert!(retry_after_seconds >= 1),
        other => panic!("unexpected refusal {}", other.log_line()),
    }
    assert_eq!(
        provider.calls(),
        1,
        "the refused call must not spend a call"
    );
}

#[tokio::test]
async fn a_provider_that_never_answers_is_a_typed_timeout() {
    let existing = super::context::ExistingGoals::default();
    let context = prompt_context("reduce first response time", "q4-2026", &existing);
    let error = match suggest(
        &SlowProvider,
        &fresh_cache(),
        &fresh_limiter(5),
        uuid::Uuid::from_u128(7),
        &context,
        Duration::from_millis(20),
        3,
        Instant::now(),
    )
    .await
    {
        Ok(_) => panic!("a slow provider must not succeed"),
        Err(error) => error,
    };
    assert_eq!(error.code(), super::errors::CODE_TIMEOUT);
    assert_eq!(error.status(), StatusCode::GATEWAY_TIMEOUT);
}

#[tokio::test]
async fn an_empty_structured_answer_retries_without_response_format() {
    // The live gateway rejected/imitated the structured mode: an empty first
    // answer, a valid plain answer. The engine must retry the plain shape and
    // return a suggestion instead of `empty_response`.
    let existing = super::context::ExistingGoals::default();
    let context = prompt_context("reduce support first response to 2h", "q4-2026", &existing);
    let answer = valid_answer("Cut the support first response time");
    let provider = ShapeProvider::new("", answer.as_str());

    let outcome = match suggest(
        &provider,
        &fresh_cache(),
        &fresh_limiter(5),
        uuid::Uuid::from_u128(8),
        &context,
        Duration::from_millis(500),
        3,
        Instant::now(),
    )
    .await
    {
        Ok(outcome) => outcome,
        Err(error) => panic!("the plain retry must succeed, got {}", error.log_line()),
    };

    assert_eq!(
        provider.shapes(),
        vec![CompletionShape::Structured, CompletionShape::Plain],
        "the fallback must drop response_format on the second call"
    );
    assert_eq!(outcome.suggestions.len(), 1);
    assert_eq!(outcome.suggestions[0].source, "shape-model");
}

#[tokio::test]
async fn empty_after_both_shapes_is_the_typed_empty_response() {
    let existing = super::context::ExistingGoals::default();
    let context = prompt_context("reduce first response time", "q4-2026", &existing);
    let provider = ShapeProvider::new("", "");

    let error = match suggest(
        &provider,
        &fresh_cache(),
        &fresh_limiter(5),
        uuid::Uuid::from_u128(9),
        &context,
        Duration::from_millis(500),
        3,
        Instant::now(),
    )
    .await
    {
        Ok(_) => panic!("no text after both shapes must refuse"),
        Err(error) => error,
    };

    assert_eq!(provider.shapes().len(), 2);
    assert_eq!(error.code(), super::errors::CODE_INVALID_OUTPUT);
    match error {
        AiSuggestError::InvalidOutput { reason, attempts } => {
            assert_eq!(reason, "empty_response");
            assert_eq!(attempts, 2);
        }
        other => panic!("unexpected refusal {}", other.log_line()),
    }
}
